//! Bounded, local history for Windows Explorer batches. Only files witnessed
//! at atomic publication are eligible for a non-destructive undo.
mod journal;
pub(crate) use journal::Journal;

use crate::{
    config::{self, Config},
    convert::{image::ImageOptions, Action, Operation, RunOutput},
    error::{FliqError, Result},
    i18n::{Translator, SUPPORTED_LOCALES},
    queue::{Job, Task},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Seek},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        FileRenameInfo, GetFileInformationByHandle, SetFileInformationByHandle,
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_RENAME_INFO, FILE_SHARE_DELETE,
        FILE_SHARE_READ,
    },
};

const KEEP: usize = 20;
pub(crate) const DETAILS: usize = 100;
/// Failures past the first files are listed too, since those need attention.
const FAILURES: usize = 500;
/// A retry sends at most this many files in one request, which has a size limit.
const CHUNK: usize = 500;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Stamp {
    volume: u32,
    index: u64,
    created: u64,
    digest: String,
}

fn stamp(mut file: &File) -> io::Result<Stamp> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the borrowed file outlives this call and info is writable.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }?;
    if info.nNumberOfLinks != 1
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || !file.metadata()?.is_file()
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    file.rewind()?;
    let mut hash = Sha256::new();
    // Batch large sequential reads without changing the undo fingerprint.
    let size = file.metadata()?.len().clamp(8192, 256 * 1024) as usize;
    let mut reader = io::BufReader::with_capacity(size, file);
    io::copy(&mut reader, &mut hash)?;
    Ok(Stamp {
        volume: info.dwVolumeSerialNumber,
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        created: (u64::from(info.ftCreationTime.dwHighDateTime) << 32)
            | u64::from(info.ftCreationTime.dwLowDateTime),
        digest: format!("{:x}", hash.finalize()),
    })
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Published {
    path: PathBuf,
    stamp: Stamp,
}

// The queue runs each conversion synchronously on one Rayon worker. Capture
// the persisted handle, never a path reopened after returning to the queue.
thread_local! {
    static CAPTURE: RefCell<Option<Vec<Published>>> = const { RefCell::new(None) };
}

pub(crate) fn track<T>(work: impl FnOnce() -> T) -> (T, Option<Published>) {
    CAPTURE.set(Some(Vec::new()));
    let result = work();
    let mut files = CAPTURE.take().unwrap_or_default();
    (result, if files.len() == 1 { files.pop() } else { None })
}

pub(crate) fn published(path: &Path, file: &File) {
    CAPTURE.with_borrow_mut(|slot| {
        if let Some(files) = slot {
            if let Ok(stamp) = stamp(file) {
                files.push(Published {
                    path: path.to_owned(),
                    stamp,
                });
            }
        }
    });
}

impl Published {
    /// Nobody can change the content while the returned file is open. Windows
    /// can still move it, which the Recycle Bin needs.
    fn verified(&self) -> io::Result<File> {
        let file = File::options()
            .access_mode(FILE_GENERIC_READ.0 | DELETE.0)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&self.path)?;
        if stamp(&file)? != self.stamp {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }

    /// The name for a file on a drive without a Recycle Bin.
    fn undo_path(&self) -> PathBuf {
        let mut dest = self.path.clone().into_os_string();
        dest.push(".fliq-undo");
        dest.into()
    }

    /// Rename the verified file itself, whatever its path points to by now.
    fn rename(file: &File, dest: &Path) -> io::Result<()> {
        let name: Vec<u16> = dest.as_os_str().encode_wide().collect();
        let size = size_of::<FILE_RENAME_INFO>() + name.len() * 2;
        // A zeroed, aligned variable-length FILE_RENAME_INFO. Keep
        // ReplaceIfExists false and rename the same handle that was verified.
        let mut buffer = vec![0u64; size.div_ceil(8)];
        let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        // SAFETY: the buffer holds the header and all UTF-16 bytes, is aligned
        // for the header and lives through the synchronous Windows call.
        unsafe {
            (*info).FileNameLength = (name.len() * 2) as u32;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                std::ptr::addr_of_mut!((*info).FileName).cast::<u16>(),
                name.len(),
            );
            SetFileInformationByHandle(
                HANDLE(file.as_raw_handle()),
                FileRenameInfo,
                info.cast(),
                size as u32,
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    id: String,
    name: String,
    status: String,
    detail: String,
    // Histories saved by earlier versions lack the fields with a default.
    #[serde(default)]
    stills: usize,
    #[serde(default)]
    partial: usize,
    #[serde(default)]
    code: Option<String>,
    /// The reason in every language, so the list follows a language change.
    #[serde(default)]
    messages: BTreeMap<String, String>,
    /// Where the file and its result are, to show them in Explorer.
    #[serde(default)]
    source: Option<PathBuf>,
    #[serde(default)]
    output: Option<PathBuf>,
    /// Bytes before and after the conversion.
    #[serde(default)]
    sizes: Option<(u64, u64)>,
    published: Option<Published>,
    /// A [`Retry`] for a file without a result. Kept as plain JSON so that an operation from
    /// another version cannot make the whole history unreadable.
    #[serde(default)]
    retry: Option<serde_json::Value>,
}

/// What an unfinished entry needs to run again with the current settings.
#[derive(Serialize, Deserialize, PartialEq)]
struct Retry {
    files: Vec<PathBuf>,
    to: Operation,
    profile: Option<String>,
    /// Options chosen for this job alone, without a password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opts: Option<ImageOptions>,
}

impl Retry {
    fn of(task: &Task) -> Self {
        let files = if task.group.is_empty() {
            vec![task.file.clone()]
        } else {
            task.group.clone()
        };
        Self {
            files,
            to: task.to,
            profile: task.opts.profile.as_ref().map(|p| p.id.clone()),
            opts: task.opts.custom.then(|| ImageOptions {
                password: None,
                ..task.opts.clone()
            }),
        }
    }

    /// The password is not kept, so the user has to start these again.
    fn possible(&self) -> bool {
        !matches!(
            self.to,
            Operation::Action(Action::LockPdf | Action::UnlockPdf)
        )
    }

    /// All files together make one result.
    fn grouped(&self) -> bool {
        self.to.groups()
    }

    /// Whether both can be one request.
    fn joins(&self, other: &Self) -> bool {
        !self.grouped()
            && self.to == other.to
            && self.profile == other.profile
            && self.opts == other.opts
    }

    fn describe(task: &Task) -> Option<serde_json::Value> {
        let retry = Self::of(task);
        // Keep the history small. A larger group has to be selected again.
        (retry.files.len() <= DETAILS && retry.possible())
            .then(|| serde_json::to_value(retry).ok())
            .flatten()
    }

    fn job(self, config: &Config) -> Option<Job> {
        let mut config = config.clone();
        if let Some(id) = self.profile {
            // A profile deleted since then cannot run again.
            let profile = crate::profiles::all(&config.profiles).find(|p| p.id == id)?;
            config.active_profile = Some(profile);
        }
        Some(Job {
            files: self.files,
            to: self.to,
            opts: self.opts.unwrap_or_else(|| self.to.options(&config)),
            complete: true,
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Batch {
    id: String,
    started: u64,
    total: usize,
    done: usize,
    failed: usize,
    #[serde(default)]
    cancelled: usize,
    skipped: usize,
    #[serde(default)]
    stills: usize,
    #[serde(default)]
    partial: usize,
    entries: Vec<Entry>,
}

fn root() -> io::Result<PathBuf> {
    Ok(std::env::var_os("LOCALAPPDATA")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .ok_or(io::ErrorKind::NotFound)?
        .join("fliQ")
        .join("activity"))
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Batch {
    fn retries(&self, dir: &Path) -> usize {
        if self.status(dir) == "running" {
            return 0;
        }
        let files = |retry: &serde_json::Value| match Retry::deserialize(retry) {
            Ok(retry) if !retry.grouped() => retry.files.len().max(1),
            _ => 1,
        };
        self.entries
            .iter()
            .filter_map(|e| e.retry.as_ref())
            .map(files)
            .sum()
    }

    fn status(&self, dir: &Path) -> &'static str {
        if self.done == self.total {
            "completed"
        } else if dir.join(&self.id).exists() {
            "running"
        } else {
            "interrupted"
        }
    }
}

fn trim(dir: &Path, batches: &mut Vec<Batch>) {
    let mut excess = batches.len().saturating_sub(KEEP);
    for i in (0..batches.len()).rev() {
        if excess == 0 {
            break;
        }
        if batches[i].status(dir) != "running" {
            batches.remove(i);
            excess -= 1;
        }
    }
}

fn update<T>(dir: &Path, change: impl FnOnce(&mut Vec<Batch>) -> io::Result<T>) -> io::Result<T> {
    fs::create_dir_all(dir)?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("activity.lock"))?;
    lock.lock()?;
    let path = dir.join("history.json");
    let mut batches = match read_batches(dir) {
        // Unreadable text would block every later batch. Keep a copy, start over.
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            crate::log::report(&format!("Activity: damaged history set aside: {e}"));
            fs::rename(&path, dir.join("history.damaged.json"))?;
            Vec::new()
        }
        result => result?,
    };
    let result = change(&mut batches)?;
    config::write_atomic(&path, &serde_json::to_vec(&batches)?)?;
    Ok(result)
}

pub(crate) struct Recorder {
    dir: PathBuf,
    batch: Batch,
    _live: tempfile::NamedTempFile,
    flush_at: Option<Instant>,
}

impl Recorder {
    pub(crate) fn start(total: usize) -> io::Result<Self> {
        Self::new(root()?, total)
    }

    fn new(dir: PathBuf, total: usize) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        let live = tempfile::Builder::new()
            .prefix("batch-")
            .rand_bytes(16)
            .make_in(&dir, |path| {
                File::options()
                    .write(true)
                    .create_new(true)
                    .custom_flags(windows::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE.0)
                    .open(path)
            })?;
        let batch = Batch {
            id: filename(live.path()),
            started: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            total,
            done: 0,
            failed: 0,
            cancelled: 0,
            skipped: 0,
            stills: 0,
            partial: 0,
            entries: Vec::new(),
        };
        let recorder = Self {
            dir,
            batch,
            _live: live,
            flush_at: None,
        };
        recorder.save()?;
        Ok(recorder)
    }

    pub(crate) fn id(&self) -> String {
        self.batch.id.clone()
    }

    fn save(&self) -> io::Result<()> {
        update(&self.dir, |batches| {
            if let Some(batch) = batches.iter_mut().find(|b| b.id == self.batch.id) {
                *batch = self.batch.clone();
            } else {
                batches.insert(0, self.batch.clone());
            }
            // Active batches may temporarily exceed KEEP. Trim on completion too.
            trim(&self.dir, batches);
            Ok(())
        })
    }

    pub(crate) fn record(
        &mut self,
        index: usize,
        task: &Task,
        result: &Result<RunOutput>,
        published: Option<Published>,
    ) {
        let batch = &mut self.batch;
        batch.done += 1;
        let messages = |text: &dyn Fn(&str) -> String| -> BTreeMap<_, _> {
            let entry = |locale: &&str| ((*locale).to_owned(), text(locale));
            SUPPORTED_LOCALES.iter().map(entry).collect()
        };
        let mut reasons = BTreeMap::new();
        let (status, detail, published) = match result {
            // The user stopped it, so nothing went wrong.
            Err(e @ FliqError::Cancelled) => {
                batch.cancelled += 1;
                reasons = messages(&|locale| e.message(locale));
                ("cancelled", e.message("en"), None)
            }
            Err(e) => {
                batch.failed += 1;
                reasons = messages(&|locale| e.message(locale));
                ("failed", e.message("en"), None)
            }
            Ok(out) if out.output == task.file => {
                batch.skipped += 1;
                reasons = messages(&|locale| task.to.skip_reason(&Translator::new(locale)));
                ("skipped", reasons["en"].clone(), None)
            }
            Ok(out) => {
                let receipt =
                    published.filter(|p| p.path == out.output && !task.group.contains(&p.path));
                ("completed", filename(&out.output), receipt)
            }
        };
        let (stills, partial) = result
            .as_ref()
            .map_or((0, 0), |out| (out.stills, out.partial));
        let code = result
            .as_ref()
            .err()
            .filter(|_| status == "failed")
            .map(|e| e.code().to_string());
        batch.stills += stills;
        batch.partial += partial;
        if index < DETAILS || (result.is_err() && batch.failed + batch.cancelled <= FAILURES) {
            batch.entries.push(Entry {
                id: index.to_string(),
                name: filename(&task.file),
                status: status.into(),
                detail,
                stills,
                partial,
                code,
                messages: reasons,
                source: Some(task.file.clone()),
                output: result
                    .as_ref()
                    .ok()
                    .map(|out| out.output.clone())
                    .filter(|output| *output != task.file),
                sizes: result.as_ref().ok().and_then(|out| out.sizes),
                published,
                retry: result.as_ref().err().and_then(|_| Retry::describe(task)),
            });
        }
        if batch.done == batch.total {
            self.flush();
        } else if self.flush_at.is_none() {
            // Bound write frequency without relying on another task finishing.
            self.flush_at = Some(Instant::now() + Duration::from_millis(250));
        }
    }

    pub(crate) fn flush_deadline(&self) -> Option<Instant> {
        self.flush_at
    }

    pub(crate) fn flush(&mut self) {
        self.flush_at = None;
        if let Err(e) = self.save() {
            crate::log::report(&format!("Activity: {e}"));
        }
    }
}

fn read_batches(dir: &Path) -> io::Result<Vec<Batch>> {
    match fs::read(dir.join("history.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Return presentation data only. Never accept a filesystem path from the UI.
pub fn list() -> io::Result<serde_json::Value> {
    let dir = root()?;
    if let Err(e) = journal::recover(&dir) {
        crate::log::report(&format!("Activity: {e}"));
    }
    let batches = read_batches(&dir)?;
    Ok(serde_json::Value::Array(batches.into_iter().map(|b| {
        let status = b.status(&dir);
        let entries: Vec<_> = b.entries.iter().map(|e| serde_json::json!({
            "id": e.id, "name": e.name, "detail": e.detail, "status": e.status,
            "stills": e.stills, "partial": e.partial, "code": e.code, "messages": e.messages, "sizes": e.sizes,
            "canShow": e.source.is_some(), "canShowOutput": e.output.is_some(),
            "canUndo": status != "running" && e.published.is_some()
        })).collect();
        serde_json::json!({"id": b.id, "started": b.started, "total": b.total, "done": b.done, "shown": b.entries.len(),
            "failed": b.failed, "cancelled": b.cancelled, "skipped": b.skipped, "stills": b.stills, "partial": b.partial, "status": status, "retry": b.retries(&dir), "entries": entries})
    }).collect()))
}

pub fn clear() -> io::Result<()> {
    let dir = root()?;
    update(&dir, |batches| {
        batches.retain(|b| b.status(&dir) == "running");
        Ok(())
    })
}

fn find_entry<'a>(
    batches: &'a mut [Batch],
    dir: &Path,
    batch_id: &str,
    entry_id: &str,
) -> io::Result<&'a mut Entry> {
    batches
        .iter_mut()
        .find(|b| b.id == batch_id && b.status(dir) != "running")
        .and_then(|batch| {
            batch
                .entries
                .iter_mut()
                .find(|e| e.id == entry_id && e.status == "completed")
        })
        .ok_or(io::ErrorKind::NotFound.into())
}

/// Failed files taken from the history, to put back if they cannot start.
pub(crate) struct Claim {
    dir: PathBuf,
    batch: String,
    entries: Vec<(String, serde_json::Value)>,
}

impl Claim {
    pub(crate) fn restore(&self) {
        let restored = update(&self.dir, |batches| {
            for batch in batches.iter_mut().filter(|b| b.id == self.batch) {
                for entry in &mut batch.entries {
                    let claimed = self.entries.iter().find(|(id, _)| *id == entry.id);
                    if let (None, Some((_, retry))) = (&entry.retry, claimed) {
                        entry.retry = Some(retry.clone());
                    }
                }
            }
            Ok(())
        });
        if let Err(e) = restored {
            crate::log::report(&format!("Activity: {e}"));
        }
    }
}

/// Claim the failed files of a finished batch. Each can be claimed once, and
/// files that succeeded are never part of it.
pub(crate) fn take_failed(batch_id: &str, config: &Config) -> io::Result<(Vec<Job>, Claim)> {
    take_failed_in(&root()?, batch_id, config)
}

fn take_failed_in(dir: &Path, batch_id: &str, config: &Config) -> io::Result<(Vec<Job>, Claim)> {
    let claimed = update(dir, |batches| {
        let batch = batches
            .iter_mut()
            .find(|b| b.id == batch_id && b.retries(dir) > 0)
            .ok_or(io::ErrorKind::NotFound)?;
        // A file whose profile is gone, or whose operation this version does
        // not know, stays in the list. It can run once that is back.
        let runnable = |retry: &serde_json::Value| {
            serde_json::from_value::<Retry>(retry.clone()).is_ok_and(|r| r.job(config).is_some())
        };
        let claimed: Vec<_> = batch
            .entries
            .iter_mut()
            .filter(|e| e.retry.as_ref().is_some_and(runnable))
            .filter_map(|e| Some((e.id.clone(), e.retry.take()?)))
            .collect();
        if claimed.is_empty() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(claimed)
    })?;
    let claim = Claim {
        dir: dir.to_owned(),
        batch: batch_id.to_owned(),
        entries: claimed,
    };
    let claimed = claim
        .entries
        .iter()
        .filter_map(|(_, retry)| serde_json::from_value::<Retry>(retry.clone()).ok());
    // One request per operation, except that each PDF group stays its own.
    let mut merged: Vec<Retry> = Vec::new();
    for retry in claimed {
        match merged.iter_mut().find(|m| m.joins(&retry)) {
            Some(same) => same.files.extend(retry.files),
            None => merged.push(retry),
        }
    }
    let split = |job: Job| -> Vec<Job> {
        if job.to.groups() || job.files.len() <= CHUNK {
            return vec![job];
        }
        let part = |files: &[PathBuf]| Job {
            files: files.to_vec(),
            to: job.to,
            opts: job.opts.clone(),
            complete: true,
        };
        job.files.chunks(CHUNK).map(part).collect()
    };
    let jobs = merged
        .into_iter()
        .filter_map(|r| r.job(config))
        .flat_map(split)
        .collect();
    Ok((jobs, claim))
}

/// Start the worker for the failed files and wait until it has claimed them.
pub fn retry(batch_id: &str) -> Result<()> {
    let dir = root()?;
    let left = || -> io::Result<usize> {
        let batches = read_batches(&dir)?;
        let batch = batches.iter().find(|b| b.id == batch_id);
        Ok(batch.map_or(0, |b| b.retries(&dir)))
    };
    let before = left()?;
    if before == 0 {
        return Err(io::Error::from(io::ErrorKind::NotFound).into());
    }
    let program = crate::shell::registration_program()?;
    let mut worker = std::process::Command::new(program)
        .args(["retry", batch_id])
        .spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    // Files that cannot run now stay in the list.
    while left()? >= before {
        // A worker that already ended without taking the files never will.
        if Instant::now() >= deadline || (worker.try_wait()?.is_some() && left()? >= before) {
            return Err(io::Error::from(io::ErrorKind::TimedOut).into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

pub fn undo(batch_id: &str, entry_id: &str) -> io::Result<()> {
    undo_in(&root()?, batch_id, entry_id, |path| {
        crate::recycle::recycle(path).map(drop)
    })
}

fn undo_in(
    dir: &Path,
    batch_id: &str,
    entry_id: &str,
    recycle: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    // Verification may read a large video. Do it outside the history lock,
    // then recheck that the receipt was not cleared in the meantime.
    let receipt = find_entry(&mut read_batches(dir)?, dir, batch_id, entry_id)?
        .published
        .take()
        .ok_or(io::ErrorKind::NotFound)?;
    let file = receipt.verified()?;
    // Write the history first. When that fails, for example on a full disk, the
    // file has not moved and both still agree.
    let before = update(dir, |batches| {
        let entry = find_entry(batches, dir, batch_id, entry_id)?;
        if entry.published.as_ref() != Some(&receipt) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let before = entry.clone();
        entry.published = None;
        entry.status = "undone".into();
        entry.output = None;
        Ok(before)
    })?;
    let Err(reason) = recycle(&receipt.path) else {
        return Ok(());
    };
    // Some drives have no Recycle Bin. Never delete the file there.
    crate::log::report(&format!("Recycle Bin: {reason}"));
    let dest = receipt.undo_path();
    let renamed = Published::rename(&file, &dest);
    update(dir, |batches| {
        let entry = batches
            .iter_mut()
            .find(|b| b.id == batch_id)
            .and_then(|b| b.entries.iter_mut().find(|e| e.id == entry_id));
        match (entry, &renamed) {
            (Some(entry), Ok(())) => {
                entry.detail = filename(&dest);
                entry.output = Some(dest.clone());
            }
            (Some(entry), Err(_)) => *entry = before,
            // The history was cleared meanwhile.
            (None, _) => {}
        }
        Ok(())
    })?;
    renamed
}

fn location(dir: &Path, batch_id: &str, entry_id: &str, output: bool) -> io::Result<PathBuf> {
    read_batches(dir)?
        .into_iter()
        .find(|b| b.id == batch_id)
        .and_then(|b| b.entries.into_iter().find(|e| e.id == entry_id))
        .and_then(|e| if output { e.output } else { e.source })
        .filter(|path| path.is_absolute() && path.exists())
        .ok_or(io::ErrorKind::NotFound.into())
}

/// Select a listed file, or its result, in Explorer.
pub fn show(batch_id: &str, entry_id: &str, output: bool) -> Result<()> {
    crate::notify::select_in_explorer(&location(&root()?, batch_id, entry_id, output)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::Action;
    use std::io::Write;

    impl Published {
        fn undo(&self) -> io::Result<PathBuf> {
            let dest = self.undo_path();
            Self::rename(&self.verified()?, &dest)?;
            Ok(dest)
        }
    }

    fn output(input: &Path) -> Published {
        let (result, receipt) = track(|| {
            crate::output::write_atomic(input, crate::formats::Format::Png, |file| {
                file.write_all(b"generated")?;
                Ok(())
            })
        });
        assert_eq!(result.unwrap(), receipt.as_ref().unwrap().path);
        receipt.unwrap()
    }

    #[test]
    fn undo_only_moves_the_exact_generated_file_and_preserves_collisions() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("çalışma.webp");
        fs::write(&input, b"original").unwrap();
        fs::write(input.with_extension("png"), b"existing").unwrap();
        let receipt = output(&input);
        let backup = tmp.path().join("çalışma (1).png.fliq-undo");
        fs::write(&backup, b"keep").unwrap();
        assert!(receipt.undo().is_err());
        assert_eq!(fs::read(&backup).unwrap(), b"keep");
        fs::remove_file(&backup).unwrap();
        assert_eq!(receipt.undo().unwrap(), backup);
        assert_eq!(fs::read(backup).unwrap(), b"generated");
        assert!(!receipt.path.exists());
        assert!(receipt.undo().is_err());
        assert_eq!(fs::read(&input).unwrap(), b"original");
        assert_eq!(fs::read(input.with_extension("png")).unwrap(), b"existing");
    }

    /// A finished batch with one result that can be undone.
    fn finished(tmp: &Path) -> (Published, PathBuf, String) {
        let receipt = output(&tmp.join("photo.jpg"));
        let dir = tmp.join("activity");
        let mut job = Recorder::new(dir.clone(), 1).unwrap();
        let task = Task {
            file: tmp.join("photo.jpg"),
            group: Vec::new(),
            to: Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        let done = Ok(RunOutput {
            output: receipt.path.clone(),
            remux: false,
            source: None,
            stills: 0,
            partial: 0,
            sizes: None,
        });
        job.record(0, &task, &done, Some(receipt.clone()));
        (receipt, dir, job.id())
    }

    #[test]
    fn undo_uses_the_recycle_bin() {
        let tmp = tempfile::tempdir().unwrap();
        let (receipt, dir, batch) = finished(tmp.path());
        let mut place = None;
        undo_in(&dir, &batch, "0", |path| {
            place = Some(crate::recycle::recycle(path)?);
            Ok(())
        })
        .unwrap();
        let place = place.expect("the temporary drive has a Recycle Bin");
        assert!(!receipt.path.exists() && !receipt.undo_path().exists());
        assert_eq!(fs::read(&place).unwrap(), b"generated");
        crate::recycle::forget(&place);
        let entry = &read_batches(&dir).unwrap()[0].entries[0];
        assert_eq!((entry.status.as_str(), &entry.output), ("undone", &None));
        assert!(undo_in(&dir, &batch, "0", |_| panic!("undone twice")).is_err());
    }

    #[test]
    fn undo_renames_where_there_is_no_recycle_bin() {
        let tmp = tempfile::tempdir().unwrap();
        let (receipt, dir, batch) = finished(tmp.path());
        let none = |_: &Path| Err(io::Error::other("no bin"));
        // A name that is taken leaves both the file and the history alone.
        let backup = receipt.undo_path();
        fs::write(&backup, b"keep").unwrap();
        assert!(undo_in(&dir, &batch, "0", none).is_err());
        assert_eq!(fs::read(&receipt.path).unwrap(), b"generated");
        assert_eq!(fs::read(&backup).unwrap(), b"keep");
        assert_eq!(
            read_batches(&dir).unwrap()[0].entries[0].status,
            "completed"
        );
        fs::remove_file(&backup).unwrap();
        undo_in(&dir, &batch, "0", none).unwrap();
        assert!(!receipt.path.exists());
        assert_eq!(fs::read(&backup).unwrap(), b"generated");
        let entry = &read_batches(&dir).unwrap()[0].entries[0];
        assert_eq!(entry.output.as_ref(), Some(&backup));
        assert_eq!(entry.detail, "photo.png.fliq-undo");
    }

    #[test]
    fn a_failed_history_write_leaves_the_result_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let (receipt, dir, batch) = finished(tmp.path());
        let history = dir.join("history.json");
        let lock = |on| {
            let mut access = history.metadata().unwrap().permissions();
            access.set_readonly(on);
            fs::set_permissions(&history, access).unwrap();
        };
        lock(true);
        assert!(undo_in(&dir, &batch, "0", |_| panic!("moved too early")).is_err());
        assert!(receipt.path.exists());
        lock(false);
    }

    #[test]
    fn cancelled_files_are_not_failures_and_can_run_again() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut job = Recorder::new(dir.to_owned(), 2).unwrap();
        for (index, error) in [FliqError::Cancelled, FliqError::EmptyFile]
            .into_iter()
            .enumerate()
        {
            let task = Task {
                file: dir.join(format!("{index}.webp")),
                group: Vec::new(),
                to: Operation::Convert(crate::formats::Format::Png),
                opts: Default::default(),
            };
            job.record(index, &task, &Err(error), None);
        }
        drop(job);
        let batch = &read_batches(dir).unwrap()[0];
        assert_eq!((batch.failed, batch.cancelled), (1, 1));
        assert_eq!(batch.entries[0].status, "cancelled");
        assert_eq!(batch.entries[0].code, None);
        assert_eq!(batch.entries[1].status, "failed");
        assert_eq!(batch.retries(dir), 2);
    }

    #[test]
    fn damaged_history_is_set_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("history.json"), br#"[{"id":"#).unwrap();
        assert!(read_batches(dir).is_err());
        drop(Recorder::new(dir.to_owned(), 1).unwrap());
        assert_eq!(read_batches(dir).unwrap().len(), 1);
        assert_eq!(
            fs::read(dir.join("history.damaged.json")).unwrap(),
            br#"[{"id":"#
        );
    }

    #[test]
    fn locations_come_from_the_history_and_must_exist() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("çalışma.webp");
        fs::write(&file, b"original").unwrap();
        // Saved by an earlier version, without locations.
        let old = serde_json::json!({"id": "0", "name": "old.webp", "status": "completed", "detail": "old.png", "published": null});
        let mut new = old.clone();
        new["id"] = "1".into();
        new["source"] = file.to_str().into();
        new["output"] = tmp.path().join("çalışma.png").to_str().into();
        let history = serde_json::json!([{"id": "batch", "started": 1, "total": 2, "done": 2, "failed": 0, "skipped": 0, "entries": [old, new]}]);
        fs::write(tmp.path().join("history.json"), history.to_string()).unwrap();
        let find = |batch, entry, output| location(tmp.path(), batch, entry, output).ok();
        assert_eq!(find("batch", "1", false), Some(file));
        for (batch, entry, output) in [
            ("batch", "1", true),
            ("batch", "0", false),
            ("batch", "2", false),
            ("other", "1", false),
        ] {
            assert_eq!(find(batch, entry, output), None);
        }
    }

    #[test]
    fn undo_refuses_edits_replacements_and_hard_links() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("source.jpg");
        let receipt = output(&input);
        fs::write(&receipt.path, b"modified!").unwrap();
        assert!(receipt.undo().is_err());
        assert_eq!(fs::read(&receipt.path).unwrap(), b"modified!");
        fs::rename(&receipt.path, tmp.path().join("moved")).unwrap();
        fs::write(&receipt.path, b"generated").unwrap();
        assert!(receipt.undo().is_err());
        let next = output(&input);
        fs::hard_link(&next.path, tmp.path().join("link")).unwrap();
        assert!(next.undo().is_err());
        assert!(next.path.exists());
    }

    #[tokio::test]
    async fn partial_progress_has_one_deadline_even_if_the_next_file_is_slow() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut job = Recorder::new(dir.to_owned(), 3).unwrap();
        let task = Task {
            file: dir.join("photo.webp"),
            group: Vec::new(),
            to: crate::convert::Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        let result = Ok(RunOutput {
            output: dir.join("photo.png"),
            remux: false,
            source: None,
            stills: 0,
            partial: 0,
            sizes: None,
        });
        assert!(job.flush_deadline().is_none());
        job.record(0, &task, &result, None);
        let deadline = job.flush_deadline().unwrap();
        job.record(1, &task, &result, None);
        assert_eq!(job.flush_deadline(), Some(deadline));
        assert_eq!(read_batches(dir).unwrap()[0].done, 0);
        tokio::time::sleep_until(deadline.into()).await;
        job.flush();
        assert!(job.flush_deadline().is_none());
        let progress = read_batches(dir).unwrap();
        assert_eq!(progress[0].done, 2);
        assert_eq!(progress[0].status(dir), "running");
        job.record(2, &task, &result, None);
        assert!(job.flush_deadline().is_none());
        assert_eq!(read_batches(dir).unwrap()[0].status(dir), "completed");
    }

    #[test]
    fn lost_animations_are_counted_past_the_detail_limit_and_older_history_loads() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut job = Recorder::new(dir.to_owned(), 2).unwrap();
        let task = Task {
            file: dir.join("loop.gif"),
            group: Vec::new(),
            to: crate::convert::Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        let result = Ok(RunOutput {
            output: dir.join("loop.png"),
            remux: false,
            source: None,
            stills: 1,
            partial: 0,
            sizes: None,
        });
        job.record(0, &task, &result, None);
        job.record(DETAILS, &task, &result, None);
        let saved = read_batches(dir).unwrap();
        assert_eq!(saved[0].stills, 2);
        assert_eq!(saved[0].entries.len(), 1);
        assert_eq!(saved[0].entries[0].stills, 1);

        let mut old = serde_json::to_value(&saved).unwrap();
        old[0].as_object_mut().unwrap().remove("stills").unwrap();
        old[0]["entries"][0]
            .as_object_mut()
            .unwrap()
            .remove("stills")
            .unwrap();
        fs::write(dir.join("history.json"), old.to_string()).unwrap();
        let loaded = read_batches(dir).unwrap();
        assert_eq!((loaded[0].stills, loaded[0].entries[0].stills), (0, 0));
    }

    #[test]
    fn failures_past_the_detail_limit_are_listed_and_can_run_again() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let total = DETAILS + 2;
        let mut job = Recorder::new(dir.to_owned(), total).unwrap();
        let id = job.batch.id.clone();
        for index in 0..total {
            let task = Task {
                file: dir.join(format!("{index}.webp")),
                group: Vec::new(),
                to: Operation::Convert(crate::formats::Format::Png),
                opts: Default::default(),
            };
            let result = if index == DETAILS {
                Err(crate::error::FliqError::EmptyFile)
            } else {
                Ok(RunOutput {
                    output: dir.join(format!("{index}.png")),
                    remux: false,
                    source: None,
                    stills: 0,
                    partial: 0,
                    sizes: None,
                })
            };
            job.record(index, &task, &result, None);
        }
        drop(job);
        let saved = read_batches(dir).unwrap();
        assert_eq!(saved[0].entries.len(), DETAILS + 1);
        assert_eq!(saved[0].entries[DETAILS].name, "100.webp");
        let (jobs, _claim) = take_failed_in(dir, &id, &Config::default()).unwrap();
        assert_eq!(jobs[0].files, [dir.join("100.webp")]);
    }

    #[test]
    fn only_failed_files_can_be_claimed_again_and_only_once() {
        use crate::{error::FliqError, formats::Format};
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let png = Operation::Convert(Format::Png);
        let merge = Operation::Action(Action::MergePdf);
        let profile = Operation::Action(Action::Profile);
        let task = |name: &str, to: Operation, group: &[&str]| Task {
            file: dir.join(name),
            group: group.iter().map(|name| dir.join(name)).collect(),
            to,
            opts: Default::default(),
        };
        let mut with_profile = task("p.png", profile, &[]);
        with_profile.opts.profile = crate::profiles::all(&[]).find(|p| p.id == "web");
        let mut deleted = task("q.png", profile, &[]);
        deleted.opts.profile = with_profile.opts.profile.clone();
        deleted.opts.profile.as_mut().unwrap().id = "deleted".into();
        let tasks = [
            task("a.webp", png, &[]),
            task("good.webp", png, &[]),
            task("b.webp", png, &[]),
            task("1.pdf", merge, &["1.pdf", "2.pdf"]),
            with_profile,
            deleted,
        ];
        let mut job = Recorder::new(dir.to_owned(), tasks.len()).unwrap();
        let id = job.batch.id.clone();
        for (index, task) in tasks.iter().enumerate() {
            let result = if index == 1 {
                Ok(RunOutput {
                    output: dir.join("good.png"),
                    remux: false,
                    source: None,
                    stills: 0,
                    partial: 0,
                    sizes: None,
                })
            } else {
                Err(FliqError::EmptyFile)
            };
            if index == 1 {
                job.flush();
                assert!(take_failed_in(dir, &id, &Config::default()).is_err());
            }
            job.record(index, task, &result, None);
        }
        drop(job);
        // An operation this version does not know is skipped, not fatal.
        update(dir, |batches| {
            assert_eq!(batches[0].retries(dir), 5);
            let mut unknown = batches[0].entries[0].clone();
            unknown.id = "future".into();
            unknown.retry = Some(serde_json::json!({"files": [], "to": "future"}));
            batches[0].entries.push(unknown);
            Ok(())
        })
        .unwrap();
        // The current settings apply, so a changed limit takes effect.
        let config = Config {
            jpeg_quality: 41,
            ..Config::default()
        };
        let (jobs, claim) = take_failed_in(dir, &id, &config).unwrap();
        let files: Vec<_> = jobs.iter().map(|job| (job.to, job.files.clone())).collect();
        let paths = |names: &[&str]| names.iter().map(|n| dir.join(n)).collect::<Vec<_>>();
        assert_eq!(
            files,
            [
                (png, paths(&["a.webp", "b.webp"])),
                (merge, paths(&["1.pdf", "2.pdf"])),
                (profile, paths(&["p.png"])),
            ]
        );
        assert_eq!(jobs[0].opts.jpeg_quality, 41);
        assert_eq!(jobs[2].opts.profile.as_ref().unwrap().id, "web");
        assert!(take_failed_in(dir, &id, &config).is_err());
        let saved = read_batches(dir).unwrap();
        assert_eq!(saved[0].failed, 5);
        // The deleted profile and the unknown operation were not used up.
        assert_eq!(saved[0].retries(dir), 2);
        // Without a worker the same files can be claimed again.
        claim.restore();
        let (again, _claim) = take_failed_in(dir, &id, &config).unwrap();
        assert_eq!(again.len(), jobs.len());
        assert_eq!(again[0].files, jobs[0].files);
    }

    #[test]
    fn reasons_are_saved_in_every_language_and_older_history_loads() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let task = Task {
            file: dir.join("a.png"),
            group: Vec::new(),
            to: crate::convert::Operation::Convert(crate::formats::Format::Png),
            opts: Default::default(),
        };
        let mut job = Recorder::new(dir.to_owned(), 2).unwrap();
        job.record(0, &task, &Err(crate::error::FliqError::EmptyFile), None);
        let skipped = Ok(RunOutput {
            output: task.file.clone(),
            remux: false,
            source: None,
            stills: 0,
            partial: 0,
            sizes: None,
        });
        job.record(1, &task, &skipped, None);
        let saved = read_batches(dir).unwrap();
        let [failed, skipped] = &saved[0].entries[..] else {
            panic!("expected two entries");
        };
        assert_eq!(failed.messages["en"], "the file is empty");
        assert_eq!(failed.messages["tr"], "Dosya boş");
        assert_eq!(skipped.messages["en"], "already PNG");
        assert_eq!(skipped.messages["tr"], "zaten PNG");

        let mut old = serde_json::to_value(&saved).unwrap();
        for entry in old[0]["entries"].as_array_mut().unwrap() {
            let entry = entry.as_object_mut().unwrap();
            entry.remove("messages").unwrap();
            entry.remove("retry").unwrap();
        }
        fs::write(dir.join("history.json"), old.to_string()).unwrap();
        let loaded = read_batches(dir).unwrap();
        assert!(loaded[0].entries[0].messages.is_empty());
        assert_eq!(loaded[0].entries[0].detail, "the file is empty");
        assert_eq!(loaded[0].retries(dir), 0);
    }

    #[test]
    fn concurrent_batches_shrink_back_to_the_history_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut jobs: Vec<_> = (0..KEEP + 3)
            .map(|_| Recorder::new(dir.to_owned(), 1).unwrap())
            .collect();
        assert_eq!(read_batches(dir).unwrap().len(), jobs.len());
        for job in &mut jobs {
            job.batch.done = 1;
            job.save().unwrap();
        }
        let batches = read_batches(dir).unwrap();
        assert_eq!(batches.len(), KEEP);
        assert_eq!(batches.first().unwrap().id, jobs.last().unwrap().batch.id);
        assert!(batches.iter().all(|b| b.status(dir) == "completed"));
    }

    #[test]
    fn active_marker_expires_and_history_is_bounded() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_owned();
        let active = Recorder::new(dir.clone(), 3).unwrap();
        assert_eq!(active.batch.status(&dir), "running");
        for _ in 0..KEEP + 2 {
            drop(Recorder::new(dir.clone(), 1).unwrap());
        }
        let batches: Vec<Batch> =
            serde_json::from_slice(&fs::read(dir.join("history.json")).unwrap()).unwrap();
        assert_eq!(batches.len(), KEEP);
        assert_eq!(batches[0].status(&dir), "interrupted");
        assert_eq!(batches.last().unwrap().id, active.batch.id);
        drop(active);
        assert_eq!(batches.last().unwrap().status(&dir), "interrupted");
    }
}
