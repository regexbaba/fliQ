//! Keeps one window of each kind per user, so that two windows cannot overwrite
//! each other's changes.
use crate::config;
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    thread,
    time::Duration,
};
use windows::Win32::{
    Foundation::{ERROR_SHARING_VIOLATION, GENERIC_WRITE, HWND},
    Storage::FileSystem::{DELETE, FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_READ},
    UI::WindowsAndMessaging::{IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE},
};

/// The lock files of the two windows, which may be open side by side.
pub const SETTINGS: &str = "settings.lock";
pub const CUSTOM: &str = "custom.lock";

/// Held while a window runs. Windows removes the file when the process ends.
pub struct Only(Option<File>);

impl Only {
    /// Returns `None` after bringing the window that is already open to the front.
    pub fn claim(name: &str) -> Option<Self> {
        let Some(dir) = config::config_dir() else {
            return Some(Self(None));
        };
        let _ = fs::create_dir_all(&dir);
        let path = dir.join(name);
        // The other process may still be opening its window, or closing.
        for _ in 0..100 {
            match lock(&path) {
                Ok(file) => return Some(Self(Some(file))),
                Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) => {
                    if show(&path) {
                        return None;
                    }
                }
                // Settings is still useful where the lock cannot be written.
                Err(_) => return Some(Self(None)),
            }
            thread::sleep(Duration::from_millis(100));
        }
        None
    }

    /// Bring the window of another process to the front, if there is one.
    pub(crate) fn show(name: &str) -> bool {
        config::config_dir().is_some_and(|dir| show(&dir.join(name)))
    }

    /// Records the window for later starts.
    pub fn opened(&mut self, window: isize) {
        if let Some(file) = &mut self.0 {
            let _ = writeln!(file, "{window}");
        }
    }
}

fn lock(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .access_mode(GENERIC_WRITE.0 | DELETE.0)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
        .open(path)
}

fn window(path: &Path) -> Option<isize> {
    let text = fs::read_to_string(path).ok()?;
    text.strip_suffix('\n')?.parse().ok()
}

fn show(path: &Path) -> bool {
    let Some(window) = window(path) else {
        return false;
    };
    let window = HWND(window as *mut _);
    // SAFETY: Windows checks the handle, and a stale one only fails.
    unsafe {
        if !IsWindow(Some(window)).as_bool() {
            return false;
        }
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_holder_at_a_time_and_nothing_left_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.lock");
        let mut first = Only(Some(lock(&path).unwrap()));
        assert_eq!(window(&path), None);
        let error = lock(&path).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION.0 as i32));
        first.opened(4242);
        assert_eq!(window(&path), Some(4242));
        // A window that is gone does not count as shown.
        first.opened(-1);
        assert!(!show(&path));
        drop(first);
        assert!(!path.exists());
        drop(lock(&path).unwrap());
    }
}
