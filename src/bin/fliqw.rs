#![windows_subsystem = "windows"]

fn main() -> std::process::ExitCode {
    fliq::run_windowed(std::env::args_os())
}
