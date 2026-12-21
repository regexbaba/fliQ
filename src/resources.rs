//! Concurrency budgets, not hard limits on native allocations or OS threads.
use crate::config::{Config, PerformanceMode};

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
    // Up to four small conversions may share the process budget.
    Ok(config
        .threads(cpus)
        .min(threads)
        .min((ram / 128).clamp(1, 4)))
}

// Take the entire budget for media, PDF, unknown inputs and expensive actions.
// Only small, bounded raster conversions can run side by side. Acquire once
// per outer task, never from nested Rayon work.
use std::sync::{Condvar, Mutex, PoisonError};
static USED: Mutex<usize> = Mutex::new(0);
static READY: Condvar = Condvar::new();
const CAPACITY: usize = 4;

pub(crate) struct Reservation(usize);

impl Reservation {
    pub(crate) fn exclusive() -> Self {
        Self::reserve(CAPACITY)
    }

    pub(crate) fn conversion(path: &std::path::Path) -> Self {
        use image::{ImageFormat, ImageReader};
        let small = || {
            if path.metadata().ok()?.len() > 8_000_000 {
                return None;
            }
            let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
            if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
                return None;
            }
            let (w, h) = reader.into_dimensions().ok()?;
            (u64::from(w) * u64::from(h) <= 2_100_000).then_some(())
        };
        if small().is_some() {
            Self::reserve(1)
        } else {
            Self::exclusive()
        }
    }

    fn reserve(units: usize) -> Self {
        let used = USED.lock().unwrap_or_else(PoisonError::into_inner);
        let mut used = READY
            .wait_while(used, |n| *n + units > CAPACITY)
            .unwrap_or_else(PoisonError::into_inner);
        *used += units;
        Self(units)
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut used = USED.lock().unwrap_or_else(PoisonError::into_inner);
        *used -= self.0;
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

#[cfg(any(windows, test))]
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
    fn heavy_task_waits_for_small_tasks() {
        let small = Reservation::reserve(1);
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let _all = Reservation::exclusive();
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
