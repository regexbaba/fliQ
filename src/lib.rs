pub mod cli;
mod config;
pub mod convert;
pub mod error;
pub mod formats;
#[cfg(windows)]
mod ipc;
mod log;
#[cfg(windows)]
mod notify;
pub mod output;
#[cfg(any(windows, test))]
mod queue;
#[cfg(any(windows, test))]
mod shell;

use clap::Parser;
use cli::{Cli, Command};
use config::Config;
use convert::{Action, Operation};
use error::{FliqError, Result};
use formats::Format;
use rayon::prelude::*;
use std::{ffi::OsString, io::Write, path::PathBuf, process::ExitCode};

/// Run the console front end, including the program name in args.
pub fn run(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> Result<ExitCode> {
    dispatch(args, false)
}

/// Run Explorer commands with file-based error reporting.
pub fn run_windowed(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> ExitCode {
    dispatch(args, true).unwrap_or_else(|err| {
        log::report(&err.to_string());
        ExitCode::FAILURE
    })
}

fn dispatch(
    args: impl IntoIterator<Item = impl Into<OsString> + Clone>,
    windowed: bool,
) -> Result<ExitCode> {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => {
            if windowed && error.use_stderr() {
                log::report(&error.to_string());
            } else {
                error.print()?;
            }
            return Ok(ExitCode::from(error.exit_code() as u8));
        }
    };
    match cli.command {
        Command::Convert { files, to } => process(
            files,
            Format::from_extension_str(&to).map(Operation::Convert),
            windowed,
        ),
        Command::Compress { files } => {
            process(files, Some(Operation::Action(Action::Compress)), windowed)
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
        command @ (Command::Register | Command::Unregister) => {
            let register = matches!(command, Command::Register);
            let count = shell::registry::update(register)?;
            let action = if register {
                "Registered"
            } else {
                "Unregistered"
            };
            writeln!(std::io::stdout(), "{action} {count} extensions.")?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(not(windows))]
        Command::Register | Command::Unregister => Err(FliqError::WindowsOnly),
    }
}

fn process(files: Vec<PathBuf>, target: Option<Operation>, windowed: bool) -> Result<ExitCode> {
    let config = Config::load();
    #[cfg(windows)]
    if windowed {
        let to = target.ok_or(FliqError::UnsupportedFormat)?;
        return ipc::submit(
            queue::Job {
                files: files
                    .into_iter()
                    .map(std::path::absolute)
                    .collect::<std::io::Result<_>>()?,
                to,
                opts: to.options(config),
            },
            config,
        );
    }
    console(files, target, config)
}

fn pool(config: Config) -> Result<rayon::ThreadPool> {
    Ok(rayon::ThreadPoolBuilder::new()
        .num_threads(config.threads(std::thread::available_parallelism()?.get()))
        .build()?)
}

fn console(files: Vec<PathBuf>, target: Option<Operation>, config: Config) -> Result<ExitCode> {
    use std::collections::HashMap;
    // Repeated inputs still produce numbered outputs in argument order.
    let mut groups = HashMap::new();
    for (index, file) in files.iter().enumerate() {
        groups.entry(file).or_insert_with(Vec::new).push(index);
    }
    let mut results: Vec<_> = pool(config)?.install(|| {
        groups
            .into_par_iter()
            .flat_map_iter(|(file, indices)| {
                indices.into_iter().map(move |index| {
                    let result = target
                        .ok_or(FliqError::UnsupportedFormat)
                        .and_then(|to| to.run(file, &to.options(config)).map(|out| (out, to)));
                    (index, result)
                })
            })
            .collect()
    });
    results.sort_unstable_by_key(|entry| entry.0);
    let mut status = ExitCode::SUCCESS;
    for (index, result) in results {
        let input = &files[index];
        match result {
            Ok((out, to)) if &out == input => writeln!(
                std::io::stdout(),
                "✓ {}: {}",
                input.display(),
                to.skip_reason()
            )?,
            Ok((out, _)) => writeln!(
                std::io::stdout(),
                "✓ {} → {}",
                input.display(),
                out.display()
            )?,
            Err(error) => {
                status = ExitCode::FAILURE;
                writeln!(std::io::stderr(), "✗ {}: {}", input.display(), error)?;
            }
        }
    }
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
