//! The window that asks for the options of one job. Explorer starts one
//! process per selected file from the classic menu, so the files meet in a
//! small list that the window reads.
use crate::{
    config,
    error::{Code, FliqError, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LIST: &str = "custom.json";
/// A window that was started this recently is still opening.
const OPENING: Duration = Duration::from_secs(8);
/// Files that no window has picked up by now belong to an earlier click.
const STALE: Duration = Duration::from_secs(20);
const MAX_FILES: usize = 5000;

/// The files of one process, and when it added them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Added {
    pub at: u64,
    pub files: Vec<PathBuf>,
    /// The part of the window that the menu entry stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Waiting {
    /// When a window was last started.
    started: u64,
    added: Vec<Added>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn within(at: u64, now: u64, limit: Duration) -> bool {
    now.saturating_sub(at) < limit.as_millis() as u64
}

/// Change the list while no other process does.
fn update<T>(dir: &Path, change: impl FnOnce(&mut Waiting) -> T) -> Result<T> {
    fs::create_dir_all(dir)?;
    let mut file = File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(dir.join(LIST))?;
    file.lock()?;
    let mut text = String::new();
    // A damaged list only loses a selection, which can be made again.
    let mut waiting = match file.read_to_string(&mut text) {
        Ok(_) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Waiting::default(),
    };
    let result = change(&mut waiting);
    let bytes = serde_json::to_vec(&waiting)?;
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(&bytes)?;
    Ok(result)
}

/// Add files, and tell whether a window has to be started for them.
fn add(
    dir: &Path,
    files: Vec<PathBuf>,
    section: Option<&str>,
    now: u64,
    open: bool,
) -> Result<bool> {
    update(dir, |waiting| {
        waiting.added.retain(|added| within(added.at, now, STALE));
        waiting.added.push(Added {
            at: now,
            files,
            section: section.map(str::to_owned),
        });
        let start = !open && !within(waiting.started, now, OPENING);
        if start {
            waiting.started = now;
        }
        start
    })
}

fn take_from(dir: &Path) -> Result<Vec<Added>> {
    // The window asks often. Skip the lock while nothing can be there.
    let empty = br#""added":[]}"#;
    match fs::read(dir.join(LIST)) {
        Ok(bytes) if bytes.ends_with(empty) => return Ok(Vec::new()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        // Another process may hold the lock right now.
        _ => {}
    }
    update(dir, |waiting| std::mem::take(&mut waiting.added))
}

fn dir() -> Result<PathBuf> {
    config::config_dir().ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound).into())
}

/// Hand files to the window that is open, or open one. It shows `section` first.
pub fn open(files: &[PathBuf], section: Option<&str>) -> Result<()> {
    let files = files
        .iter()
        .map(std::path::absolute)
        .collect::<std::io::Result<Vec<_>>>()?;
    let running = crate::settings_window::Only::show(crate::settings_window::CUSTOM);
    if add(&dir()?, files, section, now(), running)? {
        let program = std::env::current_exe()?.with_file_name("fliq-settings.exe");
        Command::new(program)
            .arg("--custom")
            // The mark belongs to this request, not to what the window starts.
            .env_remove(crate::queue::COMPLETE)
            .spawn()
            .map_err(|e| FliqError::Start("fliQ Settings", e))?;
    }
    Ok(())
}

/// Files that were added since the last call. For the window itself.
pub fn take() -> Result<Vec<Added>> {
    take_from(&dir()?)
}

/// The window can be found from now on, so a click after it closes may start
/// the next one at once.
pub fn opened() -> Result<()> {
    update(&dir()?, |waiting| waiting.started = 0)
}

/// What the window asked for. Everything ends up as the arguments of the
/// command line, which validates them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Choice {
    Aspect {
        ratio: crate::convert::aspect::Ratio,
        fill: crate::convert::aspect::Fill,
        #[serde(default)]
        full: bool,
        limit_kb: Option<u32>,
    },
    Resize {
        exact: crate::convert::exact::Exact,
        shape: Option<crate::convert::exact::Shape>,
        to: Option<String>,
        limit_kb: Option<u32>,
    },
    FitSize {
        kb: u32,
    },
    FitVideo {
        kb: u32,
    },
    CompressPdf,
    ExtractPages {
        pages: String,
    },
    LockPdf {
        password: crate::secret::Secret,
    },
    UnlockPdf {
        password: crate::secret::Secret,
    },
    ExtractText,
    /// These two make one PDF from the files in the order of the window.
    CombinePdf,
    MergePdf,
}

impl Choice {
    /// Whether the order of the files matters.
    pub fn joins(&self) -> bool {
        matches!(self, Self::CombinePdf | Self::MergePdf)
    }

    /// Whether the command line accepts the values.
    pub fn valid(&self) -> bool {
        if let Self::ExtractPages { pages } = self {
            return crate::documents::edit::ranges(pages, 65535).is_ok();
        }
        let mut args = self.args();
        args.extend(["--".into(), r"C:\a".into()]);
        serde_json::to_vec(&args).is_ok_and(|json| crate::read_shell_batch(&json[..]).is_ok())
    }

    /// `--name=value` keeps a value that starts with a dash from being taken
    /// for another option.
    fn args(&self) -> Vec<String> {
        use clap::ValueEnum;
        let name = |value: Option<clap::builder::PossibleValue>| {
            value.map(|v| v.get_name().to_owned()).unwrap_or_default()
        };
        match self {
            Self::Aspect {
                ratio,
                fill,
                full,
                limit_kb,
            } => {
                let mut args = vec![
                    "aspect".to_owned(),
                    format!("--ratio={}", name(ratio.to_possible_value())),
                    format!("--fill={}", name(fill.to_possible_value())),
                ];
                if *full {
                    args.push("--full".into());
                }
                args.extend(limit_kb.map(|kb| format!("--limit={kb}")));
                args
            }
            Self::Resize {
                exact,
                shape,
                to,
                limit_kb,
            } => {
                let mut args = vec!["resize".to_owned(), format!("--exact={exact}")];
                args.extend(shape.map(|shape| format!("--shape={shape}")));
                args.extend(to.as_ref().map(|to| format!("--to={to}")));
                args.extend(limit_kb.map(|kb| format!("--limit={kb}")));
                args
            }
            Self::FitSize { kb } => vec!["fit-size".into(), format!("--kb={kb}")],
            Self::FitVideo { kb } => vec!["fit-video".into(), format!("--kb={kb}")],
            Self::CompressPdf => vec!["compress-pdf".into()],
            Self::ExtractPages { pages } => {
                vec!["extract-pages".into(), format!("--pages={pages}")]
            }
            Self::LockPdf { password } => {
                vec![
                    "lock-pdf".into(),
                    format!("--password={}", password.reveal()),
                ]
            }
            Self::UnlockPdf { password } => vec![
                "unlock-pdf".into(),
                format!("--password={}", password.reveal()),
            ],
            Self::ExtractText => vec!["extract-text".into()],
            Self::CombinePdf => vec!["combine-pdf".into(), "--keep-order".into()],
            Self::MergePdf => vec!["merge-pdf".into(), "--keep-order".into()],
        }
    }
}

/// What the files have in common, in the order of the window.
pub fn sections(files: &[PathBuf]) -> Vec<&'static str> {
    use crate::formats::Format;
    let one = |path: &PathBuf| -> &'static [&'static str] {
        let format = path
            .extension()
            .and_then(|ext| ext.to_str())
            .and_then(Format::from_extension_str);
        match format {
            Some(f) if crate::shell::resizable(f) => {
                &["aspect", "resize", "fit-size", "text", "combine"]
            }
            Some(f) if f.is_video() => &["aspect", "fit-video"],
            Some(Format::Pdf) => &["pages", "shrink", "lock", "unlock", "text", "merge"],
            Some(Format::Bmp | Format::Tiff) => &["text", "combine"],
            Some(f) if f.is_picture() => &["combine"],
            _ => &[],
        }
    };
    let mut others = files.iter();
    let mut common = others.next().map(|f| one(f).to_vec()).unwrap_or_default();
    if files.len() < 2 {
        common.retain(|name| !matches!(*name, "combine" | "merge"));
    }
    for file in others {
        let other = one(file);
        common.retain(|name| other.contains(name));
    }
    common
}

/// A file in the list that shows the order of a PDF.
#[derive(Debug, PartialEq, Serialize)]
pub struct Listed {
    /// The place in the selection, which stays the same while it grows.
    pub index: usize,
    pub name: String,
    pub path: PathBuf,
    /// Only when the files come from several folders.
    pub folder: Option<String>,
    /// `None` when the file has to be read for it.
    pub pages: Option<usize>,
}

/// The files sorted by name, the order that the menu uses.
pub fn listed(files: &[PathBuf]) -> Vec<Listed> {
    use crate::formats::Format;
    let text = |name: Option<&std::ffi::OsStr>| name.unwrap_or_default().to_string_lossy().into();
    let folders = files.iter().any(|f| f.parent() != files[0].parent());
    let mut list: Vec<_> = files.iter().enumerate().collect();
    list.sort_by_cached_key(|(_, path)| crate::documents::name_key(path));
    list.into_iter()
        .map(|(index, path)| Listed {
            index,
            name: text(path.file_name()),
            path: path.clone(),
            folder: folders
                .then(|| path.parent().and_then(Path::file_name))
                .flatten()
                .map(|name| text(Some(name))),
            pages: path
                .extension()
                .and_then(|ext| ext.to_str())
                .and_then(Format::from_extension_str)
                .filter(|f| f.is_picture() && *f != Format::Tiff)
                .map(|_| 1),
        })
        .collect()
}

/// How many pages the file adds to the PDF.
pub fn pages(path: &Path) -> Result<usize> {
    crate::documents::page_count(path)
}

/// A small picture of the file as PNG. Without a program that gives Explorer
/// one, a PDF shows its first page if the PDF engine is installed.
pub fn thumb(path: &Path) -> Result<Vec<u8>> {
    const SIDE: u16 = 96;
    preview_at(path, SIDE).or_else(|error| {
        if crate::formats::detect(path)? != crate::formats::Format::Pdf {
            return Err(error);
        }
        png(&crate::documents::first_page(path, SIDE)?)
    })
}

fn png(image: &image::RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

/// The files in the chosen order, or `None` unless it names each file once.
pub fn arranged(files: &[PathBuf], order: &[usize]) -> Option<Vec<PathBuf>> {
    let mut seen = vec![false; files.len()];
    let result: Option<Vec<_>> = order
        .iter()
        .map(|&index| {
            let first = !std::mem::replace(seen.get_mut(index)?, true);
            first.then(|| files[index].clone())
        })
        .collect();
    result.filter(|list| list.len() == files.len())
}

/// What the window tells about a picture.
#[derive(Debug, PartialEq, Serialize)]
pub struct Details {
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    /// The extension it is saved with when no other format is chosen.
    pub format: &'static str,
}

/// The size of a picture as it is shown, with its file.
pub fn details(path: &Path) -> Result<Details> {
    use crate::convert::size;
    let (width, height) = size::dimensions(path).ok_or(FliqError::InvalidDimensions)?;
    Ok(Details {
        width,
        height,
        bytes: path.metadata()?.len(),
        format: size::written_as(crate::formats::detect(path)?).extension(),
    })
}

/// The general color of a picture as `#rrggbb`, the same that a resized copy gets.
pub fn color(path: &Path) -> Result<String> {
    use crate::convert::exact;
    exact::picture_color(path).map(|color| exact::Shape::Color(color).to_string())
}

/// Working out a larger picture would keep the computer busy for a preview.
const MAX_TRIAL: u64 = 60_000_000;

/// The file that a choice would make, worked out in memory. `None` when the
/// picture is too large to try, or the choice does not resize.
pub fn trial(path: &Path, choice: &Choice) -> Result<Option<Details>> {
    use crate::convert::{exact, Action, Operation};
    let Choice::Resize {
        exact,
        shape,
        to,
        limit_kb,
    } = choice
    else {
        return Ok(None);
    };
    let now = details(path)?;
    if u64::from(now.width) * u64::from(now.height) > MAX_TRIAL {
        return Ok(None);
    }
    let sizing = exact::Sizing {
        exact: *exact,
        shape: shape.unwrap_or_default(),
        to: to.as_deref().map(exact::writable).transpose()?,
    };
    let (width, height) = sizing.frame((now.width, now.height), crate::formats::Format::Png)?;
    if u64::from(width) * u64::from(height) > MAX_TRIAL {
        return Ok(None);
    }
    let mut opts = Operation::Action(Action::Resize).options(&config::Config::load());
    opts.limit_kb = *limit_kb;
    Ok(Some(match exact::render(path, &sizing, &opts)? {
        Some(made) => Details {
            width: made.size.0,
            height: made.size.1,
            bytes: made.bytes.len() as u64,
            format: made.format.extension(),
        },
        None => now,
    }))
}

/// The picture that Explorer shows for a file, as PNG.
pub fn preview(path: &Path) -> Result<Vec<u8>> {
    preview_at(path, 480)
}

fn preview_at(path: &Path, side: u16) -> Result<Vec<u8>> {
    use windows::{
        core::HSTRING,
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{
                CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP,
                BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
            },
            System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY,
            },
        },
    };
    let failure = |e: windows::core::Error| FliqError::document(Code::Internal, e.to_string());
    let size = SIZE {
        cx: side.into(),
        cy: side.into(),
    };
    // SAFETY: every handle is released on this thread before it returns, and
    // the buffer has the size that the header describes.
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let bitmap =
            SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&HSTRING::from(path), None)
                .and_then(|item| item.GetImage(size, SIIGBF_THUMBNAILONLY));
        if started {
            CoUninitialize();
        }
        let bitmap = bitmap.map_err(failure)?;
        let mut info = BITMAP::default();
        GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        );
        let (width, height) = (info.bmWidth.max(0) as u32, info.bmHeight.unsigned_abs());
        let mut pixels = Vec::new();
        let mut rows = 0;
        if (1..=2048).contains(&width) && (1..=2048).contains(&height) {
            pixels = vec![0u8; width as usize * height as usize * 4];
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    // Negative means that the first row is on top.
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(None);
            rows = GetDIBits(
                dc,
                bitmap,
                0,
                height,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(dc);
        }
        let _ = DeleteObject(bitmap.into());
        if rows as u32 != height || rows == 0 {
            return Err(FliqError::InvalidDimensions);
        }
        // Colors are stored as BGR, multiplied by an alpha that may be unused.
        let opaque = pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            let alpha = u32::from(pixel[3]);
            if opaque {
                pixel[3] = 255;
            } else if alpha != 0 && alpha != 255 {
                for channel in &mut pixel[..3] {
                    *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
                }
            }
        }
        let image = image::RgbaImage::from_raw(width, height, pixels)
            .ok_or(FliqError::InvalidDimensions)?;
        png(&image)
    }
}

/// Start the job. The arguments travel through a pipe, because every program
/// of the user can read the command line of another one, password included.
pub fn run(files: &[PathBuf], choice: &Choice) -> Result<()> {
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(FliqError::InvalidAction);
    }
    let mut args = choice.args();
    args.push("--".into());
    for file in files {
        let text = file.to_str().ok_or(FliqError::InvalidExecutablePath)?;
        args.push(text.to_owned());
    }
    let json = serde_json::to_vec(&args)?;
    crate::read_shell_batch(json.as_slice())?;
    let program = std::env::current_exe()?.with_file_name("fliqw.exe");
    let mut worker = Command::new(program)
        .arg("shell-batch")
        .env(crate::queue::COMPLETE, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| FliqError::Start("fliQ", e))?;
    let mut input = worker
        .stdin
        .take()
        .ok_or_else(|| FliqError::document(Code::Internal, "worker input unavailable"))?;
    input.write_all(&json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_many_processes_meet_in_one_window() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| vec![PathBuf::from(name)];
        // Only the first process starts a window.
        assert!(add(dir.path(), file("a"), Some("resize"), 100_000, false).unwrap());
        assert!(!add(dir.path(), file("b"), None, 100_050, false).unwrap());
        assert!(!add(dir.path(), file("c"), None, 100_100, true).unwrap());
        let taken = take_from(dir.path()).unwrap();
        assert_eq!(taken[0].section.as_deref(), Some("resize"));
        let names: Vec<_> = taken.into_iter().flat_map(|added| added.files).collect();
        assert_eq!(names, ["a", "b", "c"].map(PathBuf::from));
        assert!(take_from(dir.path()).unwrap().is_empty());
        // A window that never came up does not block the next click, and its
        // files do not join a later selection.
        assert!(!add(dir.path(), file("d"), None, 105_000, false).unwrap());
        assert!(add(dir.path(), file("e"), None, 126_000, false).unwrap());
        assert_eq!(take_from(dir.path()).unwrap().len(), 1);
        fs::write(dir.path().join(LIST), b"damaged").unwrap();
        assert!(add(dir.path(), file("f"), None, 200_000, false).unwrap());
    }

    #[test]
    fn concurrent_processes_lose_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let started: usize = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..16)
                .map(|i| {
                    let dir = dir.path();
                    scope.spawn(move || {
                        let files = vec![PathBuf::from(i.to_string())];
                        add(dir, files, None, 100_000, false).unwrap()
                    })
                })
                .collect();
            threads
                .into_iter()
                .map(|t| usize::from(t.join().unwrap()))
                .sum()
        });
        assert_eq!(started, 1);
        assert_eq!(take_from(dir.path()).unwrap().len(), 16);
    }

    #[test]
    fn sections_are_what_all_files_have_in_common() {
        let of = |names: &[&str]| {
            sections(&names.iter().map(PathBuf::from).collect::<Vec<_>>()).join(" ")
        };
        assert_eq!(
            of(&["a.JPG", "b.avif"]),
            "aspect resize fit-size text combine"
        );
        assert_eq!(of(&["a.jpg"]), "aspect resize fit-size text");
        assert_eq!(of(&["a.tif", "b.png"]), "text combine");
        assert_eq!(of(&["a.gif", "b.svg"]), "combine");
        assert_eq!(
            of(&["a.pdf", "b.PDF"]),
            "pages shrink lock unlock text merge"
        );
        assert_eq!(of(&["a.jpg", "b.mp4"]), "aspect");
        assert_eq!(of(&["a.mov"]), "aspect fit-video");
        assert_eq!(of(&["a.pdf"]), "pages shrink lock unlock text");
        assert_eq!(of(&["a.pdf", "b.png"]), "text");
        assert_eq!(of(&["a.pdf", "b.mp4"]), "");
        assert_eq!(of(&[]), "");
    }

    #[test]
    fn the_order_starts_by_name_and_has_to_name_every_file_once() {
        let files = ["x/10.tif", "x/2.pdf", "y/1.png"].map(PathBuf::from);
        let list = listed(&files);
        let found = |f: &dyn Fn(&Listed) -> String| list.iter().map(f).collect::<Vec<_>>();
        assert_eq!(found(&|f| f.index.to_string()), ["2", "1", "0"]);
        assert_eq!(found(&|f| f.name.clone()), ["1.png", "2.pdf", "10.tif"]);
        assert_eq!(found(&|f| f.folder.clone().unwrap()), ["y", "x", "x"]);
        assert_eq!(
            list.iter().map(|f| f.pages).collect::<Vec<_>>(),
            [Some(1), None, None]
        );
        assert_eq!(listed(&files[..2])[0].folder, None);
        assert!(listed(&[]).is_empty());

        let names = ["x/2.pdf", "y/1.png", "x/10.tif"].map(PathBuf::from);
        assert_eq!(arranged(&files, &[1, 2, 0]).unwrap(), names);
        for bad in [&[0, 1][..], &[0, 1, 1], &[0, 1, 3], &[0, 1, 2, 2], &[]] {
            assert_eq!(arranged(&files, bad), None);
        }
    }

    #[test]
    fn pages_are_counted_without_the_pdf_engine() {
        let dir = tempfile::tempdir().unwrap();
        let picture = dir.path().join("a.png");
        image::RgbImage::new(4, 4).save(&picture).unwrap();
        let second = dir.path().join("b.png");
        fs::copy(&picture, &second).unwrap();
        assert_eq!(pages(&picture).unwrap(), 1);
        let pdf = crate::documents::combine(vec![picture, second]).unwrap();
        assert_eq!(pages(&pdf).unwrap(), 2);
        assert!(pages(&dir.path().join("missing.pdf")).is_err());
    }

    #[test]
    fn values_are_checked_before_the_window_closes() {
        let valid = |json: &str| serde_json::from_str::<Choice>(json).unwrap().valid();
        assert!(valid(r#"{"action":"resize","exact":"50%"}"#));
        assert!(!valid(r#"{"action":"resize","exact":"50%","to":"gif"}"#));
        assert!(!valid(r#"{"action":"resize","exact":"50%","limit_kb":0}"#));
        for json in [
            r#"{"action":"resize","exact":"0x5"}"#,
            r#"{"action":"resize","exact":"5x5","shape":"red"}"#,
        ] {
            assert!(serde_json::from_str::<Choice>(json).is_err());
        }
        assert!(!valid(r#"{"action":"fit-size","kb":0}"#));
        assert!(valid(r#"{"action":"extract-pages","pages":"2-4"}"#));
        assert!(!valid(r#"{"action":"extract-pages","pages":"4-2"}"#));
    }

    #[test]
    fn a_trial_tells_what_the_job_will_make() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.png");
        image::RgbImage::from_pixel(900, 300, image::Rgb([200, 30, 40]))
            .save(&path)
            .unwrap();
        let before = details(&path).unwrap();
        assert_eq!((before.width, before.height), (900, 300));
        assert_eq!(before.format, "png");
        let of = |json: &str| trial(&path, &serde_json::from_str(json).unwrap());
        let after = of(r#"{"action":"resize","exact":"300x","to":"webp"}"#);
        let after = after.unwrap().unwrap();
        assert_eq!((after.width, after.height), (300, 100));
        assert_eq!(after.format, "webp");
        assert!(after.bytes > 0);
        // Nothing to do, too large to try, and impossible.
        assert_eq!(
            of(r#"{"action":"resize","exact":"100%"}"#).unwrap(),
            Some(before)
        );
        assert_eq!(
            of(r#"{"action":"resize","exact":"9000x9000"}"#).unwrap(),
            None
        );
        assert!(of(r#"{"action":"resize","exact":"60000x60000"}"#).is_err());
        assert_eq!(of(r#"{"action":"extract-text"}"#).unwrap(), None);
        // A trial leaves no file behind.
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn explorer_has_a_preview_of_a_photo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.png");
        image::RgbImage::from_pixel(900, 300, image::Rgb([200, 30, 40]))
            .save(&path)
            .unwrap();
        // Windows Server and other systems without thumbnails have none.
        if let Ok(png) = preview(&path) {
            let image = image::load_from_memory(&png).unwrap().into_rgb8();
            assert_eq!(image.width() / image.height(), 3);
            assert_eq!(image.get_pixel(image.width() / 2, 5).0, [200, 30, 40]);
        }
        assert!(preview(&dir.path().join("missing.png")).is_err());
    }

    #[test]
    fn every_choice_is_a_valid_command() {
        for json in [
            r#"{"action":"aspect","ratio":"9:16","fill":"blur","full":true,"limit_kb":15000}"#,
            r#"{"action":"aspect","ratio":"16:9","fill":"crop","limit_kb":null}"#,
            r##"{"action":"resize","exact":"800x600","shape":"#ff8800","to":"webp","limit_kb":500}"##,
            r#"{"action":"resize","exact":"x600","shape":null,"to":null,"limit_kb":null}"#,
            r#"{"action":"resize","exact":"150%"}"#,
            r#"{"action":"fit-size","kb":500}"#,
            r#"{"action":"fit-video","kb":15000}"#,
            r#"{"action":"compress-pdf"}"#,
            r#"{"action":"extract-pages","pages":"1,3-5"}"#,
            r#"{"action":"lock-pdf","password":"--files -x \" ğüş"}"#,
            r#"{"action":"unlock-pdf","password":""}"#,
            r#"{"action":"extract-text"}"#,
            r#"{"action":"combine-pdf"}"#,
            r#"{"action":"merge-pdf"}"#,
        ] {
            let choice: Choice = serde_json::from_str(json).unwrap();
            let mut args = choice.args();
            args.extend(["--".into(), r"C:\a folder\-file.pdf".into()]);
            let bytes = serde_json::to_vec(&args).unwrap();
            let cli = crate::read_shell_batch(bytes.as_slice()).unwrap_or_else(|e| {
                panic!("{json}: {e}");
            });
            if let crate::cli::Command::LockPdf { password, .. } = cli.command {
                assert_eq!(password.unwrap().reveal(), "--files -x \" ğüş");
            }
        }
        for json in [
            r#"{"action":"register"}"#,
            r#"{"action":"aspect","ratio":"5:1","fill":"crop"}"#,
        ] {
            assert!(serde_json::from_str::<Choice>(json).is_err());
        }
    }
}
