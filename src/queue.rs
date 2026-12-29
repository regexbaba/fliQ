use crate::{
    convert::image::ImageOptions,
    convert::{Action, Operation},
    formats::Format,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf, time::Duration};

const DEBOUNCE: Duration = Duration::from_millis(300);
const PDF_QUIET: Duration = Duration::from_secs(1);
const IDLE: Duration = Duration::from_secs(3);

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Job {
    pub files: Vec<PathBuf>,
    pub to: Operation,
    pub opts: ImageOptions,
    /// These are all the files, so nothing has to wait for more of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub complete: bool,
}

/// Set for the worker by callers that send the whole selection in one request.
/// An environment variable, because older workers would refuse an argument.
#[cfg(windows)]
pub(crate) const COMPLETE: &str = "FLIQ_SELECTION_COMPLETE";

pub(crate) struct Task {
    pub group: Vec<PathBuf>,
    pub file: PathBuf,
    pub to: Operation,
    pub opts: ImageOptions,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum Request {
    Jpeg(u8, [u8; 3]),
    Webp(bool, u8),
    Compress(u8),
    Profile(Option<crate::profiles::Profile>, [u8; 3]),
    Resize {
        size: crate::convert::size::Resize,
        sizing: Option<crate::convert::exact::Sizing>,
        limit_kb: Option<u32>,
        jpeg_background: [u8; 3],
        jpeg_quality: u8,
        webp_quality: u8,
        webp_lossless: bool,
    },
    FitSize(u32, [u8; 3]),
    Pages(String),
    Video {
        quality: crate::config::VideoQuality,
        target_kb: Option<u32>,
        hardware: bool,
    },
    Aspect {
        aspect: Option<crate::convert::aspect::Aspect>,
        limit_kb: Option<u32>,
        jpeg_background: [u8; 3],
    },
    Password(Operation, Option<crate::secret::Secret>),
    Other(Operation),
}

fn request(to: Operation, opts: &ImageOptions) -> Request {
    match to {
        Operation::Convert(Format::Jpeg) => Request::Jpeg(opts.jpeg_quality, opts.jpeg_background),
        Operation::Convert(Format::Webp) => Request::Webp(opts.webp_lossless, opts.webp_quality),
        Operation::Action(Action::Compress) => Request::Compress(opts.jpeg_quality),
        Operation::Action(Action::Profile) => Request::Profile(
            opts.profile.clone(),
            if opts.profile.as_ref().is_some_and(|p| p.format == "jpg") {
                opts.jpeg_background
            } else {
                [255; 3]
            },
        ),
        Operation::Action(Action::Resize) => Request::Resize {
            size: opts.resize,
            sizing: opts.sizing,
            limit_kb: opts.limit_kb,
            jpeg_background: opts.jpeg_background,
            jpeg_quality: opts.jpeg_quality,
            webp_quality: opts.webp_quality,
            webp_lossless: opts.webp_lossless,
        },
        Operation::Action(Action::FitSize) => {
            Request::FitSize(opts.target_kb, opts.jpeg_background)
        }
        Operation::Action(Action::ExtractPages) => Request::Pages(opts.pdf_pages.clone()),
        Operation::Action(Action::CompressVideo) => Request::Video {
            quality: opts.video_quality,
            target_kb: None,
            hardware: opts.performance_mode == crate::config::PerformanceMode::Performance,
        },
        Operation::Action(Action::FitVideo) => Request::Video {
            quality: opts.video_quality,
            target_kb: Some(opts.video_target_kb),
            hardware: opts.performance_mode == crate::config::PerformanceMode::Performance,
        },
        Operation::Action(Action::Aspect) => Request::Aspect {
            aspect: opts.aspect,
            limit_kb: opts.limit_kb,
            jpeg_background: opts.jpeg_background,
        },
        Operation::Action(Action::LockPdf | Action::UnlockPdf) => {
            Request::Password(to, opts.password.clone())
        }
        _ => Request::Other(to),
    }
}

#[derive(Default)]
pub(crate) struct Queue {
    pending: Vec<Task>,
    classic_pdf: Vec<(Task, Duration)>,
    known: HashSet<(PathBuf, Request)>,
    running: Vec<(PathBuf, Request)>,
    ready_at: Duration,
    idle_since: Duration,
}

impl Queue {
    pub fn push(&mut self, job: Job, now: Duration) {
        self.idle_since = now;
        if matches!(
            job.to,
            Operation::Action(Action::Combine | Action::MergePdf)
        ) {
            let Some(first) = job.files.first() else {
                return;
            };
            // Classic Explorer launches one process per file. A multi-file
            // selection is complete and must never absorb later requests.
            let single = job.files.len() == 1 && !job.opts.keep_order && !job.complete;
            if single {
                if let Some((task, until)) = self.classic_pdf.iter_mut().find(|(task, until)| {
                    now < *until && task.to == job.to && task.file.parent() == first.parent()
                }) {
                    if !task.group.contains(first) {
                        task.group.push(first.clone());
                        *until = now + PDF_QUIET;
                    }
                    return;
                }
            }
            let task = Task {
                file: first.clone(),
                group: job.files,
                to: job.to,
                opts: job.opts,
            };
            if single {
                self.classic_pdf.push((task, now + PDF_QUIET));
            } else {
                self.pending.push(task);
                self.settle(false, now);
            }
            return;
        }
        self.settle(job.files.len() == 1 && !job.complete, now);
        for file in job.files {
            if self
                .known
                .insert((file.clone(), request(job.to, &job.opts)))
            {
                self.pending.push(Task {
                    group: Vec::new(),
                    file,
                    to: job.to,
                    opts: job.opts.clone(),
                });
            }
        }
    }

    // The classic menu starts one process per file, so wait for the others. A
    // selection that arrives as one request is complete already.
    fn settle(&mut self, single: bool, now: Duration) {
        self.ready_at = if single {
            now + DEBOUNCE
        } else {
            self.ready_at.max(now)
        };
    }

    pub fn start(&mut self, now: Duration) -> Option<Vec<Task>> {
        if !self.running.is_empty() {
            return None;
        }
        let mut tasks = if now >= self.ready_at {
            std::mem::take(&mut self.pending)
        } else {
            Vec::new()
        };
        tasks.extend(
            self.classic_pdf
                .extract_if(.., |(_, until)| *until <= now)
                .map(|(task, _)| task),
        );
        if tasks.is_empty() {
            return None;
        }
        self.running.extend(
            tasks
                .iter()
                .map(|t| (t.file.clone(), request(t.to, &t.opts))),
        );
        Some(tasks)
    }

    pub fn finish(&mut self, now: Duration) {
        for key in self.running.drain(..) {
            self.known.remove(&key);
        }
        self.idle_since = now;
    }

    /// Accepted tasks that have not started.
    #[cfg(windows)]
    pub fn waiting(&self) -> impl Iterator<Item = &Task> {
        self.pending
            .iter()
            .chain(self.classic_pdf.iter().map(|(task, _)| task))
    }

    pub fn deadline(&self) -> Option<Duration> {
        if !self.running.is_empty() {
            return None;
        }
        self.classic_pdf
            .iter()
            .map(|(_, until)| *until)
            .chain((!self.pending.is_empty()).then_some(self.ready_at))
            .min()
            .or(Some(self.idle_since + IDLE))
    }

    pub fn can_exit(&self, now: Duration) -> bool {
        self.pending.is_empty()
            && self.classic_pdf.is_empty()
            && self.running.is_empty()
            && now >= self.idle_since + IDLE
    }

    pub fn touch(&mut self, now: Duration) {
        self.idle_since = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Duration as D;
    fn job(to: Format) -> Job {
        Job {
            files: vec!["one.png".into()],
            to: Operation::Convert(to),
            opts: ImageOptions::default(),
            complete: false,
        }
    }

    #[test]
    fn pdf_and_video_jobs_respect_distinct_settings() {
        let mut queue = Queue::default();
        for (pages, kb) in [("1", 5000), ("3,1", 25000), ("1", 5000)] {
            for action in [Action::ExtractPages, Action::FitVideo] {
                let mut j = job(Format::Pdf);
                j.to = Operation::Action(action);
                j.opts.pdf_pages = pages.into();
                j.opts.video_target_kb = kb;
                queue.push(j, D::ZERO);
            }
        }
        assert_eq!(queue.start(D::from_secs(1)).unwrap().len(), 4);
    }

    #[test]
    fn profile_jobs_coalesce_only_identical_settings() {
        let mut queue = Queue::default();
        for p in crate::profiles::all(&[]) {
            for _ in 0..2 {
                let mut j = job(Format::Png);
                j.to = Operation::Action(Action::Profile);
                j.opts.profile = Some(p.clone());
                queue.push(j, D::ZERO);
            }
        }
        assert_eq!(queue.start(D::from_secs(1)).unwrap().len(), 3);
    }

    #[test]
    fn distinct_limits_are_not_duplicates() {
        let mut q = Queue::default();
        for kb in [500, 1000, 500] {
            let mut j = job(Format::Png);
            j.to = Operation::Action(Action::FitSize);
            j.opts.target_kb = kb;
            q.push(j, D::ZERO);
        }
        assert_eq!(q.start(D::from_secs(1)).unwrap().len(), 2);
    }

    #[test]
    fn jpeg_background_splits_jobs() {
        let mut q = Queue::default();
        q.push(job(Format::Jpeg), D::ZERO);
        let mut dark = job(Format::Jpeg);
        dark.opts.jpeg_background = [0; 3];
        q.push(dark, D::ZERO);
        assert_eq!(q.start(D::from_secs(1)).unwrap().len(), 2);
    }

    #[test]
    fn debounce_restarts_and_deduplicates_by_target() {
        let mut q = Queue::default();
        let mut first = job(Format::Jpeg);
        first.opts.jpeg_quality = 73;
        let mut same = job(Format::Jpeg);
        same.opts.jpeg_quality = 73;
        q.push(first, D::ZERO);
        q.push(same, D::from_millis(250));
        q.push(job(Format::Webp), D::from_millis(260));
        assert_eq!(q.deadline(), Some(D::from_millis(560)));
        assert!(q.start(D::from_millis(559)).is_none());
        let tasks = q.start(D::from_millis(560)).unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].opts.jpeg_quality, 73);
        assert_eq!(q.deadline(), None);
    }

    #[test]
    fn conversion_and_compression_keys_keep_only_output_settings() {
        let mut q = Queue::default();

        // JPEG quality splits JPEG conversion, unrelated settings merge.
        let mut j1 = job(Format::Jpeg);
        j1.opts.jpeg_quality = 70;
        let mut j2 = job(Format::Jpeg);
        j2.opts.jpeg_quality = 90;
        let mut j3 = job(Format::Jpeg);
        j3.opts.jpeg_quality = 70;
        j3.opts.max_threads = 4;
        j3.opts.webp_quality = 10;
        j3.opts.webp_lossless = true;
        j3.opts.performance_mode = crate::config::PerformanceMode::Performance;
        q.push(j1, D::ZERO);
        q.push(j2, D::ZERO);
        q.push(j3, D::ZERO);

        // WebP quality and lossless split WebP conversion; unrelated settings merge.
        let mut w1 = job(Format::Webp);
        w1.opts.webp_quality = 80;
        let mut w2 = job(Format::Webp);
        w2.opts.webp_quality = 95;
        let mut w3 = job(Format::Webp);
        w3.opts.webp_quality = 80;
        w3.opts.webp_lossless = true;
        let mut w4 = job(Format::Webp);
        w4.opts.webp_quality = 80;
        w4.opts.jpeg_quality = 50;
        w4.opts.max_threads = 8;
        q.push(w1, D::ZERO);
        q.push(w2, D::ZERO);
        q.push(w3, D::ZERO);
        q.push(w4, D::ZERO);

        // Compress uses jpeg_quality only (not webp_quality or webp_lossless).
        let compress = |jq, wq, wl, threads| {
            let mut j = job(Format::Png);
            j.to = Operation::Action(Action::Compress);
            j.opts.jpeg_quality = jq;
            j.opts.webp_quality = wq;
            j.opts.webp_lossless = wl;
            j.opts.max_threads = threads;
            j
        };
        q.push(compress(80, 50, false, 0), D::ZERO);
        q.push(compress(60, 50, false, 0), D::ZERO);
        q.push(compress(80, 99, true, 4), D::ZERO);

        // PNG conversion ignores image quality and thread count.
        let mut p1 = job(Format::Png);
        p1.opts.jpeg_quality = 40;
        let mut p2 = job(Format::Png);
        p2.opts.jpeg_quality = 95;
        p2.opts.webp_lossless = true;
        p2.opts.max_threads = 6;
        q.push(p1, D::ZERO);
        q.push(p2, D::ZERO);

        let tasks = q.start(D::from_secs(1)).unwrap();
        // 2 JPEG + 3 WebP + 2 Compress + 1 PNG.
        assert_eq!(tasks.len(), 8);
    }

    #[test]
    fn changed_quality_or_lossless_while_running_is_not_dropped() {
        let mut q = Queue::default();
        let mut first = job(Format::Webp);
        first.opts.webp_quality = 80;
        q.push(first, D::ZERO);
        assert_eq!(q.start(DEBOUNCE).unwrap().len(), 1);

        let mut same = job(Format::Webp);
        same.opts.webp_quality = 80;
        same.opts.max_threads = 2;
        q.push(same, D::from_secs(1));

        let mut higher = job(Format::Webp);
        higher.opts.webp_quality = 95;
        q.push(higher, D::from_secs(1));

        let mut lossless = job(Format::Webp);
        lossless.opts.webp_quality = 80;
        lossless.opts.webp_lossless = true;
        q.push(lossless, D::from_secs(1));

        q.finish(D::from_secs(2));
        let next = q.start(D::from_secs(2)).unwrap();
        assert_eq!(next.len(), 2);
        assert_eq!(next[0].opts.webp_quality, 95);
        assert!(next[1].opts.webp_lossless);
    }

    #[test]
    fn resize_and_video_keys_match_output_settings() {
        let mut q = Queue::default();
        let resize = |jq, wq, wl, threads| {
            let mut j = job(Format::Png);
            j.to = Operation::Action(Action::Resize);
            j.opts.jpeg_quality = jq;
            j.opts.webp_quality = wq;
            j.opts.webp_lossless = wl;
            j.opts.max_threads = threads;
            j
        };
        q.push(resize(90, 85, false, 0), D::ZERO);
        q.push(resize(70, 85, false, 0), D::ZERO);
        q.push(resize(90, 60, false, 0), D::ZERO);
        q.push(resize(90, 85, true, 0), D::ZERO);
        q.push(resize(90, 85, false, 4), D::ZERO);

        // Eco and Balanced use the same software video encoders; Performance adds hardware.
        let video = |mode| {
            let mut j = job(Format::Mp4);
            j.to = Operation::Action(Action::CompressVideo);
            j.opts.performance_mode = mode;
            j
        };
        q.push(video(crate::config::PerformanceMode::Eco), D::ZERO);
        q.push(video(crate::config::PerformanceMode::Balanced), D::ZERO);
        q.push(video(crate::config::PerformanceMode::Performance), D::ZERO);

        // 4 Resize + 2 CompressVideo.
        assert_eq!(q.start(D::from_secs(1)).unwrap().len(), 6);
    }

    #[test]
    fn a_complete_selection_starts_without_waiting() {
        let mut q = Queue::default();
        let mut selection = job(Format::Jpeg);
        selection.files = ["a.png", "b.png", "a.png"].map(PathBuf::from).into();
        q.push(selection, D::from_millis(20));
        assert_eq!(q.deadline(), Some(D::from_millis(20)));
        assert_eq!(q.start(D::from_millis(20)).unwrap().len(), 2);
        q.finish(D::from_millis(30));
        // It does not cut short the wait for files that arrive one by one.
        q.push(job(Format::Png), D::from_millis(40));
        let mut selection = job(Format::Webp);
        selection.files.push("c.png".into());
        q.push(selection, D::from_millis(50));
        assert!(q.start(D::from_millis(339)).is_none());
        assert_eq!(q.start(D::from_millis(340)).unwrap().len(), 3);
    }

    #[test]
    fn accepts_during_work_and_waits_after_last_connection() {
        let mut q = Queue::default();
        q.push(job(Format::Jpeg), D::ZERO);
        assert_eq!(q.start(DEBOUNCE).unwrap().len(), 1);
        q.push(job(Format::Jpeg), D::from_secs(1));
        q.push(job(Format::Ico), D::from_secs(1));
        assert!(q.start(D::from_secs(5)).is_none());
        assert!(!q.can_exit(D::from_secs(5)));
        q.finish(D::from_secs(5));
        assert_eq!(q.start(D::from_secs(5)).unwrap().len(), 1);
        q.finish(D::from_secs(6));
        q.touch(D::from_secs(7));
        assert!(!q.can_exit(D::from_millis(9999)));
        assert!(q.can_exit(D::from_secs(10)));
        q.push(job(Format::Jpeg), D::from_secs(11));
        assert_eq!(q.start(D::from_secs(12)).unwrap().len(), 1);
    }

    #[test]
    fn combine_groups_single_files_by_folder_and_keeps_multi_file_jobs_separate() {
        let combine = |files: &[&str]| Job {
            files: files.iter().map(PathBuf::from).collect(),
            to: Operation::Action(Action::Combine),
            opts: ImageOptions::default(),
            complete: false,
        };
        let mut q = Queue::default();
        q.push(combine(&["a/one.png"]), D::ZERO);
        q.push(combine(&["a/two.jpg"]), D::from_millis(50));
        q.push(combine(&["a/one.png"]), D::from_millis(100));
        q.push(combine(&["b/three.png"]), D::from_millis(150));
        q.push(combine(&["a/four.png", "a/five.png"]), D::from_millis(200));
        // A classic request in the same folder cannot extend an explicit selection.
        q.push(combine(&["a/late.jpg"]), D::from_millis(700));
        let explicit = q.start(D::from_millis(700)).unwrap();
        assert_eq!(explicit.len(), 1);
        assert_eq!(
            explicit[0].group,
            vec![PathBuf::from("a/four.png"), PathBuf::from("a/five.png")]
        );
        q.finish(D::from_millis(800));
        let other_folder = q.start(D::from_millis(1150)).unwrap();
        assert_eq!(other_folder.len(), 1);
        assert_eq!(other_folder[0].group, vec![PathBuf::from("b/three.png")]);
        q.finish(D::from_millis(1200));
        assert_eq!(q.deadline(), Some(D::from_millis(1700)));
        let tasks = q.start(D::from_millis(1700)).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(
            tasks[0].group,
            vec![
                PathBuf::from("a/one.png"),
                PathBuf::from("a/two.jpg"),
                PathBuf::from("a/late.jpg")
            ]
        );
    }

    #[test]
    fn a_complete_selection_of_one_file_starts_at_once() {
        for to in [
            Operation::Convert(Format::Png),
            Operation::Action(Action::Combine),
        ] {
            let job = |complete| Job {
                files: vec!["one.jpg".into()],
                to,
                opts: ImageOptions::default(),
                complete,
            };
            let mut q = Queue::default();
            q.push(job(true), D::from_millis(5));
            assert_eq!(q.start(D::from_millis(5)).unwrap().len(), 1);
            let mut q = Queue::default();
            q.push(job(false), D::from_millis(5));
            assert!(q.start(D::from_millis(5)).is_none());
        }
        // Workers of older versions refuse fields that they do not know.
        let mut plain = job(Format::Png);
        assert!(!serde_json::to_string(&plain).unwrap().contains("complete"));
        plain.complete = true;
        let sent = serde_json::to_string(&plain).unwrap();
        assert!(serde_json::from_str::<Job>(&sent).unwrap().complete);
    }

    #[test]
    fn explicit_pdf_selections_and_different_actions_never_absorb_single_files() {
        let mut q = Queue::default();
        for (action, names) in [
            (Action::Combine, vec!["a.png", "b.png"]),
            (Action::Combine, vec!["c.png"]),
            (Action::MergePdf, vec!["d.pdf"]),
        ] {
            q.push(
                Job {
                    files: names.into_iter().map(PathBuf::from).collect(),
                    to: Operation::Action(action),
                    opts: ImageOptions::default(),
                    complete: false,
                },
                D::ZERO,
            );
        }
        let tasks = q.start(D::from_secs(1)).unwrap();
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0].group.len(), 2);
        assert_eq!(tasks[1].group, vec![PathBuf::from("c.png")]);
        assert_eq!(tasks[2].group, vec![PathBuf::from("d.pdf")]);
    }

    #[test]
    fn classic_pdf_windows_are_independent_of_other_work_and_stop_at_the_boundary() {
        for action in [Action::Combine, Action::MergePdf] {
            let pdf = |name: &str| Job {
                files: vec![name.into()],
                to: Operation::Action(action),
                opts: ImageOptions::default(),
                complete: false,
            };
            let mut q = Queue::default();
            q.push(pdf("a"), D::ZERO);
            q.push(job(Format::Webp), D::from_millis(10));
            assert_eq!(q.deadline(), Some(D::from_millis(310)));
            let regular = q.start(D::from_millis(310)).unwrap();
            assert_eq!(regular.len(), 1);
            assert!(regular[0].group.is_empty());
            q.push(pdf("b"), D::from_millis(999));
            // Work is still running when the first group expires.
            q.push(pdf("c"), D::from_millis(1999));
            q.finish(D::from_millis(2000));
            let first = q.start(D::from_millis(2000)).unwrap();
            assert_eq!(first.len(), 1);
            assert_eq!(first[0].group, vec![PathBuf::from("a"), PathBuf::from("b")]);
            q.finish(D::from_millis(2100));
            assert!(!q.can_exit(D::from_secs(10)));
            assert!(q.start(D::from_millis(2998)).is_none());
            assert_eq!(
                q.start(D::from_millis(2999)).unwrap()[0].group,
                vec![PathBuf::from("c")]
            );
        }
    }
}
