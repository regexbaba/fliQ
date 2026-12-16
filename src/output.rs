use crate::{
    error::{FliqError, Result},
    formats::Format,
};
use std::{
    fs::File,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

fn candidates(input: &Path, to: Format) -> impl Iterator<Item = PathBuf> + '_ {
    (0..=999).map(move |index| {
        let mut name = input.file_stem().unwrap_or_default().to_owned();
        if index != 0 {
            name.push(format!(" ({index})"));
        }
        name.push(".");
        name.push(to.extension());
        input.with_file_name(name)
    })
}

/// Preview the next candidate. An empty path indicates that all names are taken.
/// Only publication can guarantee the destination is still available.
pub fn output_path(input: &Path, to: Format) -> PathBuf {
    candidates(input, to)
        .find(|path| !path.exists())
        .unwrap_or_default()
}

pub(crate) fn write_atomic(
    input: &Path,
    to: Format,
    encode: impl FnOnce(&mut File) -> Result<()>,
) -> Result<PathBuf> {
    let dir = input
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(dir)?;
    encode(temp.as_file_mut())?;
    temp.as_file().sync_all()?;
    // On Windows persist_noclobber uses MoveFileEx without REPLACE_EXISTING.
    for path in candidates(input, to) {
        if path.try_exists()? {
            continue;
        }
        match temp.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => temp = err.file,
            Err(err) => return Err(err.error.into()),
        }
    }
    Err(FliqError::OutputNamesExhausted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn names_preserve_stem_and_stop_at_999() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("a.b.jpg");
        assert_eq!(output_path(&input, Format::Png), dir.path().join("a.b.png"));
        fs::write(input.with_extension("png"), b"original").unwrap();
        assert_eq!(
            output_path(&input, Format::Png),
            dir.path().join("a.b (1).png")
        );
        let names = candidates(&input, Format::Png);
        assert_eq!(names.size_hint().0, 1000);
        assert_eq!(names.last().unwrap(), dir.path().join("a.b (999).png"));
    }

    #[test]
    fn concurrent_writers_keep_both_results() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("same.jpg");
        let barrier = std::sync::Barrier::new(2);
        let write = |value: u8| {
            write_atomic(&input, Format::Png, |file| {
                file.write_all(&[value])?;
                barrier.wait();
                Ok(())
            })
            .unwrap()
        };
        std::thread::scope(|scope| {
            let first = scope.spawn(|| write(1));
            let second = write(2);
            let first = first.join().unwrap();
            assert_ne!(first, second);
            assert_eq!(fs::read(first).unwrap(), [1]);
            assert_eq!(fs::read(second).unwrap(), [2]);
        });
    }

    #[test]
    fn exhausted_names_leave_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("full.jpg");
        for name in candidates(&input, Format::Png) {
            File::create_new(name).unwrap();
        }
        assert!(output_path(&input, Format::Png).as_os_str().is_empty());
        let result = write_atomic(&input, Format::Png, |_| Ok(()));
        assert!(matches!(result, Err(FliqError::OutputNamesExhausted)));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1000);
    }

    #[test]
    fn failed_encode_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let result = write_atomic(&dir.path().join("a.jpg"), Format::Png, |file| {
            file.write_all(b"partial")?;
            Err(FliqError::UnsupportedFormat)
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
