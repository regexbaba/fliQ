use crate::{convert::image::ImageOptions, convert::Operation};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf, time::Duration};

const DEBOUNCE: Duration = Duration::from_millis(300);
const IDLE: Duration = Duration::from_secs(3);

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Job {
    pub files: Vec<PathBuf>,
    pub to: Operation,
    pub opts: ImageOptions,
}

pub(crate) struct Task {
    pub file: PathBuf,
    pub to: Operation,
    pub opts: ImageOptions,
}

#[derive(Default)]
pub(crate) struct Queue {
    pending: Vec<Task>,
    known: HashSet<(PathBuf, Operation)>,
    running: Vec<(PathBuf, Operation)>,
    ready_at: Duration,
    idle_since: Duration,
}

impl Queue {
    pub fn push(&mut self, job: Job, now: Duration) {
        self.ready_at = now + DEBOUNCE;
        self.idle_since = now;
        for file in job.files {
            if self.known.insert((file.clone(), job.to)) {
                self.pending.push(Task {
                    file,
                    to: job.to,
                    opts: job.opts,
                });
            }
        }
    }

    pub fn start(&mut self, now: Duration) -> Option<Vec<Task>> {
        if self.pending.is_empty() || !self.running.is_empty() || now < self.ready_at {
            return None;
        }
        let tasks = std::mem::take(&mut self.pending);
        self.running
            .extend(tasks.iter().map(|t| (t.file.clone(), t.to)));
        Some(tasks)
    }

    pub fn finish(&mut self, now: Duration) {
        for key in self.running.drain(..) {
            self.known.remove(&key);
        }
        self.idle_since = now;
    }

    pub fn deadline(&self) -> Option<Duration> {
        if !self.running.is_empty() {
            None
        } else if self.pending.is_empty() {
            Some(self.idle_since + IDLE)
        } else {
            Some(self.ready_at)
        }
    }

    pub fn can_exit(&self, now: Duration) -> bool {
        self.pending.is_empty() && self.running.is_empty() && now >= self.idle_since + IDLE
    }

    pub fn touch(&mut self, now: Duration) {
        self.idle_since = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::Format;
    use Duration as D;
    fn job(to: Format) -> Job {
        Job {
            files: vec!["one.png".into(), "one.png".into()],
            to: Operation::Convert(to),
            opts: ImageOptions::default(),
        }
    }

    #[test]
    fn debounce_restarts_and_deduplicates_by_target() {
        let mut q = Queue::default();
        q.push(job(Format::Jpeg), D::ZERO);
        q.push(job(Format::Jpeg), D::from_millis(250));
        q.push(job(Format::Webp), D::from_millis(260));
        assert_eq!(q.deadline(), Some(D::from_millis(560)));
        assert!(q.start(D::from_millis(559)).is_none());
        assert_eq!(q.start(D::from_millis(560)).unwrap().len(), 2);
        assert_eq!(q.deadline(), None);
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
}
