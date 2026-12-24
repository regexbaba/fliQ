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

#[test]
fn files_of_a_worker_that_was_killed_are_listed_and_run_again() {
    let dir = tempfile::tempdir().unwrap();
    let session = format!("crash-{}", std::process::id());
    let command = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_fliqw"));
        cmd.current_dir(dir.path())
            .env("APPDATA", dir.path())
            .env("LOCALAPPDATA", dir.path())
            .env("FLIQ_TEST_SESSION", &session)
            .stdout(std::process::Stdio::null())
            .args(args);
        cmd
    };
    for name in ["lost.webp", "next.webp"] {
        fs::copy("tests/fixtures/sample.webp", dir.path().join(name)).unwrap();
    }
    let activity = dir.path().join("fliQ/activity");
    let list = || -> Option<std::path::PathBuf> {
        fs::read_dir(&activity).ok()?.flatten().find_map(|file| {
            let name = file.file_name().to_string_lossy().into_owned();
            name.starts_with("queue-").then(|| file.path())
        })
    };
    // Classic Explorer sends each PDF on its own, so the worker waits a second
    // for more. That leaves time to stop it before it does anything.
    let mut worker = command(&["combine-pdf", "lost.webp"]).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !list().is_some_and(|path| fs::read(path).is_ok_and(|bytes| !bytes.is_empty())) {
        assert!(
            Instant::now() < deadline,
            "the request was not written down"
        );
        thread::sleep(Duration::from_millis(5));
    }
    worker.kill().unwrap();
    worker.wait().unwrap();
    assert!(!dir.path().join("lost.pdf").exists());

    assert!(command(&["convert", "next.webp", "--to", "png"])
        .status()
        .unwrap()
        .success());
    let history = || -> serde_json::Value {
        serde_json::from_slice(&fs::read(activity.join("history.json")).unwrap()).unwrap()
    };
    let saved = history();
    assert_eq!(saved.as_array().unwrap().len(), 2);
    let lost = &saved[1];
    assert_eq!(lost["entries"][0]["name"], "lost.webp");
    assert_eq!(lost["entries"][0]["status"], "interrupted");
    // Nothing ran on its own, and a worker that ended normally left no list.
    assert!(!dir.path().join("lost.pdf").exists());
    assert!(list().is_none());

    let batch = lost["id"].as_str().unwrap();
    assert!(command(&["retry", batch]).status().unwrap().success());
    assert!(dir.path().join("lost.pdf").exists());
    assert_eq!(history()[0]["entries"][0]["status"], "completed");
}
