#![cfg(windows)]

use std::{
    fs,
    process::Command,
    sync::Barrier,
    thread,
    time::{Duration, Instant},
};

#[test]
fn twenty_simultaneous_processes_elect_one_worker() {
    const COUNT: usize = 20;
    let dir = tempfile::tempdir().unwrap();
    let session = format!("race-{}", std::process::id());
    let barrier = Barrier::new(COUNT);
    let folders: Vec<_> = (0..COUNT)
        .map(|index| {
            let folder = dir.path().join(format!("image {index}"));
            fs::create_dir(&folder).unwrap();
            fs::copy("tests/fixtures/sample.webp", folder.join("test.webp")).unwrap();
            folder
        })
        .collect();
    let start = Instant::now();
    let outputs = thread::scope(|scope| {
        let handles: Vec<_> = folders
            .iter()
            .map(|folder| {
                let (session, barrier, dir) = (&session, &barrier, &dir);
                scope.spawn(move || {
                    let mut command = Command::new(env!("CARGO_BIN_EXE_fliqw"));
                    command
                        .current_dir(folder)
                        .env("APPDATA", dir.path())
                        .env("LOCALAPPDATA", dir.path())
                        .env("FLIQ_TEST_SESSION", session)
                        .args(["convert", "test.webp", "test.webp", "--to", "png"]);
                    barrier.wait();
                    command.output().unwrap()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    let log = fs::read_to_string(dir.path().join("fliQ/logs/fliq.log")).unwrap_or_default();
    for result in &outputs {
        assert!(result.status.success(), "{result:?} {log}");
    }
    // Only the server writes results. A client exits immediately after acknowledgement.
    let workers: Vec<_> = outputs
        .iter()
        .filter(|out| !out.stdout.is_empty())
        .collect();
    assert_eq!(workers.len(), 1, "{log}");
    assert_eq!(
        String::from_utf8_lossy(&workers[0].stdout).lines().count(),
        COUNT
    );
    // Requests with several files start at once. The worker then waits three idle seconds.
    assert!(start.elapsed() >= Duration::from_secs(3));
    for folder in folders {
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        assert_eq!(image::open(folder.join("test.png")).unwrap().width(), 32);
    }
}

#[test]
fn worker_accepts_twenty_clients_after_a_fifty_file_batch() {
    let dir = tempfile::tempdir().unwrap();
    let session = format!("batch-{}", std::process::id());
    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_fliqw"));
        cmd.current_dir(dir.path())
            .env("APPDATA", dir.path())
            .env("LOCALAPPDATA", dir.path())
            .env("FLIQ_TEST_SESSION", &session)
            .arg("convert");
        cmd
    };
    let mut worker = command();
    for i in 0..70 {
        let name = format!("{i}.webp");
        fs::copy("tests/fixtures/sample.webp", dir.path().join(&name)).unwrap();
        if i < 50 {
            worker.arg(name);
        }
    }
    let mut child = worker
        .args(["--to", "png"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let log = dir.path().join("fliQ/logs/fliq.log");
    while !fs::read_to_string(&log)
        .unwrap_or_default()
        .contains("50 files converted to PNG")
    {
        assert!(
            Instant::now() < deadline && child.try_wait().unwrap().is_none(),
            "server did not complete the first batch"
        );
        thread::sleep(Duration::from_millis(20));
    }
    // The running worker follows settings saved between two batches.
    let usage = || fs::read_to_string(dir.path().join("fliQ/usage.json")).unwrap_or_default();
    while !usage().contains("50") {
        assert!(Instant::now() < deadline, "usage was not recorded");
        thread::sleep(Duration::from_millis(20));
    }
    let config = dir.path().join("fliQ/config.toml");
    fs::write(config, "adaptive_ordering = false\n").unwrap();
    let clients: Vec<_> = (50..70)
        .map(|i| {
            command()
                .arg(format!("{i}.webp"))
                .args(["--to", "png"])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for client in clients {
        let out = client.wait_with_output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty());
    }
    let pid = child.id();
    assert!(child.wait().unwrap().success());
    assert!(usage().contains("50"), "{}", usage());
    let summaries = fs::read_to_string(log).unwrap();
    assert!(
        summaries
            .lines()
            .all(|line| line.contains(&format!("[pid={pid}]"))),
        "{summaries}"
    );
    for i in 0..70 {
        assert_eq!(
            image::open(dir.path().join(format!("{i}.png")))
                .unwrap()
                .width(),
            32
        );
    }
}
