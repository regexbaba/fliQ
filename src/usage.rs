//! Local, private conversion counts that move the most used target to the
//! top of a menu. Nothing leaves the machine; the data lives in usage.json
//! next to config.toml.

use crate::{
    config::{self, write_atomic},
    error::Result,
    formats::Format,
    log,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

/// Conversions from one source extension before its menu adapts.
pub const ADAPTIVE_THRESHOLD: u64 = 5;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// `counts[source extension][target extension]`
    #[serde(default)]
    pub counts: BTreeMap<String, BTreeMap<String, u64>>,
}

pub fn path() -> Option<PathBuf> {
    config::config_dir().map(|d| d.join("usage.json"))
}

impl Usage {
    pub fn load() -> Usage {
        path().map(|p| Self::load_from(&p)).unwrap_or_default()
    }

    /// A missing or corrupt file is an empty history.
    pub fn load_from(path: &Path) -> Usage {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&path().ok_or_else(missing_dir)?)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        let _lock = lock(path)?;
        self.save_locked(path)
    }

    fn save_locked(&self, path: &Path) -> Result<()> {
        write_atomic(path, &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    fn total(&self, source_ext: &str) -> u64 {
        self.counts
            .get(source_ext)
            .map(|c| c.values().fold(0u64, |sum, n| sum.saturating_add(*n)))
            .unwrap_or(0)
    }

    /// The target that adaptive ordering would promote, independent of menu order.
    fn leader(&self, source_ext: &str) -> Option<&str> {
        if self.total(source_ext) < ADAPTIVE_THRESHOLD {
            return None;
        }
        let mut best: Option<(&str, u64)> = None;
        for (target, &count) in self.counts.get(source_ext)? {
            if count > best.map_or(0, |b| b.1) {
                best = Some((target, count));
            }
        }
        best.map(|b| b.0)
    }

    fn add(&mut self, source: Format, target: Format) -> bool {
        if source == target {
            return false;
        }
        let ext = source.extension();
        let before = self.leader(ext).map(str::to_owned);
        let count = self
            .counts
            .entry(ext.to_owned())
            .or_default()
            .entry(target.extension().to_owned())
            .or_default();
        *count = count.saturating_add(1);
        before.as_deref() != self.leader(ext)
    }

    /// Move the most used enabled target to the front once a source extension
    /// has at least [`ADAPTIVE_THRESHOLD`] recorded conversions. Ties keep the
    /// existing order, and the remaining targets keep their relative order.
    pub fn reorder_targets(&self, source_ext: &str, targets: &mut Vec<Format>, enabled: bool) {
        if !enabled || targets.len() < 2 {
            return;
        }
        let Some(counts) = self.counts.get(source_ext) else {
            return;
        };
        if self.total(source_ext) < ADAPTIVE_THRESHOLD {
            return;
        }
        let mut best_idx = 0;
        let mut best_count = 0;
        for (index, target) in targets.iter().enumerate() {
            let count = counts.get(target.extension()).copied().unwrap_or(0);
            if count > best_count {
                best_count = count;
                best_idx = index;
            }
        }
        if best_idx > 0 {
            let top = targets.remove(best_idx);
            targets.insert(0, top);
        }
    }
}

// Keep this sidecar even on reset. Replacing usage.json changes its file
// identity, so locking the JSON itself would let other writers bypass us.
pub(crate) fn lock(path: &Path) -> Result<fs::File> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let file = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("usage.lock"))?;
    file.lock()?;
    Ok(file)
}

fn load_locked(path: &Path) -> Result<Usage> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Usage::default()),
        Err(e) => Err(e.into()),
    }
}

fn refresh(before: &Usage, after: &Usage) {
    if let Err(error) = crate::shell::refresh_adaptive(before, after) {
        log::report(&format!(
            "warning: could not refresh adaptive menu: {error}"
        ));
    }
}

fn missing_dir() -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        "roaming configuration directory unavailable",
    )
}

/// Record one successful conversion, logging instead of failing the job.
pub fn record(source: Format, target: Format) {
    record_all(&[(source, target)]);
}

/// Record several conversions with a single read and atomic write.
pub fn record_all(pairs: &[(Format, Format)]) {
    if pairs.iter().all(|(source, target)| source == target) {
        return;
    }
    let result = path()
        .ok_or_else(|| missing_dir().into())
        .and_then(|p| record_locked(&p, pairs, true));
    if let Err(e) = result {
        log::report(&format!("warning: could not update usage.json: {e}"));
    }
}

/// Returns `Ok(true)` when the adaptive leader for the source appeared or changed.
pub fn record_at(path: &Path, source: Format, target: Format) -> Result<bool> {
    record_all_at(path, &[(source, target)])
}

fn record_all_at(path: &Path, pairs: &[(Format, Format)]) -> Result<bool> {
    record_locked(path, pairs, false)
}

fn record_locked(path: &Path, pairs: &[(Format, Format)], notify: bool) -> Result<bool> {
    if pairs.iter().all(|(a, b)| a == b) {
        return Ok(false);
    }
    let _lock = lock(path)?;
    let mut usage = load_locked(path)?;
    let before = notify.then(|| usage.clone());
    let mut changed = false;

    for &(source, target) in pairs {
        if source != target {
            changed |= usage.add(source, target);
        }
    }
    usage.save_locked(path)?;
    if let Some(before) = before {
        // Even a non-leading target may win when some formats are disabled.
        if pairs
            .iter()
            .any(|(src, _)| usage.total(src.extension()) >= ADAPTIVE_THRESHOLD)
        {
            refresh(&before, &usage);
        }
    }
    Ok(changed)
}

pub fn clear() -> Result<()> {
    let path = path().ok_or_else(missing_dir)?;
    let _lock = lock(&path)?;
    let before = load_locked(&path)?;
    clear_locked(&path)?;
    if !before.counts.is_empty() {
        refresh(&before, &Usage::default());
    }
    Ok(())
}

pub fn clear_at(path: &Path) -> Result<()> {
    let _lock = lock(path)?;
    clear_locked(path)
}

fn clear_locked(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Format::*;

    fn usage(entries: &[(Format, u64)]) -> Usage {
        let mut usage = Usage::default();
        for &(target, count) in entries {
            usage
                .counts
                .entry("webp".into())
                .or_default()
                .insert(target.extension().into(), count);
        }
        usage
    }

    fn webp_targets() -> Vec<Format> {
        vec![Png, Jpeg, Gif, Ico]
    }

    #[test]
    fn four_uses_do_not_reorder() {
        let mut targets = webp_targets();
        usage(&[(Ico, 4)]).reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, webp_targets());
        let mut targets = webp_targets();
        usage(&[(Ico, 3), (Gif, 1)]).reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, webp_targets());
    }

    #[test]
    fn fifth_use_moves_most_used_to_top() {
        let mut targets = webp_targets();
        usage(&[(Ico, 5)]).reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, [Ico, Png, Jpeg, Gif]);
        let mut targets = webp_targets();
        usage(&[(Gif, 3), (Png, 1), (Ico, 1)]).reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, [Gif, Png, Jpeg, Ico]);
        // Another source extension is unaffected.
        let mut targets = webp_targets();
        usage(&[(Ico, 50)]).reorder_targets("png", &mut targets, true);
        assert_eq!(targets, webp_targets());
    }

    #[test]
    fn ties_keep_existing_order() {
        let mut targets = webp_targets();
        usage(&[(Gif, 3), (Ico, 3)]).reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, [Gif, Png, Jpeg, Ico]);
        let mut targets = webp_targets();
        usage(&[(Png, 4), (Ico, 4)]).reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, webp_targets());
    }

    #[test]
    fn disabled_or_short_menus_never_reorder() {
        let mut targets = webp_targets();
        usage(&[(Ico, 100)]).reorder_targets("webp", &mut targets, false);
        assert_eq!(targets, webp_targets());
        let mut single = vec![Ico];
        usage(&[(Ico, 100)]).reorder_targets("webp", &mut single, true);
        assert_eq!(single, [Ico]);
        // Counts for disabled targets still count toward the threshold but
        // only enabled targets can be promoted.
        let mut targets = vec![Png, Jpeg];
        usage(&[(Ico, 10), (Jpeg, 1)]).reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, [Jpeg, Png]);
    }

    #[test]
    fn persistence_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fliQ/usage.json");
        assert_eq!(Usage::load_from(&path), Usage::default());
        assert!(!record_at(&path, Webp, Webp).unwrap());
        assert!(!path.exists());
        for _ in 0..4 {
            assert!(!record_at(&path, Webp, Ico).unwrap());
        }
        assert!(record_at(&path, Webp, Ico).unwrap());
        assert!(!record_at(&path, Webp, Ico).unwrap());
        assert!(!record_at(&path, Webp, Png).unwrap());
        let loaded = Usage::load_from(&path);
        assert_eq!(loaded.counts["webp"]["ico"], 6);
        assert_eq!(loaded.counts["webp"]["png"], 1);
        let mut targets = webp_targets();
        loaded.reorder_targets("webp", &mut targets, true);
        assert_eq!(targets, [Ico, Png, Jpeg, Gif]);
        // PNG ties ICO at 6 without taking over, then overtakes it at 7.
        for _ in 0..5 {
            assert!(!record_at(&path, Webp, Png).unwrap());
        }
        assert!(record_at(&path, Webp, Png).unwrap());
        assert!(record_all_at(&path, &[(Jpeg, Png), (Png, Jpeg)]).is_ok());
        assert_eq!(Usage::load_from(&path).counts.len(), 3);
        assert!(path.with_extension("lock").is_file());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
        clear_at(&path).unwrap();
        assert!(!path.exists());
        clear_at(&path).unwrap();
        assert_eq!(Usage::load_from(&path), Usage::default());
    }

    #[test]
    fn reset_waits_for_active_writer_and_reuses_lock() {
        use std::sync::mpsc;
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("usage.json");
        let held = lock(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|s| {
            let pending = s.spawn(|| {
                tx.send(()).unwrap();
                clear_at(&path).unwrap();
                tx.send(()).unwrap();
            });
            rx.recv().unwrap();
            assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
            usage(&[(Jpeg, 5)]).save_locked(&path).unwrap();
            drop(held);
            pending.join().unwrap();
        });
        assert!(!path.exists());
        record_at(&path, Webp, Ico).unwrap();
        assert_eq!(Usage::load_from(&path).counts["webp"]["ico"], 1);
    }

    #[test]
    fn corrupt_file_is_empty_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("usage.json");
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(Usage::load_from(&path), Usage::default());
        assert!(!record_at(&path, Png, Jpeg).unwrap());
        assert_eq!(Usage::load_from(&path).counts["png"]["jpg"], 1);
    }
}
