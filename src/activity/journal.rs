//! What the worker has accepted and not finished yet. It is written before a
//! request is acknowledged, so a crash or a shutdown leaves a list behind that
//! the next start adds to the history. Nothing runs again without a click.
use super::{
    filename, trim, update, Batch, Entry, Retry, Task, Translator, FAILURES, SUPPORTED_LOCALES,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};

const PREFIX: &str = "queue-";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    /// All requests that wait for their turn. Replaces the previous list.
    Waiting(Vec<Retry>),
    /// The files of the history batch that starts now.
    Start(Option<String>, Vec<Retry>),
    /// The position in that batch of a file that is done, whatever the result.
    Done(usize),
}

pub(crate) struct Journal {
    file: File,
    path: PathBuf,
    waiting: Vec<u8>,
}

impl Journal {
    pub(crate) fn open() -> io::Result<Self> {
        Self::open_in(&super::root()?)
    }

    pub(super) fn open_in(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        recover(dir)?;
        let (file, path) = tempfile::Builder::new()
            .prefix(PREFIX)
            .rand_bytes(16)
            .make_in(dir, |path| {
                // While this handle is open, no one else can open it to write.
                File::options()
                    .write(true)
                    .create_new(true)
                    .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
                    .open(path)
            })?
            .keep()
            .map_err(|e| e.error)?;
        Ok(Self {
            file,
            path,
            waiting: Vec::new(),
        })
    }

    fn write(&mut self, bytes: &[u8]) {
        if let Err(e) = self.file.write_all(bytes) {
            crate::log::report(&format!("Activity: {e}"));
        }
    }

    pub(crate) fn waiting<'a>(&mut self, tasks: impl Iterator<Item = &'a Task>) {
        let line = line(&Line::Waiting(tasks.map(Retry::of).collect()));
        // A repeated request changes nothing.
        if line != self.waiting {
            self.write(&line);
            self.waiting = line;
        }
    }

    pub(crate) fn start<'a>(
        &mut self,
        batch: Option<String>,
        tasks: &[Task],
        waiting: impl Iterator<Item = &'a Task>,
    ) {
        let mut lines = line(&Line::Start(batch, tasks.iter().map(Retry::of).collect()));
        self.waiting = line(&Line::Waiting(waiting.map(Retry::of).collect()));
        lines.extend(&self.waiting);
        self.write(&lines);
    }

    pub(crate) fn done(&mut self, index: usize) {
        self.write(&line(&Line::Done(index)));
    }

    /// Every accepted request is finished.
    pub(crate) fn idle(&mut self) {
        self.waiting.clear();
        if let Err(e) = self.file.set_len(0).and_then(|()| self.file.rewind()) {
            crate::log::report(&format!("Activity: {e}"));
        }
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        // After an error the list stays for the next start.
        if self.file.metadata().is_ok_and(|m| m.len() == 0) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn line(line: &Line) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(line).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

#[derive(Default)]
struct Left {
    batch: Option<String>,
    running: Vec<Option<Retry>>,
    waiting: Vec<Retry>,
}

fn replay(bytes: &[u8]) -> Left {
    let mut left = Left::default();
    // The last line may be incomplete.
    for line in bytes
        .split(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice(line).ok())
    {
        match line {
            Line::Waiting(tasks) => left.waiting = tasks,
            Line::Start(batch, tasks) => {
                left.batch = batch;
                left.running = tasks.into_iter().map(Some).collect();
            }
            Line::Done(index) => {
                if let Some(task) = left.running.get_mut(index) {
                    *task = None;
                }
            }
        }
    }
    left
}

fn entries(tasks: impl Iterator<Item = (usize, Retry)>) -> Vec<Entry> {
    let mut listed: Vec<(usize, Retry)> = Vec::new();
    for (id, task) in tasks {
        // Past the limit, files join a listed one, so the list stays short and
        // running it again still covers every file.
        if listed.len() >= FAILURES && !task.grouped() {
            if let Some((_, same)) = listed.iter_mut().rev().find(|(_, t)| t.joins(&task)) {
                same.files.extend(task.files);
                continue;
            }
        }
        listed.push((id, task));
    }
    let reason = |locale| Translator::new(locale).text("activity-interrupted");
    listed
        .into_iter()
        .filter_map(|(id, task)| {
            let source = task.files.first()?.clone();
            Some(Entry {
                id: id.to_string(),
                name: filename(&source),
                status: "interrupted".into(),
                detail: reason("en"),
                stills: 0,
                partial: 0,
                code: None,
                messages: SUPPORTED_LOCALES
                    .iter()
                    .map(|locale| ((*locale).to_owned(), reason(locale)))
                    .collect(),
                source: Some(source),
                output: None,
                sizes: None,
                published: None,
                retry: task
                    .possible()
                    .then(|| serde_json::to_value(task).ok())
                    .flatten(),
            })
        })
        .collect()
}

fn add(dir: &Path, batches: &mut Vec<Batch>, left: Left, id: &str) {
    let running: Vec<_> = left
        .running
        .into_iter()
        .enumerate()
        .filter_map(|(index, task)| Some((index, task?)))
        .collect();
    let mut rest = left.waiting;
    let known = batches
        .iter_mut()
        .find(|b| left.batch.as_ref() == Some(&b.id));
    match known {
        Some(batch) => {
            let listed: Vec<_> = batch.entries.iter().map(|e| e.id.clone()).collect();
            let new = running
                .into_iter()
                .filter(|(index, _)| !listed.contains(&index.to_string()));
            batch.entries.extend(entries(new));
        }
        None => rest
            .splice(0..0, running.into_iter().map(|(_, task)| task))
            .for_each(drop),
    }
    if rest.is_empty() {
        return;
    }
    batches.insert(
        0,
        Batch {
            id: format!("batch-{id}"),
            started: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            total: rest.len(),
            done: 0,
            failed: 0,
            cancelled: 0,
            skipped: 0,
            stills: 0,
            partial: 0,
            entries: entries(rest.into_iter().enumerate()),
        },
    );
    trim(dir, batches);
}

/// Move the lists of workers that are gone into the history.
pub(super) fn recover(dir: &Path) -> io::Result<()> {
    let listing = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        listing => listing?,
    };
    for item in listing.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.starts_with(PREFIX) {
            continue;
        }
        // This fails while its worker runs, or another program reads the list.
        let Ok(mut file) = File::options()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_DELETE.0)
            .open(item.path())
        else {
            continue;
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let left = replay(&bytes);
        if !left.waiting.is_empty() || left.running.iter().any(Option::is_some) {
            update(dir, |batches| {
                add(dir, batches, left, &name);
                Ok(())
            })?;
        }
        // Nothing is listed twice, even if the file itself cannot go now.
        file.set_len(0)?;
        let _ = fs::remove_file(item.path());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{read_batches, take_failed_in, Recorder, DETAILS};
    use super::*;
    use crate::{
        config::Config,
        convert::{Action, Operation},
        error::FliqError,
        formats::Format,
    };

    const PNG: Operation = Operation::Convert(Format::Png);

    fn task(dir: &Path, name: &str, to: Operation, group: &[&str]) -> Task {
        Task {
            file: dir.join(name),
            group: group.iter().map(|name| dir.join(name)).collect(),
            to,
            opts: Default::default(),
        }
    }

    /// Like a crash: the file stays, and its handle is closed.
    fn crash(journal: Journal) {
        let journal = std::mem::ManuallyDrop::new(journal);
        // SAFETY: the wrapper is never used or dropped again.
        drop(unsafe { std::ptr::read(&journal.file) });
    }

    fn lists(dir: &Path) -> usize {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with(PREFIX))
            .count()
    }

    #[test]
    fn a_crash_lists_unfinished_files_and_they_can_run_again() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let merge = Operation::Action(Action::MergePdf);
        let tasks = [
            task(dir, "a.webp", PNG, &[]),
            task(dir, "b.webp", PNG, &[]),
            task(dir, "c.webp", PNG, &[]),
        ];
        let mut recorder = Recorder::new(dir.to_owned(), 3).unwrap();
        let mut journal = Journal::open_in(dir).unwrap();
        journal.waiting(tasks.iter());
        journal.start(Some(recorder.id()), &tasks, [].iter());
        recorder.record(0, &tasks[0], &Err(FliqError::EmptyFile), None);
        recorder.flush();
        journal.done(0);
        let next = [
            task(dir, "1.pdf", merge, &["1.pdf", "2.pdf"]),
            task(dir, "d.webp", PNG, &[]),
        ];
        journal.waiting(next.iter());
        // The worker is still there, so nothing is unfinished yet.
        recover(dir).unwrap();
        assert_eq!(read_batches(dir).unwrap().len(), 1);
        let running = recorder.id();
        crash(journal);
        drop(recorder);

        recover(dir).unwrap();
        recover(dir).unwrap();
        assert_eq!(lists(dir), 0);
        let saved = read_batches(dir).unwrap();
        let rows = |batch: &Batch| -> Vec<_> {
            let row = |e: &Entry| (e.name.clone(), e.status.clone());
            batch.entries.iter().map(row).collect()
        };
        let row = |name: &str, status: &str| (name.to_owned(), status.to_owned());
        assert_eq!(saved.len(), 2);
        assert_eq!(
            rows(&saved[0]),
            [row("1.pdf", "interrupted"), row("d.webp", "interrupted")]
        );
        assert_eq!(saved[1].id, running);
        assert_eq!(
            rows(&saved[1]),
            [
                row("a.webp", "failed"),
                row("b.webp", "interrupted"),
                row("c.webp", "interrupted")
            ]
        );
        assert!(saved.iter().all(|b| b.status(dir) == "interrupted"));
        assert_eq!(
            saved[0].entries[0].messages["tr"],
            "fliQ bu dosya bitmeden kapandı"
        );
        let (jobs, _claim) = take_failed_in(dir, &running, &Config::default()).unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(
            jobs[0].files,
            ["a.webp", "b.webp", "c.webp"].map(|n| dir.join(n))
        );
        let (jobs, _claim) = take_failed_in(dir, &saved[0].id, &Config::default()).unwrap();
        assert_eq!(jobs[0].files, ["1.pdf", "2.pdf"].map(|n| dir.join(n)));
        assert_eq!(jobs[1].files, [dir.join("d.webp")]);
    }

    #[test]
    fn a_finished_worker_leaves_nothing_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let tasks = [task(dir, "a.webp", PNG, &[])];
        let mut journal = Journal::open_in(dir).unwrap();
        journal.waiting(tasks.iter());
        journal.start(None, &tasks, [].iter());
        journal.done(0);
        journal.idle();
        assert_eq!(lists(dir), 1);
        drop(journal);
        assert_eq!(lists(dir), 0);
        assert!(!dir.join("history.json").exists());

        // Everything finished, but the worker ended before it said so. A cut
        // last line is ignored.
        let mut journal = Journal::open_in(dir).unwrap();
        journal.start(None, &tasks, [].iter());
        journal.done(0);
        journal.write(br#"{"waiting":[{"fil"#);
        crash(journal);
        recover(dir).unwrap();
        assert_eq!(lists(dir), 0);
        assert!(!dir.join("history.json").exists());
    }

    #[test]
    fn a_huge_selection_stays_complete_in_a_short_list() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let count = FAILURES + DETAILS;
        let tasks: Vec<_> = (0..count)
            .map(|i| task(dir, &format!("{i}.webp"), PNG, &[]))
            .collect();
        let mut journal = Journal::open_in(dir).unwrap();
        journal.waiting(tasks.iter());
        crash(journal);
        recover(dir).unwrap();
        let saved = read_batches(dir).unwrap();
        assert_eq!(saved[0].entries.len(), FAILURES);
        assert_eq!(saved[0].retries(dir), count);
        let (jobs, _claim) = take_failed_in(dir, &saved[0].id, &Config::default()).unwrap();
        assert_eq!(jobs.iter().map(|j| j.files.len()).sum::<usize>(), count);
        assert!(jobs.iter().all(|j| j.files.len() <= super::super::CHUNK));
    }
}
