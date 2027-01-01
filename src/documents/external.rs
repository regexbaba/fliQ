use super::staged_pages;
use crate::{
    error::{Code, FliqError, Result},
    formats::Format,
    output::write_atomic,
};
use std::{
    env,
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};
#[cfg(windows)]
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::{JobObjects::*, Threading::*},
    },
};
#[cfg(windows)]
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    RegKey,
};

const TIMEOUT_MS: u32 = 120_000;

/// Unix tools are found on PATH under their bare names, plus the LibreOffice
/// application bundle on macOS, which never adds itself to PATH.
#[cfg(not(windows))]
fn installed(name: &str, _subdir: &str) -> Option<PathBuf> {
    let name = name.strip_suffix(".exe").unwrap_or(name);
    let mut paths: Vec<PathBuf> = env::var_os("PATH")
        .map(|path| env::split_paths(&path).map(|dir| dir.join(name)).collect())
        .unwrap_or_default();
    if cfg!(target_os = "macos") && name == "soffice" {
        paths.push(PathBuf::from(
            "/Applications/LibreOffice.app/Contents/MacOS/soffice",
        ));
    }
    paths.into_iter().find(|p| p.is_absolute() && p.is_file())
}

#[cfg(windows)]
fn installed(name: &str, subdir: &str) -> Option<PathBuf> {
    places(name, subdir).next()
}

/// Every copy of a program or library in the usual places and on PATH.
#[cfg(windows)]
pub(crate) fn places(name: &str, subdir: &str) -> impl Iterator<Item = PathBuf> {
    let mut paths = Vec::new();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}");
        if let Ok(value) = RegKey::predef(hive)
            .open_subkey(key)
            .and_then(|k| k.get_value::<String, _>(""))
        {
            paths.push(PathBuf::from(value.trim_matches('"')));
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(root) = env::var_os(var) {
            let root = PathBuf::from(root);
            paths.push(root.join(subdir).join(name));
            paths.push(root.join("Programs").join(subdir).join(name));
        }
    }
    if let Some(path) = env::var_os("PATH") {
        paths.extend(env::split_paths(&path).map(|dir| dir.join(name)));
    }
    paths.into_iter().filter(|p| p.is_absolute() && p.is_file())
}

const PANDOC: (&str, &str) = ("Pandoc", "https://pandoc.org/installing.html");
const PDF_ENGINE: (&str, &str) = (
    "Typst (PDF engine for Pandoc)",
    "https://github.com/typst/typst/releases",
);
const LIBREOFFICE: (&str, &str) = (
    "LibreOffice",
    "https://www.libreoffice.org/download/download-libreoffice/",
);
// Pandoc's PDF engines in order of preference. Typst is the lightest install.
const PDF_ENGINES: [(&str, &str); 5] = [
    ("typst.exe", "Typst"),
    ("xelatex.exe", ""),
    ("pdflatex.exe", ""),
    ("lualatex.exe", ""),
    ("tectonic.exe", ""),
];

/// Find the first installed candidate, or explain where to download the tool.
fn locate(
    candidates: &[(&str, &str)],
    (tool, url): (&'static str, &'static str),
) -> Result<PathBuf> {
    candidates
        .iter()
        .find_map(|&(name, subdir)| installed(name, subdir))
        .ok_or(FliqError::MissingTool(tool, url))
}

fn profile_url(path: &Path) -> Result<String> {
    use std::fmt::Write;
    let path = path.to_str().ok_or(FliqError::InvalidExecutablePath)?;
    // LibreOffice cannot parse file:////?/C:/..., so drop verbatim prefixes.
    let path = if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        format!("//{}", share.replace('\\', "/"))
    } else {
        path.strip_prefix(r"\\?\")
            .unwrap_or(path)
            .replace('\\', "/")
    };
    let mut url = if path.starts_with("//") {
        "file:".to_string()
    } else if cfg!(not(windows)) && path.starts_with('/') {
        // Unix absolute paths already carry their leading slash.
        "file://".to_string()
    } else {
        "file:///".to_string()
    };
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/:-._~".contains(&b) {
            url.push(char::from(b));
        } else {
            write!(url, "%{b:02X}").map_err(|_| FliqError::InvalidExecutablePath)?;
        }
    }
    Ok(url)
}

/// Run a helper without a shell, killing it after `timeout` milliseconds.
#[cfg(not(windows))]
fn run(name: &'static str, exe: &Path, args: &[String], dir: &Path, timeout: u32) -> Result<()> {
    use std::{
        process::{Command, Stdio},
        thread::sleep,
        time::{Duration, Instant},
    };
    let mut child = Command::new(exe)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| FliqError::Start(name, e))?;
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout));
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(FliqError::document(
                    Code::HelperFailed,
                    format!("{name} exited with {status}"),
                ))
            };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(FliqError::Timeout(name));
        }
        sleep(Duration::from_millis(50));
    }
}

#[cfg(windows)]
struct Handle(HANDLE);
#[cfg(windows)]
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the creating API transferred ownership to this guard.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn win(e: windows::core::Error) -> FliqError {
    FliqError::document(Code::ToolStart, e.to_string())
}

#[cfg(windows)]
fn run(name: &'static str, exe: &Path, args: &[String], dir: &Path, timeout: u32) -> Result<()> {
    let program = exe.to_str().ok_or(FliqError::InvalidExecutablePath)?;
    let mut command = String::new();
    for value in std::iter::once(program).chain(args.iter().map(String::as_str)) {
        // Only internal flags and Windows file names are passed, never shell text.
        if value.contains(['"', '\0']) || value.ends_with('\\') {
            return Err(FliqError::InvalidExecutablePath);
        }
        command.push('"');
        command.push_str(value);
        command.push_str("\" ");
    }
    let mut command: Vec<u16> = command.encode_utf16().chain([0]).collect();
    // SAFETY: all pointers and null-terminated strings outlive their calls.
    // Suspend before assignment so descendants also belong to the job, even
    // when soffice or a PDF engine starts a helper immediately.
    unsafe {
        let job = Handle(CreateJobObjectW(None, None).map_err(win)?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            size_of_val(&limits) as u32,
        )
        .map_err(win)?;
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        CreateProcessW(
            &HSTRING::from(program),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW | CREATE_SUSPENDED | BELOW_NORMAL_PRIORITY_CLASS,
            None,
            &HSTRING::from(dir.as_os_str()),
            &startup,
            &mut info,
        )
        .map_err(win)?;
        let process = Handle(info.hProcess);
        let thread = Handle(info.hThread);
        if let Err(e) = AssignProcessToJobObject(job.0, process.0) {
            let _ = TerminateProcess(process.0, 1);
            return Err(win(e));
        }
        if ResumeThread(thread.0) == u32::MAX {
            return Err(win(windows::core::Error::from_thread()));
        }
        match WaitForSingleObject(process.0, timeout) {
            WAIT_TIMEOUT => {
                TerminateJobObject(job.0, 1).map_err(win)?;
                WaitForSingleObject(process.0, 5000);
                Err(FliqError::Timeout(name))
            }
            WAIT_OBJECT_0 => {
                let mut code = 0;
                GetExitCodeProcess(process.0, &mut code).map_err(win)?;
                if code == 0 {
                    Ok(())
                } else {
                    Err(FliqError::document(
                        Code::HelperFailed,
                        format!("{name} exited with code {code}"),
                    ))
                }
            }
            _ => Err(win(windows::core::Error::from_thread())),
        }
    }
}

// The sandbox covers Pandoc readers and writers, but a PDF engine can still
// fetch resources. Remove those references before invoking any writer.
const FILTER: &str = r#"
function Image(image) return image.caption end
function RawInline() return {} end
function RawBlock() return {} end
function Link(link)
    local target = link.target:lower()
    if not (target:match("^https?://") or target:match("^mailto:") or target:match("^#")) then
        return link.content
    end
end
"#;

// Pictures stored in a Word document go to the MEDIA folder. Only those: a
// linked picture stays a link, so neither Pandoc nor a later reader of the
// Markdown loads it unasked. The wrappers Word adds would become HTML. Pandoc
// takes the title lines for metadata, which the Markdown would leave out.
const WORD_FILTER: &str = r#"
local saved, count = {}, 0
function Image(image)
    local _, bytes = pandoc.mediabag.lookup(image.src)
    if not bytes then
        if image.src:lower():match("^https?://") then
            return pandoc.Link(#image.caption > 0 and image.caption or image.src, image.src)
        end
        return image.caption
    end
    if not saved[image.src] then
        count = count + 1
        local ext = (image.src:match("%.(%w+)$") or "png"):lower()
        local name = ("image%d.%s"):format(count, ext)
        local file = assert(io.open("MEDIA/" .. name, "wb"))
        assert(file:write(bytes))
        assert(file:close())
        saved[image.src] = name
    end
    return pandoc.Image(image.caption, "MEDIA/" .. saved[image.src])
end
function Link(link)
    local target = link.target:lower()
    if not (target:match("^https?://") or target:match("^mailto:") or target:match("^#")) then
        return link.content
    end
end
function Figure(figure) return figure.content .. figure.caption.long end
function Span(span) return span.content end
function Div(div) return div.content end
function Pandoc(doc)
    local top = pandoc.Blocks({})
    for _, key in ipairs({"title", "subtitle", "author", "date", "abstract"}) do
        local value = doc.meta[key] or {}
        for _, item in ipairs(pandoc.utils.type(value) == "List" and value or {value}) do
            if pandoc.utils.type(item) == "Blocks" then
                top:extend(item)
            elseif #item > 0 then
                top:insert(key == "title" and pandoc.Header(1, item) or pandoc.Para(item))
            end
        end
    end
    return pandoc.Pandoc(top .. doc.blocks)
end
"#;

fn pandoc_args(dir: &Path, filter: &str) -> Result<Vec<String>> {
    fs::create_dir(dir.join("data"))?;
    fs::write(dir.join("safe.lua"), filter)?;
    Ok(vec![
        "--sandbox".into(),
        "--data-dir=data".into(),
        "--lua-filter=safe.lua".into(),
    ])
}

/// The name as part of a link, in Markdown and in the HTML of complex tables.
fn link_name(name: &str) -> String {
    use std::fmt::Write;
    let mut link = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() || "-_.~".contains(c) {
            link.push(c);
        } else {
            for b in c.encode_utf8(&mut [0; 4]).bytes() {
                let _ = write!(link, "%{b:02X}");
            }
        }
    }
    link
}

/// Save the Markdown and, if the document has pictures, their folder beside it.
/// `media` is the folder's provisional name in the links.
fn publish_markdown(input: &Path, text: &str, dir: &Path, media: &str) -> Result<PathBuf> {
    let save = |text: &str| write_atomic(input, Format::Md, |f| Ok(f.write_all(text.as_bytes())?));
    let pictures = fs::read_dir(dir.join(media))?.collect::<io::Result<Vec<_>>>()?;
    if pictures.is_empty() {
        return save(text);
    }
    // The folder comes first, since its final name belongs in the text.
    let folder = staged_pages(input, "-media", |stage| {
        for picture in &pictures {
            fs::copy(picture.path(), stage.join(picture.file_name()))?;
        }
        Ok(())
    })?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    save(&text.replace(&format!("{media}/"), &format!("{}/", link_name(&name)))).inspect_err(|_| {
        let _ = fs::remove_dir_all(&folder);
    })
}

pub(super) fn convert(input: &Path, source: Format, to: Format) -> Result<PathBuf> {
    // CreateProcessW rejects long working directories even with verbatim paths.
    // Only the final atomic publish needs to be on the destination volume.
    let mut staging = tempfile::Builder::new();
    staging.prefix("fliq-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging.permissions(fs::Permissions::from_mode(0o700));
    }
    let temp = staging.tempdir()?;
    let dir = temp.path();
    let original = format!("input.{}", source.extension());
    let output = format!("input.{}", to.extension());
    // Random, so that it cannot also be part of the text.
    let media = dir.file_name().unwrap_or_default().to_string_lossy();
    let (name, exe, args) = if to == Format::Md {
        let exe = locate(&[("pandoc.exe", "Pandoc")], PANDOC)?;
        fs::create_dir(dir.join(&*media))?;
        let mut args = pandoc_args(dir, &WORD_FILTER.replace("MEDIA", &media))?;
        args.extend(["--from=docx", "--to=gfm", "--wrap=none"].map(String::from));
        args.extend(["--output".to_string(), output.clone(), original.clone()]);
        ("Pandoc", exe, args)
    } else if source == Format::Md {
        let exe = locate(&[("pandoc.exe", "Pandoc")], PANDOC)?;
        let mut args = pandoc_args(dir, FILTER)?;
        args.extend([
            "--from=markdown-raw_tex-raw_attribute-raw_html-yaml_metadata_block-tex_math_dollars-latex_macros".into(),
            "--standalone".into(),
        ]);
        if to == Format::Pdf {
            // A full path lets Pandoc use engines found through App Paths or
            // install folders that are not on PATH.
            let engine = locate(&PDF_ENGINES, PDF_ENGINE)?;
            if matches!(
                engine.file_stem().and_then(|name| name.to_str()),
                Some("xelatex" | "pdflatex" | "lualatex")
            ) {
                args.push("--pdf-engine-opt=-no-shell-escape".into());
            }
            let engine = engine.to_str().ok_or(FliqError::InvalidExecutablePath)?;
            args.push(format!("--pdf-engine={engine}"));
        }
        args.extend(["--output".to_string(), output.clone(), original.clone()]);
        ("Pandoc", exe, args)
    } else {
        let exe = locate(&[("soffice.exe", r"LibreOffice\program")], LIBREOFFICE)?;
        let args = vec![
            format!(
                "-env:UserInstallation={}",
                profile_url(&dir.join("profile"))?
            ),
            "--headless".into(),
            "--norestore".into(),
            "--convert-to".into(),
            "pdf".into(),
            "--outdir".into(),
            ".".into(),
            original.clone(),
        ];
        ("LibreOffice", exe, args)
    };
    // Copy bytes only. Inheriting read-only attributes can obstruct cleanup.
    io::copy(
        &mut File::open(input)?,
        &mut File::create_new(dir.join(&original))?,
    )?;
    run(name, &exe, &args, dir, TIMEOUT_MS)?;
    let mut result = File::open(dir.join(output)).map_err(|e| {
        FliqError::document(
            Code::HelperNoOutput,
            format!("{name} produced no output: {e}"),
        )
    })?;
    let empty = || {
        FliqError::document(
            Code::HelperNoOutput,
            format!("{name} produced an empty file"),
        )
    };
    if to == Format::Md {
        let text = io::read_to_string(result)?;
        if text.trim().is_empty() {
            return Err(empty());
        }
        return publish_markdown(input, &text, dir, &media);
    }
    write_atomic(input, to, |file| {
        if io::copy(&mut result, file)? == 0 {
            return Err(empty());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pandoc_uses_private_filter_and_data() {
        let tmp = tempfile::tempdir().unwrap();
        let args = pandoc_args(tmp.path(), FILTER).unwrap();
        assert!(args.iter().any(|a| a == "--sandbox"));
        assert!(args.iter().any(|a| a == "--lua-filter=safe.lua"));
        assert_eq!(
            fs::read_to_string(tmp.path().join("safe.lua")).unwrap(),
            FILTER
        );
        assert!(tmp.path().join("data").is_dir());
    }
    #[test]
    fn markdown_links_to_the_folder_that_was_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("Gezi (son) %1.docx");
        let work = tmp.path().join("work");
        fs::create_dir_all(work.join("fliq-x")).unwrap();
        let text = "![a](fliq-x/image1.png) media/image1.png\n";

        // Without pictures there is no folder.
        let plain = publish_markdown(&input, "text\n", &work, "fliq-x").unwrap();
        assert_eq!(plain, tmp.path().join("Gezi (son) %1.md"));
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);

        fs::write(work.join("fliq-x/image1.png"), b"picture").unwrap();
        let taken = tmp.path().join("Gezi (son) %1-media");
        fs::create_dir(&taken).unwrap();
        let second = publish_markdown(&input, text, &work, "fliq-x").unwrap();
        assert_eq!(second, tmp.path().join("Gezi (son) %1 (1).md"));
        assert_eq!(
            fs::read_to_string(second).unwrap(),
            "![a](Gezi%20%28son%29%20%251-media%20%281%29/image1.png) media/image1.png\n"
        );
        let folder = tmp.path().join("Gezi (son) %1-media (1)");
        assert_eq!(fs::read(folder.join("image1.png")).unwrap(), b"picture");
        assert_eq!(fs::read_dir(taken).unwrap().count(), 0);
        assert_eq!(link_name("Şehir & köy"), "Şehir%20%26%20köy");
    }
    #[test]
    fn pictures_do_not_stay_behind_without_their_markdown() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("a.docx");
        let work = tempfile::tempdir().unwrap();
        fs::create_dir(work.path().join("fliq-x")).unwrap();
        fs::write(work.path().join("fliq-x/image1.png"), b"picture").unwrap();
        File::create_new(tmp.path().join("a.md")).unwrap();
        for i in 1..=999 {
            File::create_new(tmp.path().join(format!("a ({i}).md"))).unwrap();
        }
        let result = publish_markdown(&input, "text", work.path(), "fliq-x");
        assert!(matches!(result, Err(FliqError::OutputNamesExhausted)));
        assert!(!tmp.path().join("a-media").exists());
    }
    #[test]
    fn profile_paths_are_encoded() {
        assert_eq!(
            profile_url(Path::new(r"C:\Test #1\ü")).unwrap(),
            "file:///C:/Test%20%231/%C3%BC"
        );
    }
    #[test]
    fn profile_urls_drop_verbatim_prefixes() {
        assert_eq!(
            profile_url(Path::new(r"\\?\C:\Temp dir\profile")).unwrap(),
            "file:///C:/Temp%20dir/profile"
        );
        assert_eq!(
            profile_url(Path::new(r"\\?\UNC\server\share\profile")).unwrap(),
            "file://server/share/profile"
        );
        assert_eq!(
            profile_url(Path::new(r"\\server\share\profile")).unwrap(),
            "file://server/share/profile"
        );
    }
    #[test]
    fn missing_tools_name_their_download() {
        let missing = [("fliq-test-missing-tool.exe", "fliq-test-missing")];
        for (tool, expected) in [
            (
                PANDOC,
                "Install Pandoc from https://pandoc.org/installing.html",
            ),
            (PDF_ENGINE, "https://github.com/typst/typst/releases"),
            (LIBREOFFICE, "https://www.libreoffice.org/download/"),
        ] {
            let error = locate(&missing, tool).unwrap_err();
            assert!(matches!(error, FliqError::MissingTool(..)), "{error:?}");
            assert!(error.to_string().contains(expected), "{error}");
        }
        assert_eq!(PDF_ENGINES[0], ("typst.exe", "Typst"));
    }
    #[test]
    fn slow_helper() {
        if env::current_dir().unwrap().join("timeout-marker").exists() {
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
    }
    #[test]
    fn timeout_stops_helper() {
        let dir = tempfile::tempdir().unwrap();
        File::create_new(dir.path().join("timeout-marker")).unwrap();
        let start = std::time::Instant::now();
        let result = run(
            "test",
            &env::current_exe().unwrap(),
            &[
                "--exact".into(),
                "documents::external::tests::slow_helper".into(),
            ],
            dir.path(),
            300,
        );
        assert!(
            matches!(result, Err(FliqError::Timeout("test"))),
            "{result:?}"
        );
        assert!(start.elapsed().as_secs() < 5);
        assert_eq!(TIMEOUT_MS, 120_000);
    }
}
