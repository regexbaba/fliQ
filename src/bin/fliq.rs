fn main() -> anyhow::Result<std::process::ExitCode> {
    Ok(fliq::run(std::env::args_os())?)
}
