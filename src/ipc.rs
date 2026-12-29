use crate::{
    config::Config,
    convert::RunOutput,
    error::{FliqError, Result},
    formats::Format,
    log,
    notify::Batch,
    queue::{Job, Queue, Task},
};
use std::{
    io::{self, ErrorKind},
    process::ExitCode,
    sync::atomic::Ordering,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions},
    sync::mpsc,
    task::JoinSet,
    time::{sleep, sleep_until, timeout, Instant},
};
use windows::{core::PWSTR, Win32::System::WindowsProgramming::GetUserNameW};

const TIMEOUT: Duration = Duration::from_secs(2);
const MAX_MESSAGE: usize = 1024 * 1024;

fn sanitize(user: &str) -> String {
    user.chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn pipe_name() -> Result<String> {
    let mut buf = [0u16; 257];
    let mut len = buf.len() as u32;
    // SAFETY: len is the capacity in UTF-16 units and includes space for the terminator.
    unsafe { GetUserNameW(Some(PWSTR(buf.as_mut_ptr())), &mut len) }
        .map_err(|err| FliqError::Ipc(err.to_string()))?;
    let user = String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]);
    let mut name = format!(r"\\.\pipe\fliq-{}", sanitize(&user));
    // Keep subprocess tests independent of the developer's Explorer session.
    if let Ok(session) = std::env::var("FLIQ_TEST_SESSION") {
        name.push_str(&format!("-test-{}", sanitize(&session)));
    }
    Ok(name)
}

pub(crate) fn submit(jobs: Vec<Job>, config: Config) -> Result<ExitCode> {
    tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()?
        .block_on(elect(pipe_name()?, jobs, config))
}

fn listener(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    ServerOptions::new()
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .create(name)
}

async fn elect(name: String, mut jobs: Vec<Job>, config: Config) -> Result<ExitCode> {
    while let Some(job) = jobs.last_mut() {
        let bytes = message(job)?;
        // Workers before 0.3.0 turn down a request that says it is complete.
        let complete = std::mem::take(&mut job.complete);
        let older = complete.then(|| message(job)).transpose()?;
        job.complete = complete;
        if let Some(pipe) = deliver(&name, &bytes, older.as_deref()).await? {
            return serve(&name, pipe, jobs, config).await;
        }
        jobs.pop();
    }
    Ok(ExitCode::SUCCESS)
}

fn message(job: &Job) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(job)?;
    bytes.push(b'\n');
    if bytes.len() > MAX_MESSAGE {
        return Err(FliqError::Ipc("request exceeds 1 MiB".into()));
    }
    Ok(bytes)
}

/// Hand a request to the running worker, or return the pipe if there is none.
/// A worker that hangs up without an answer gets `older` next.
async fn deliver(
    name: &str,
    mut bytes: &[u8],
    older: Option<&[u8]>,
) -> Result<Option<NamedPipeServer>> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match listener(name, true) {
            Ok(pipe) => return Ok(Some(pipe)),
            Err(e) if e.kind() == ErrorKind::PermissionDenied || e.raw_os_error() == Some(231) => {}
            Err(e) => return Err(e.into()),
        }
        let result = tokio::time::timeout_at(deadline, async {
            let mut client = ClientOptions::new().open(name)?;
            client.write_all(bytes).await?;
            let mut ack = [0; 2];
            client.read_exact(&mut ack).await?;
            Ok::<_, io::Error>(ack)
        })
        .await;
        match result {
            Ok(Ok(ack)) if ack == *b"ok" => return Ok(None),
            Ok(Ok(_)) => return Err(FliqError::Ipc("job rejected".into())),
            Ok(Err(e))
                if matches!(
                    e.kind(),
                    ErrorKind::NotFound
                        | ErrorKind::BrokenPipe
                        | ErrorKind::UnexpectedEof
                        | ErrorKind::ConnectionReset
                ) || matches!(e.raw_os_error(), Some(231..=233)) =>
            {
                if matches!(
                    e.kind(),
                    ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset
                ) {
                    bytes = older.unwrap_or(bytes);
                }
            }
            Ok(Err(e)) => return Err(e.into()),
            Err(_) => break,
        }
        if Instant::now() >= deadline {
            break;
        }
        // The last server may have retired between election and opening the pipe.
        sleep(Duration::from_millis(10)).await;
    }
    Err(FliqError::Ipc("no acknowledgement within 2 seconds".into()))
}

async fn receive(mut pipe: NamedPipeServer) -> Result<(NamedPipeServer, Job)> {
    let mut data = Vec::new();
    let mut reader = BufReader::new((&mut pipe).take(MAX_MESSAGE as u64));
    timeout(TIMEOUT, reader.read_until(b'\n', &mut data))
        .await
        .map_err(|_| FliqError::Ipc("client timed out".into()))??;
    if data.last() != Some(&b'\n') {
        return Err(FliqError::Ipc("incomplete request".into()));
    }
    let job: Job = serde_json::from_slice(&data)?;
    if job.files.is_empty() || job.files.iter().any(|path| !path.is_absolute()) {
        return Err(FliqError::Ipc("expected absolute file paths".into()));
    }
    Ok((pipe, job))
}

struct Completion {
    index: usize,
    task: Task,
    result: Result<RunOutput>,
    published: Option<crate::activity::Published>,
}

fn execute(task: &Task, notifications: bool) -> Result<RunOutput> {
    if task.group.is_empty() {
        return task.to.run(&task.file, &task.opts, Some(notifications));
    }
    let _reservation = crate::resources::Reservation::exclusive()?;
    let mut files = task.group.clone();
    let (mut stills, mut partial) = (0, 0);
    let output = if task.to == crate::convert::Operation::Action(crate::convert::Action::MergePdf) {
        if !task.opts.keep_order {
            crate::documents::sort_by_name(&mut files);
        }
        crate::documents::edit::merge(&files, true)?
    } else {
        let output = if task.opts.keep_order {
            crate::documents::combine_in_order(files)?
        } else {
            crate::documents::combine(files)?
        };
        stills = crate::convert::animation::count(&task.group);
        partial = crate::convert::jpeg_end::count(&task.group);
        output
    };
    Ok(RunOutput {
        output,
        remux: false,
        source: None,
        stills,
        partial,
        // One file made from several has no size to compare with.
        sizes: None,
    })
}

async fn serve(
    name: &str,
    mut pipe: NamedPipeServer,
    own: Vec<Job>,
    mut config: Config,
) -> Result<ExitCode> {
    let start = Instant::now();
    let mut queue = Queue::default();
    for job in own {
        queue.push(job, start.elapsed());
    }
    // Requests are written down before anything else happens to them, so that
    // a crash cannot lose them.
    let mut journal = crate::activity::Journal::open()
        .inspect_err(|e| log::report(&format!("Activity: {e}")))
        .ok();
    if let Some(list) = &mut journal {
        list.waiting(queue.waiting());
    }
    let crew = crate::resources::crew(crate::resources::task_threads(&config)?)?;
    let mut used = Vec::new();
    let mut clients = JoinSet::new();
    let (tx, mut rx) = mpsc::unbounded_channel::<Completion>();
    let mut active = None::<Batch>;
    let mut recorder = None::<crate::activity::Recorder>;
    let mut status = ExitCode::SUCCESS;
    loop {
        let deadline = queue.deadline();
        let flush_at = recorder
            .as_ref()
            .and_then(|r| r.flush_deadline())
            .map(Instant::from_std);
        let progress_at = active
            .as_ref()
            .and_then(Batch::progress_at)
            .map(Instant::from_std);
        tokio::select! {
            biased;
            _ = sleep_until(progress_at.unwrap_or(start)), if progress_at.is_some() => {
                if let Some(batch) = &mut active {
                    batch.show_progress();
                }
            }
            _ = sleep_until(flush_at.unwrap_or(start)), if flush_at.is_some() => {
                if let Some(history) = &mut recorder {
                    history.flush();
                }
            }
            connected = pipe.connect(), if clients.len() < 64 => {
                connected?;
                queue.touch(start.elapsed());
                // Keep at least one server handle alive throughout the handoff.
                let next = listener(name, false)?;
                clients.spawn(receive(pipe));
                pipe = next;
            }
            Some(client) = clients.join_next(), if !clients.is_empty() => {
                match client.map_err(|err| FliqError::Ipc(err.to_string()))? {
                    Ok((mut client, job)) => {
                        queue.push(job, start.elapsed());
                        if let Some(list) = &mut journal {
                            list.waiting(queue.waiting());
                        }
                        if let Err(e) = client.write_all(b"ok\n").await {
                            log::report(&e.to_string());
                        }
                    }
                    Err(e) => log::report(&e.report()),
                }
                queue.touch(start.elapsed());
            }
            Some(done) = rx.recv(), if active.is_some() => {
                if let Some(history) = &mut recorder {
                    history.record(done.index, &done.task, &done.result, done.published);
                }
                if let Some(list) = &mut journal {
                    list.done(done.index);
                }
                match &done.result {
                    Err(_) => status = ExitCode::FAILURE,
                    Ok(outcome) if done.task.group.is_empty() => {
                        used.extend(done.task.to.usage_pair(&done.task.file, outcome, &config));
                    }
                    Ok(_) => {}
                }
                if let Some(batch) = active.as_mut() {
                    batch.record(done.index, &done.task, done.result);
                    if batch.complete() {
                        batch.summarize();
                        recorder = None;
                        active = None;
                        queue.finish(start.elapsed());
                        if let Some(list) = journal.as_mut().filter(|_| queue.waiting().next().is_none()) {
                            list.idle();
                        }
                        // One read and atomic write per batch, from the single queue server.
                        crate::usage::record_all(&std::mem::take(&mut used));
                    }
                }
            }
            _ = sleep_until(start + deadline.unwrap_or_default()), if deadline.is_some() && clients.is_empty() => {
                if queue.can_exit(start.elapsed()) {
                    return Ok(status);
                }
                if let Some(tasks) = queue.start(start.elapsed()) {
                    // Settings may have changed since this worker started.
                    config = Config::load();
                    let notifications = config.notifications;
                    recorder = crate::activity::Recorder::start(tasks.len())
                        .inspect_err(|e| log::report(&format!("Activity: {e}"))).ok();
                    if let Some(list) = &mut journal {
                        list.start(recorder.as_ref().map(|r| r.id()), &tasks, queue.waiting());
                    }
                    let mut batch = Batch::new(tasks.len(), notifications, &config.language);
                    batch.pictures = tasks.iter().all(|task| {
                        Format::from_name(&task.file).is_some_and(Format::is_picture)
                    });
                    let cancel = batch.cancel_flag();
                    active = Some(batch);
                    for (index, task) in tasks.into_iter().enumerate() {
                        let tx = tx.clone();
                        let cancel = cancel.clone();
                        let track = recorder.is_some() && index < crate::activity::DETAILS;
                        let work = Box::new(move || {
                            crate::resources::cancel_with(cancel.clone());
                            let (result, published) = if cancel.load(Ordering::Relaxed) {
                                (Err(FliqError::Cancelled), None)
                            } else if track {
                                crate::activity::track(|| execute(&task, notifications))
                            } else {
                                (execute(&task, notifications), None)
                            };
                            let _ = tx.send(Completion {
                                published,
                                index,
                                task,
                                result,
                            });
                        });
                        crew.send(work).map_err(|e| FliqError::Ipc(e.to_string()))?;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sanitized_name_and_job_wire_format() {
        assert_eq!(sanitize(r"Ç A\B:/"), "Ç_A_B__");
        let job: Job = serde_json::from_str(r#"{"files":["a.jpg"],"to":"png","opts":{}}"#).unwrap();
        assert_eq!(job.opts.jpeg_quality, 90);
        assert_eq!(serde_json::to_value(job).unwrap()["to"], "png");
    }

    #[test]
    fn an_older_worker_still_gets_a_complete_selection() {
        let name = format!(r"\\.\pipe\fliq-test-older-{}", std::process::id());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut job: Job =
            serde_json::from_str(r#"{"files":["a.jpg"],"to":"png","opts":{}}"#).unwrap();
        job.complete = true;
        let received = runtime.block_on(async {
            let mut pipe = listener(&name, true).unwrap();
            let server = tokio::spawn({
                let name = name.clone();
                async move {
                    let mut requests = Vec::new();
                    loop {
                        pipe.connect().await.unwrap();
                        let next = listener(&name, false).unwrap();
                        let mut line = Vec::new();
                        let _ = BufReader::new(&mut pipe).read_until(b'\n', &mut line).await;
                        let line = String::from_utf8(line).unwrap();
                        let refused = line.contains("complete");
                        requests.push(line);
                        if !refused {
                            pipe.write_all(b"ok").await.unwrap();
                            pipe.flush().await.unwrap();
                            return requests;
                        }
                        pipe = next;
                    }
                }
            });
            let _ = elect(name.clone(), vec![job], Config::default())
                .await
                .unwrap();
            server.await.unwrap()
        });
        assert_eq!(received.len(), 2);
        assert!(received[1].contains("a.jpg"));
    }
}
