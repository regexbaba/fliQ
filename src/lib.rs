#[cfg(windows)]
pub mod activity;
pub mod cli;
pub mod config;
pub mod convert;
#[cfg(windows)]
pub mod custom;
mod documents;
pub mod error;
#[cfg(windows)]
mod ffmpeg;
#[cfg(windows)]
pub use ffmpeg::manager::{
    dependency_progress, dependency_status, install_dependency, DependencyProgress,
    DependencyStatus,
};
#[cfg(windows)]
pub mod feedback;
pub mod formats;
pub mod i18n;
#[cfg(windows)]
mod ipc;
mod locales;
mod log;
#[cfg(windows)]
mod notify;
pub mod output;
pub mod profiles;
#[cfg(any(windows, test))]
mod queue;
#[cfg(windows)]
mod recycle;
mod resources;
pub mod secret;
#[cfg(windows)]
pub mod settings_window;
pub mod shell;
#[cfg(windows)]
pub mod updates;
pub mod usage;
#[cfg(windows)]
pub mod waiting;

use clap::{error::ErrorKind, Parser};
use cli::{Cli, Command};
use config::Config;
use convert::{Action, Operation};
use error::{FliqError, Result};
use formats::Format;
use i18n::Translator;
use std::{ffi::OsString, io::Write, path::PathBuf, process::ExitCode};

/// Run the console front end, including the program name in args.
pub fn run(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> Result<ExitCode> {
    dispatch(args, false)
}

/// Run the console front end and print an error that stops the whole command.
pub fn run_console(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> ExitCode {
    run(args).unwrap_or_else(|error| {
        let text = Translator::current();
        let _ = writeln!(std::io::stderr(), "✗ {}", error.explain(text.locale()));
        let _ = error_help(&text);
        ExitCode::FAILURE
    })
}

/// Run Explorer commands with file-based error reporting.
pub fn run_windowed(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> ExitCode {
    dispatch(args, true).unwrap_or_else(|err| {
        log::report(&err.report());
        ExitCode::FAILURE
    })
}

fn dispatch(
    args: impl IntoIterator<Item = impl Into<OsString> + Clone>,
    windowed: bool,
) -> Result<ExitCode> {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        // Started without arguments, as WinGet does to check an installation.
        // Nothing went wrong, so show the help and succeed.
        Err(error) if error.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            if !windowed {
                write!(std::io::stdout(), "{}", error.render())?;
            }
            return Ok(ExitCode::SUCCESS);
        }
        Err(error) => {
            if windowed && error.use_stderr() {
                log::report(&error.to_string());
            } else {
                error.print()?;
            }
            return Ok(ExitCode::from(error.exit_code() as u8));
        }
    };
    #[cfg(windows)]
    let cli = if matches!(cli.command, Command::ShellBatch) {
        read_shell_batch(std::io::stdin().lock())?
    } else {
        cli
    };
    match cli.command {
        #[cfg(windows)]
        Command::ShellBatch => Err(FliqError::InvalidAction),
        Command::Convert {
            files,
            to,
            background,
        } => {
            let target = Format::from_extension_str(&to);
            process_with(
                files,
                target.map(Operation::Convert),
                windowed,
                Config::load(),
                |opts| {
                    if let (Some(Format::Jpeg), Some(color)) = (target, background) {
                        opts.jpeg_background = color;
                        opts.custom = true;
                    }
                },
            )
        }
        Command::CompressVideo { files, quality } => {
            let mut config = Config::load();
            let custom = quality.is_some();
            if let Some(q) = quality {
                config.video_quality = q;
            }
            process_with(
                files,
                Some(Operation::Action(Action::CompressVideo)),
                windowed,
                config,
                |opts| opts.custom = custom,
            )
        }
        Command::Profile { files, id } => {
            let mut config = Config::load();
            config.active_profile = Some(
                profiles::all(&config.profiles)
                    .find(|p| p.id == id)
                    .ok_or(FliqError::InvalidProfile)?,
            );
            process_config(
                files,
                Some(Operation::Action(Action::Profile)),
                windowed,
                config,
            )
        }
        Command::FitVideo { files, kb } => {
            let mut config = Config::load();
            let custom = kb.is_some();
            if let Some(kb) = kb {
                config.video_target_kb = kb;
            }
            process_with(
                files,
                Some(Operation::Action(Action::FitVideo)),
                windowed,
                config,
                |opts| opts.custom = custom,
            )
        }
        Command::ExtractPages { files, pages } => {
            let mut config = Config::load();
            let custom = pages.is_some();
            if let Some(pages) = pages {
                config.pdf_pages = pages;
            }
            process_with(
                files,
                Some(Operation::Action(Action::ExtractPages)),
                windowed,
                config,
                |opts| opts.custom = custom,
            )
        }
        Command::MergePdf { files, keep_order } => {
            join(files, Action::MergePdf, keep_order, windowed)
        }
        Command::SplitPdf { files } => {
            process(files, Some(Operation::Action(Action::SplitPdf)), windowed)
        }
        Command::CombinePdf { files, keep_order } => {
            join(files, Action::Combine, keep_order, windowed)
        }
        Command::ExtractAudio { files } => {
            process(files, Some(Operation::Action(Action::Extract)), windowed)
        }
        Command::Resize {
            files,
            size,
            exact,
            shape,
            to,
            limit,
        } => {
            let mut config = Config::load();
            let custom = size.is_some() || exact.is_some();
            let sizing = exact.map(|exact| convert::exact::Sizing {
                exact,
                shape: shape.unwrap_or_default(),
                to,
            });
            if let Some(size) = size {
                config.resize = size.to_string();
            }
            process_with(
                files,
                Some(Operation::Action(Action::Resize)),
                windowed,
                config,
                |opts| {
                    opts.sizing = sizing;
                    opts.limit_kb = limit;
                    opts.custom = custom;
                },
            )
        }
        Command::FitSize { files, kb } => {
            let mut config = Config::load();
            let custom = kb.is_some();
            if let Some(kb) = kb {
                config.target_kb = kb;
            }
            process_with(
                files,
                Some(Operation::Action(Action::FitSize)),
                windowed,
                config,
                |opts| opts.custom = custom,
            )
        }
        Command::Compress { files } => {
            process(files, Some(Operation::Action(Action::Compress)), windowed)
        }
        Command::CompressPdf { files } => process(
            files,
            Some(Operation::Action(Action::CompressPdf)),
            windowed,
        ),
        Command::ExtractText { files } => process(
            files,
            Some(Operation::Action(Action::ExtractText)),
            windowed,
        ),
        Command::LockPdf { files, password } => protect(files, Action::LockPdf, password, windowed),
        Command::UnlockPdf { files, password } => {
            protect(files, Action::UnlockPdf, password, windowed)
        }
        Command::Aspect {
            files,
            ratio,
            fill,
            full,
            limit,
        } => process_with(
            files,
            Some(Operation::Action(Action::Aspect)),
            windowed,
            Config::load(),
            |opts| {
                opts.aspect = Some(convert::aspect::Aspect { ratio, fill, full });
                opts.limit_kb = limit;
                opts.custom = true;
            },
        ),
        #[cfg(windows)]
        Command::Custom { files } => {
            custom::open(&files, None)?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(windows)]
        Command::ResizeWindow { files } => {
            custom::open(&files, Some("resize"))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Strip { files } => {
            process(files, Some(Operation::Action(Action::Strip)), windowed)
        }
        #[cfg(windows)]
        Command::Reveal { uri } => {
            notify::reveal(&uri)?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(windows)]
        Command::Retry { batch } => {
            let config = Config::load();
            let (jobs, claim) = activity::take_failed(&batch, &config)?;
            // The files must stay available when no worker accepted them.
            ipc::submit(jobs, config).inspect_err(|_| claim.restore())
        }
        command @ (Command::Register | Command::Unregister) => {
            let register = matches!(command, Command::Register);
            let count = if register {
                Config::load();
                shell::register()?
            } else {
                shell::unregister()?
            };
            let key = if register {
                "cli-registered"
            } else {
                "cli-unregistered"
            };
            let text = Translator::current().fill(key, &[("count", count.into())]);
            writeln!(std::io::stdout(), "{text}")?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

#[cfg(windows)]
fn read_shell_batch(input: impl std::io::Read) -> Result<Cli> {
    use std::io::Read;
    let mut bytes = Vec::new();
    input.take(1_048_577).read_to_end(&mut bytes)?;
    if bytes.len() > 1_048_576 {
        return Err(FliqError::Ipc("shell batch exceeds 1 MiB".into()));
    }
    let args: Vec<String> =
        serde_json::from_slice(&bytes).map_err(|e| FliqError::Ipc(e.to_string()))?;
    let cli = Cli::try_parse_from(std::iter::once(String::from("fliqw")).chain(args))
        .map_err(|e| FliqError::Ipc(e.to_string()))?;
    match &cli.command {
        Command::Convert { files, .. }
        | Command::CompressVideo { files, .. }
        | Command::Profile { files, .. }
        | Command::FitVideo { files, .. }
        | Command::MergePdf { files, .. }
        | Command::SplitPdf { files, .. }
        | Command::ExtractPages { files, .. }
        | Command::CombinePdf { files, .. }
        | Command::ExtractAudio { files }
        | Command::Resize { files, .. }
        | Command::FitSize { files, .. }
        | Command::Compress { files }
        | Command::Strip { files }
        | Command::CompressPdf { files }
        | Command::LockPdf { files, .. }
        | Command::UnlockPdf { files, .. }
        | Command::ExtractText { files }
        | Command::Aspect { files, .. }
        | Command::Custom { files }
        | Command::ResizeWindow { files }
            if files.iter().all(|f| f.is_absolute()) =>
        {
            Ok(cli)
        }
        _ => Err(FliqError::InvalidAction),
    }
}

fn process(files: Vec<PathBuf>, target: Option<Operation>, windowed: bool) -> Result<ExitCode> {
    process_config(files, target, windowed, Config::load())
}

fn process_config(
    files: Vec<PathBuf>,
    target: Option<Operation>,
    windowed: bool,
    config: Config,
) -> Result<ExitCode> {
    process_with(files, target, windowed, config, |_| {})
}

/// Make one PDF from several files, sorted by name unless the order was chosen.
fn join(files: Vec<PathBuf>, action: Action, keep_order: bool, windowed: bool) -> Result<ExitCode> {
    process_with(
        files,
        Some(Operation::Action(action)),
        windowed,
        Config::load(),
        |opts| {
            opts.keep_order = keep_order;
            opts.custom = keep_order;
        },
    )
}

/// Lock or unlock PDFs. The menu always sends the password along.
fn protect(
    files: Vec<PathBuf>,
    action: Action,
    password: Option<secret::Secret>,
    windowed: bool,
) -> Result<ExitCode> {
    let password = match password {
        None if !windowed => {
            let text = Translator::current();
            write!(std::io::stderr(), "{} ", text.text("cli-password"))?;
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)?;
            Some(secret::Secret::new(line.trim_end_matches(['\r', '\n'])))
        }
        password => password,
    };
    process_with(
        files,
        Some(Operation::Action(action)),
        windowed,
        Config::load(),
        |opts| opts.password = password,
    )
}

/// `adjust` changes the options for this job alone.
fn process_with(
    files: Vec<PathBuf>,
    target: Option<Operation>,
    windowed: bool,
    config: Config,
    adjust: impl FnOnce(&mut convert::image::ImageOptions),
) -> Result<ExitCode> {
    let request = target.map(|to| {
        let mut opts = to.options(&config);
        adjust(&mut opts);
        (to, opts)
    });
    #[cfg(windows)]
    if windowed {
        let (to, opts) = request.ok_or(FliqError::UnsupportedFormat)?;
        return ipc::submit(
            vec![queue::Job {
                files: files
                    .into_iter()
                    .map(std::path::absolute)
                    .collect::<std::io::Result<_>>()?,
                to,
                opts,
                complete: std::env::var_os(queue::COMPLETE).is_some(),
            }],
            config,
        );
    }
    #[cfg(not(windows))]
    let _ = windowed;
    let text = Translator::new(&config.language);
    if let Some(Operation::Action(action @ (Action::Combine | Action::MergePdf))) = target {
        let (mut stills, mut partial) = (0, 0);
        let result = if action == Action::MergePdf {
            documents::edit::merge(&files, false)
        } else {
            let keep_order = request.as_ref().is_some_and(|(_, opts)| opts.keep_order);
            let combine = if keep_order {
                documents::combine_in_order
            } else {
                documents::combine
            };
            combine(files.clone()).inspect(|_| {
                stills = convert::animation::count(&files);
                partial = convert::jpeg_end::count(&files);
            })
        };
        for note in [
            (stills > 0).then(|| convert::animation::note(stills, &text)),
            (partial > 0).then(|| convert::jpeg_end::note(partial, &text)),
        ]
        .into_iter()
        .flatten()
        {
            writeln!(std::io::stderr(), "{}: {note}", text.text("cli-warning"))?;
        }
        return match result {
            Ok(path) => {
                let path = path.display().to_string();
                let done = text.fill("cli-combined", &[("path", path.into())]);
                writeln!(std::io::stdout(), "✓ {done}")?;
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                writeln!(std::io::stderr(), "✗ {}", e.explain(text.locale()))?;
                error_help(&text)?;
                Ok(ExitCode::FAILURE)
            }
        };
    }
    console(files, request, &config, &text)
}

fn error_help(text: &Translator) -> Result<()> {
    let url = error::help_url(text.locale(), None);
    let help = text.fill("cli-help", &[("url", url.into())]);
    Ok(writeln!(std::io::stderr(), "{help}")?)
}

fn console(
    files: Vec<PathBuf>,
    request: Option<(Operation, convert::image::ImageOptions)>,
    config: &Config,
    text: &Translator,
) -> Result<ExitCode> {
    use std::collections::HashMap;
    // Repeated inputs still produce numbered outputs in argument order.
    let mut groups = HashMap::new();
    for (index, file) in files.iter().enumerate() {
        groups.entry(file).or_insert_with(Vec::new).push(index);
    }
    let request = request.as_ref();
    let groups: Vec<_> = groups.into_iter().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut results = Vec::new();
        while let Some((file, indices)) =
            groups.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
        {
            for &index in indices {
                let result = request
                    .ok_or_else(|| FliqError::UnsupportedFormat.for_file(file))
                    .and_then(|(to, options)| {
                        to.run(file, options, None).map(|outcome| (outcome, *to))
                    });
                results.push((index, result));
            }
        }
        results
    };
    let threads = resources::task_threads(config)?.min(groups.len());
    let mut results: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads
            .into_iter()
            .flat_map(|thread| match thread.join() {
                Ok(results) => results,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    results.sort_unstable_by_key(|entry| entry.0);
    let mut status = ExitCode::SUCCESS;
    let mut used = Vec::new();
    for (index, result) in results {
        let input = &files[index];
        if let Ok((outcome, _)) = &result {
            for (count, key) in [
                (outcome.stills, "cli-still"),
                (outcome.partial, "cli-partial"),
            ] {
                if count > 0 {
                    writeln!(
                        std::io::stderr(),
                        "{}: {}: {}",
                        text.text("cli-warning"),
                        input.display(),
                        text.text(key)
                    )?;
                }
            }
        }
        match result {
            Ok((outcome, to)) if &outcome.output == input => writeln!(
                std::io::stdout(),
                "✓ {}: {}",
                input.display(),
                to.skip_reason(text)
            )?,
            Ok((outcome, to)) => {
                used.extend(to.usage_pair(input, &outcome, config));
                writeln!(
                    std::io::stdout(),
                    "✓ {} → {}{}",
                    input.display(),
                    outcome.output.display(),
                    if outcome.remux {
                        format!(" — {}", text.text("cli-remuxed"))
                    } else {
                        String::new()
                    }
                )?
            }
            Err(error) => {
                status = ExitCode::FAILURE;
                writeln!(
                    std::io::stderr(),
                    "✗ {}: {}",
                    input.display(),
                    error.explain(text.locale())
                )?;
                if error.code() == error::Code::SizeLimit {
                    writeln!(std::io::stderr(), "{}", text.text("cli-raise-limit"))?;
                }
            }
        }
    }
    if status != ExitCode::SUCCESS {
        error_help(text)?;
    }
    // Counted after the parallel work so one process writes usage.json once.
    usage::record_all(&used);
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windowed_help_does_not_start_the_queue() {
        assert_eq!(run_windowed(["fliqw", "--help"]), ExitCode::SUCCESS);
    }

    #[test]
    #[cfg(windows)]
    fn shell_batch_only_accepts_absolute_file_operations() {
        assert!(read_shell_batch(&br#"["register"]"#[..]).is_err());
        assert!(read_shell_batch(&br#"["strip","relative.png"]"#[..]).is_err());
        for command in [
            "resize",
            "fit-size",
            "merge-pdf",
            "split-pdf",
            "extract-pages",
            "compress-video",
            "fit-video",
            "compress-pdf",
            "lock-pdf",
            "unlock-pdf",
            "extract-text",
            "custom",
            "resize-window",
        ] {
            let batch = serde_json::to_vec(&[command, r"C:\test folder\photo.png"]).unwrap();
            assert!(read_shell_batch(batch.as_slice()).is_ok());
        }
        let aspect = br#"["aspect","--ratio","9:16","--fill","blur","C:\\a.png"]"#;
        assert!(read_shell_batch(&aspect[..]).is_ok());
        assert!(read_shell_batch(&br#"["aspect","--ratio","9:16","a.png"]"#[..]).is_err());
        let mut args = vec!["convert".to_owned()];
        args.extend((0..2000).map(|i| format!(r"C:\test folder\photo {i}.webp")));
        args.extend(["--to".into(), "png".into()]);
        let json = serde_json::to_vec(&args).unwrap();
        assert!(json.len() > 32767);
        assert!(
            matches!(read_shell_batch(json.as_slice()).unwrap().command,Command::Convert{files,..} if files.len()==2000)
        );
    }
    #[test]
    fn conversion_exit_codes() {
        assert_eq!(
            run([
                "fliq",
                "convert",
                "tests/fixtures/sample.png",
                "--to",
                "png"
            ])
            .unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            run(["fliq", "convert", "missing.png", "--to", "png"]).unwrap(),
            ExitCode::FAILURE
        );
    }
}
