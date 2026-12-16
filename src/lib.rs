pub mod cli;
pub mod convert;
pub mod error;
pub mod formats;
mod log;
pub mod output;
#[cfg(any(windows, test))]
mod shell;

use clap::Parser;
use cli::{Cli, Command};
use convert::image::{convert, ImageOptions};
use error::{FliqError, Result};
use formats::Format;
use std::{ffi::OsString, io::Write, process::ExitCode};

/// Run the console front end. The first argument is the program name.
pub fn run(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> Result<ExitCode> {
    dispatch(args, false)
}

/// Run the Explorer front end with file-based error reporting.
pub fn run_windowed(args: impl IntoIterator<Item = impl Into<OsString> + Clone>) -> ExitCode {
    match dispatch(args, true) {
        Ok(code) => code,
        Err(error) => {
            log::report(&error.to_string());
            ExitCode::FAILURE
        }
    }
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
        Command::Convert { files, to } => {
            let target = Format::from_extension_str(&to);
            let opts = ImageOptions::default();
            let mut status = ExitCode::SUCCESS;
            for input in files {
                let result = target
                    .ok_or(FliqError::UnsupportedFormat)
                    .and_then(|format| convert(&input, format, &opts).map(|out| (out, format)));
                match result {
                    Ok((out, format)) if out == input => writeln!(
                        std::io::stdout(),
                        "✓ {}: already {}",
                        input.display(),
                        format.display_name()
                    )?,
                    Ok((out, _)) => writeln!(
                        std::io::stdout(),
                        "✓ {} → {}",
                        input.display(),
                        out.display()
                    )?,
                    Err(err) => {
                        status = ExitCode::FAILURE;
                        let message = format!("✗ {}: {}", input.display(), err);
                        if windowed {
                            log::report(&message);
                        } else {
                            writeln!(std::io::stderr(), "{message}")?;
                        }
                    }
                }
            }
            Ok(status)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windowed_skip_succeeds() {
        assert_eq!(
            run_windowed([
                "fliqw",
                "convert",
                "tests/fixtures/sample.png",
                "--to",
                "png"
            ]),
            ExitCode::SUCCESS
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
