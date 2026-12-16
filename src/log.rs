use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: u64 = 1024 * 1024;

pub(crate) fn report(message: &str) {
    if let Some(base) = env::var_os("LOCALAPPDATA") {
        let dir = Path::new(&base).join("fliQ").join("logs");
        if append(&dir, message).is_ok() {
            return;
        }
    }
    let _ = writeln!(io::stderr(), "{message}");
}

fn append(dir: &Path, message: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    // Keep the lock on a separate file so rotation can rename the log.
    let lock = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("fliq.lock"))?;
    lock.lock()?;
    let active = dir.join("fliq.log");
    let previous = dir.join("fliq.log.1");
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut line = format!(
        "[{timestamp}] [pid={}] {}",
        std::process::id(),
        message.trim_end()
    );
    line.truncate(line.floor_char_boundary(LIMIT as usize - 1));
    line.push('\n');
    if active.try_exists()? && active.metadata()?.len() + line.len() as u64 > LIMIT {
        if previous.try_exists()? {
            fs::rename(&previous, dir.join("fliq.log.2"))?;
        }
        fs::rename(&active, &previous)?;
    }
    File::options()
        .create(true)
        .append(true)
        .open(active)?
        .write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_errors_keep_each_record() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        std::thread::scope(|scope| {
            for index in 0..8 {
                scope.spawn(move || append(path, &format!("entry-{index}")).unwrap());
            }
        });
        let text = fs::read_to_string(path.join("fliq.log")).unwrap();
        assert_eq!(text.lines().count(), 8);
        for index in 0..8 {
            assert!(text.contains(&format!("entry-{index}\n")));
        }
    }

    #[test]
    fn rotates_and_keeps_three_logs() {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..5 {
            append(
                dir.path(),
                &format!("{index}{}", "x".repeat(LIMIT as usize)),
            )
            .unwrap();
        }
        for (suffix, index) in [("", 4), (".1", 3), (".2", 2)] {
            let text = fs::read_to_string(dir.path().join(format!("fliq.log{suffix}"))).unwrap();
            assert_eq!(text.len(), LIMIT as usize);
            assert!(text.contains(&format!("] {index}xxx")));
        }
        assert!(!dir.path().join("fliq.log.3").exists());
    }
}
