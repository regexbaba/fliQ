//! Concurrency budgets, not hard limits on native allocations or OS threads.
use crate::{
    config::{Config, PerformanceMode},
    error::{FliqError, Result},
};

#[cfg(windows)]
fn available_mib() -> Option<usize> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the output struct has the required length and lives through the call.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some((status.ullAvailPhys >> 20) as usize)
}

#[cfg(not(windows))]
fn available_mib() -> Option<usize> {
    None
}

fn budget(mode: PerformanceMode, cpus: usize, free: Option<usize>) -> (usize, usize) {
    // Leave headroom for other apps and for work already in flight.
    let (threads, ram) = match mode {
        PerformanceMode::Eco => (cpus.div_ceil(3), free.map(|m| m / 3)),
        PerformanceMode::Balanced => (cpus.div_ceil(2), free.map(|m| m / 2)),
        PerformanceMode::Performance => (cpus, free.map(|m| m - m / 4)),
    };
    (threads.max(1), ram.unwrap_or(usize::MAX))
}

pub(crate) fn workers(config: &Config) -> std::io::Result<usize> {
    let cpus = std::thread::available_parallelism()?.get();
    let (threads, ram) = budget(config.performance_mode, cpus, available_mib());
    // Without a reading, assume what a modest computer can spare.
    let shared = if ram == usize::MAX { 2048 } else { ram as u64 };
    LIMIT.store(shared << 20, Ordering::Relaxed);
    Ok(config.threads(cpus).min(threads).min((ram / 128).max(1)))
}

/// How many files to work on at a time. The shared pool gets as many threads for
/// the parts of a picture.
///
/// Files must never be tasks of a Rayon pool. A thread that holds a reservation
/// and waits for the parts of its picture would pick up the next file meanwhile,
/// and that file waits for the same reservation forever.
pub(crate) fn task_threads(config: &Config) -> std::io::Result<usize> {
    let threads = workers(config)?;
    // Fails only when the pool exists already.
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global();
    Ok(threads)
}

#[cfg(any(windows, test))]
type Work = Box<dyn FnOnce() + Send>;

/// Threads that take one file after the other. They end with the last sender.
#[cfg(any(windows, test))]
pub(crate) fn crew(threads: usize) -> std::io::Result<std::sync::mpsc::Sender<Work>> {
    let (sender, receiver) = std::sync::mpsc::channel::<Work>();
    let receiver = Arc::new(Mutex::new(receiver));
    for _ in 0..threads.max(1) {
        let receiver = receiver.clone();
        std::thread::Builder::new().spawn(move || loop {
            let next = receiver
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv();
            let Ok(work) = next else { break };
            // The queue would wait forever for a task that is gone.
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
                std::process::abort();
            }
        })?;
    }
    Ok(sender)
}

// Take the entire budget for media, PDF and unknown inputs. Still images run
// side by side while their estimated memory fits. Acquire once per outer task,
// never from nested Rayon work.
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex, PoisonError,
    },
};
/// Bytes that images may use together, set with the size of the worker pool.
static LIMIT: AtomicU64 = AtomicU64::new(0);
/// Bytes and tasks in flight.
static USED: Mutex<(u64, usize)> = Mutex::new((0, 0));
static READY: Condvar = Condvar::new();

thread_local! {
    /// Set while a worker thread runs a task that the user can cancel.
    static CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Tasks on this thread stop with `Cancelled` instead of starting once the flag is set.
#[cfg(any(windows, test))]
pub(crate) fn cancel_with(flag: Arc<AtomicBool>) {
    CANCEL.set(Some(flag));
}

pub(crate) fn check_cancelled() -> Result<()> {
    if CANCEL.with_borrow(|flag| flag.as_ref().is_some_and(|f| f.load(Ordering::Relaxed))) {
        Err(FliqError::Cancelled)
    } else {
        Ok(())
    }
}

pub(crate) struct Reservation(u64);

/// Rough peak memory of an image task, or `None` when it should run alone.
/// `copies` counts decoded copies of the image that the task may hold.
fn estimate(path: &std::path::Path, copies: u64) -> Option<u64> {
    use crate::formats::Format;
    use image::{ImageDecoder, ImageReader};
    fn decoded_size(decoder: impl ImageDecoder) -> u64 {
        let (w, h) = decoder.dimensions();
        // Encoders expand smaller pixels to four channels.
        decoder.total_bytes().max(u64::from(w) * u64::from(h) * 4)
    }
    let format = crate::formats::detect(path).ok()?;
    let decoded = match format {
        Format::Heic => {
            let (w, h) = crate::documents::heif::dimensions(path)?;
            u64::from(w) * u64::from(h) * 4
        }
        Format::Avif => {
            let (w, h) = crate::convert::avif::dimensions(path)?;
            // The decoder keeps its own planes next to the finished picture.
            u64::from(w) * u64::from(h) * 8
        }
        Format::Tiff => {
            // A later page can be much larger than the first. Run those files alone.
            let pages = crate::convert::tiff::pages(path).ok()?;
            let [page] = pages.as_slice() else {
                return None;
            };
            let decoder = page.reader(path).ok()?.into_decoder().ok()?;
            decoded_size(decoder)
        }
        Format::Jpeg | Format::Png | Format::Webp | Format::Bmp => {
            if crate::convert::animation::is_animated(path, format) {
                return None;
            }
            let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
            let decoder = reader.into_decoder().ok()?;
            decoded_size(decoder)
        }
        _ => return None,
    };
    // Some encoders read the whole file, and all of them need some buffers.
    let file = path.metadata().ok()?.len();
    Some(
        decoded
            .saturating_mul(copies)
            .saturating_add(file * 2)
            .saturating_add(16 << 20),
    )
}

fn fits((sum, tasks): (u64, usize), bytes: u64, limit: u64) -> bool {
    // An image above the limit still runs, but alone.
    tasks == 0 || sum.saturating_add(bytes) <= limit
}

impl Reservation {
    pub(crate) fn exclusive() -> Result<Self> {
        Self::reserve(u64::MAX).unless_cancelled()
    }

    /// The wait for memory can be long, and the user may have cancelled meanwhile.
    fn unless_cancelled(self) -> Result<Self> {
        check_cancelled()?;
        Ok(self)
    }

    pub(crate) fn image(path: &std::path::Path, copies: u64) -> Result<Self> {
        // No worker pool was set up, so nothing is known about the budget.
        match LIMIT.load(Ordering::Relaxed) {
            0 => Self::exclusive(),
            _ => Self::reserve(estimate(path, copies).unwrap_or(u64::MAX)).unless_cancelled(),
        }
    }

    fn reserve(bytes: u64) -> Self {
        let limit = LIMIT.load(Ordering::Relaxed);
        let used = USED.lock().unwrap_or_else(PoisonError::into_inner);
        let mut used = READY
            .wait_while(used, |used| !fits(*used, bytes, limit))
            .unwrap_or_else(PoisonError::into_inner);
        used.0 = used.0.saturating_add(bytes);
        used.1 += 1;
        Self(bytes)
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut used = USED.lock().unwrap_or_else(PoisonError::into_inner);
        used.1 -= 1;
        // Nothing can join a task that took everything, so no sum saturates.
        used.0 -= self.0;
        READY.notify_all();
    }
}

#[cfg(windows)]
pub(crate) fn media_threads(opts: &crate::convert::image::ImageOptions) -> String {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    let limit = media_limit(
        opts.performance_mode,
        opts.max_threads,
        cpus,
        available_mib(),
    );
    let ceiling = match opts.performance_mode {
        PerformanceMode::Eco => 1,
        PerformanceMode::Balanced => 2,
        PerformanceMode::Performance => 4,
    };
    limit.min(ceiling).to_string()
}

/// Threads that save PDF pages while the next page is drawn. With none, both
/// happen in turn, as in Eco mode.
pub(crate) fn page_encoders(opts: &crate::convert::image::ImageOptions) -> usize {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    let limit = media_limit(
        opts.performance_mode,
        opts.max_threads,
        cpus,
        available_mib(),
    );
    let ceiling = match opts.performance_mode {
        PerformanceMode::Eco => 0,
        PerformanceMode::Balanced => 2,
        PerformanceMode::Performance => 4,
    };
    limit.saturating_sub(1).min(ceiling)
}

fn media_limit(
    mode: PerformanceMode,
    max_threads: usize,
    cpus: usize,
    free: Option<usize>,
) -> usize {
    let (threads, ram) = budget(mode, cpus, free);
    let cap = if max_threads == 0 {
        threads
    } else {
        threads.min(max_threads)
    };
    cap.min((ram / 128).max(1))
}

#[cfg(windows)]
pub(crate) fn decoder_threads(
    opts: &crate::convert::image::ImageOptions,
    codec: Option<&str>,
) -> String {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    let limit = media_limit(
        opts.performance_mode,
        opts.max_threads,
        cpus,
        available_mib(),
    );
    decode_limit(opts.performance_mode, codec, limit).to_string()
}

#[cfg(any(windows, test))]
fn decode_limit(mode: PerformanceMode, codec: Option<&str>, limit: usize) -> usize {
    // Called only for large NVENC transcodes. MPEG-4 Part 2 can overlap
    // frame decoding with upload without expanding the NVENC surface queue.
    match (mode, codec) {
        (PerformanceMode::Eco, _) => 1,
        (_, Some("mpeg4")) => limit.min(5),
        _ => limit.min(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nvenc_decode_respects_profile_cpu_memory_and_manual_limits() {
        use PerformanceMode::{Balanced, Eco, Performance};
        let count = |mode, max, cpus, free| {
            decode_limit(
                mode,
                Some("mpeg4"),
                media_limit(mode, max, cpus, Some(free)),
            )
        };
        assert_eq!(count(Balanced, 0, 12, 4096), 5);
        assert_eq!(count(Eco, 0, 12, 4096), 1);
        assert_eq!(count(Performance, 3, 12, 4096), 3);
        assert_eq!(count(Balanced, 0, 4, 4096), 2);
        assert_eq!(count(Balanced, 0, 12, 512), 2);
        assert_eq!(count(Balanced, 1, 12, 4096), 1);
        assert_eq!(decode_limit(Performance, Some("hevc"), 8), 2);
        assert_eq!(decode_limit(Balanced, None, 8), 2);
    }

    #[test]
    fn images_share_the_budget_and_everything_else_runs_alone() {
        const MIB: u64 = 1 << 20;
        let limit = 1024 * MIB;
        assert!(fits((0, 0), 400 * MIB, limit));
        assert!(fits((400 * MIB, 1), 400 * MIB, limit));
        assert!(!fits((800 * MIB, 2), 400 * MIB, limit));
        // Too large for the budget, or not an image: only with nothing else.
        for alone in [2048 * MIB, u64::MAX] {
            assert!(fits((0, 0), alone, limit));
            assert!(!fits((MIB, 1), alone, limit));
            assert!(!fits((alone, 1), MIB, limit));
        }
    }

    #[test]
    fn estimates_follow_the_decoded_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.png");
        image::RgbImage::new(1000, 500).save(&path).unwrap();
        let one = estimate(&path, 1).unwrap();
        assert_eq!(estimate(&path, 4).unwrap() - one, 3 * 1000 * 500 * 4);
        assert!(one > 16 << 20);
        // One byte per pixel in the file still becomes four in memory.
        image::GrayImage::new(1000, 500).save(&path).unwrap();
        assert!(estimate(&path, 1).unwrap() >= 1000 * 500 * 4 + (16 << 20));
        let text = dir.path().join("notes.png");
        std::fs::write(&text, "not a picture").unwrap();
        assert_eq!(estimate(&text, 1), None);
    }

    #[test]
    fn a_task_cancelled_while_it_waits_does_not_start() {
        let first = Reservation::exclusive().unwrap();
        let flag = Arc::new(AtomicBool::new(false));
        let cancel = flag.clone();
        let waiting = std::thread::spawn(move || {
            cancel_with(cancel);
            Reservation::exclusive().map(drop)
        });
        std::thread::sleep(std::time::Duration::from_millis(30));
        flag.store(true, Ordering::Relaxed);
        drop(first);
        assert!(matches!(waiting.join().unwrap(), Err(FliqError::Cancelled)));
        // Other threads and the memory it asked for are not affected.
        drop(Reservation::exclusive().unwrap());
    }

    #[test]
    fn files_that_wait_for_memory_never_block_the_one_that_has_it() {
        use rayon::prelude::*;
        let crew = crew(4).unwrap();
        let (done, all) = std::sync::mpsc::channel();
        for _ in 0..40 {
            let done = done.clone();
            crew.send(Box::new(move || {
                let _reservation = Reservation::exclusive().unwrap();
                (0..64).into_par_iter().for_each(|_| {
                    std::thread::sleep(std::time::Duration::from_micros(50));
                });
                done.send(()).unwrap();
            }))
            .unwrap();
        }
        for _ in 0..40 {
            all.recv_timeout(std::time::Duration::from_secs(60))
                .unwrap();
        }
    }

    #[test]
    fn heavy_task_waits_for_small_tasks() {
        let small = Reservation::reserve(1);
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _all = Reservation::exclusive().unwrap();
            tx.send(()).unwrap();
        });
        assert!(rx
            .recv_timeout(std::time::Duration::from_millis(30))
            .is_err());
        drop(small);
        handle.join().unwrap();
        rx.recv().unwrap();
    }
}
