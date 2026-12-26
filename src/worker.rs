//! Bounded pool of disposable page processes. JSON control lines are followed by
//! exactly the advertised number of response bytes (no base64 for large PNGs).
use crate::{job::Job, net::Session, render, server::Options};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};
pub fn child() -> Result<u8> {
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let (j, mut session, id, limit): (Job, Session, String, usize) =
            serde_json::from_str(&line?)?;
        j.validate()?;
        match render::render(&mut session, &j, &id) {
            Ok(output) if output.bytes.len() <= limit => {
                writeln!(
                    stdout,
                    "{}",
                    json!({"type":output.mime,"size":output.bytes.len(),"session":session})
                )?;
                stdout.write_all(&output.bytes)?;
            }
            Ok(_) => writeln!(
                stdout,
                "{}",
                json!({"error":"too_large: output limit exceeded"})
            )?,
            Err(e) => writeln!(stdout, "{}", json!({"error":e.to_string()}))?,
        }
        stdout.flush()?
    }
    Ok(0)
}
// One monitor per process. Checking a completed job and arming its successor
// happen under the same lock, so a stale timer can never kill the next job.
enum Alarm {
    Idle,
    Running {
        until: Instant,
        limit: usize,
        peer: std::net::TcpStream,
    },
    Killed(&'static str),
    Stop,
}
struct Watch {
    state: Mutex<Alarm>,
    changed: Condvar,
}
impl Watch {
    fn start(child: Arc<Mutex<Child>>) -> Arc<Self> {
        let watch = Arc::new(Self {
            state: Mutex::new(Alarm::Idle),
            changed: Condvar::new(),
        });
        let shared = watch.clone();
        std::thread::spawn(move || {
            let pid = child.lock().unwrap().id();
            let mut state = shared.state.lock().unwrap();
            loop {
                let Alarm::Running { until, .. } = *state else {
                    if matches!(*state, Alarm::Stop) {
                        break;
                    }
                    state = shared.changed.wait(state).unwrap();
                    continue;
                };
                let interval = until
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(100));
                let (guard, timeout) = shared.changed.wait_timeout(state, interval).unwrap();
                state = guard;
                if !timeout.timed_out() {
                    continue;
                }
                if let Alarm::Running {
                    until,
                    limit,
                    ref peer,
                } = *state
                {
                    let why = if Instant::now() >= until {
                        Some("timeout: worker deadline")
                    } else if resident_mb(pid) > limit {
                        Some("internal: worker memory limit")
                    } else if matches!(peer.peek(&mut [0; 1]), Ok(0)) {
                        Some("internal: client disconnected")
                    } else {
                        None
                    };
                    if let Some(why) = why {
                        *state = Alarm::Killed(why);
                        let _ = child.lock().unwrap().kill();
                    }
                }
            }
        });
        watch
    }
    fn set(&self, state: Alarm) -> Alarm {
        let old = std::mem::replace(&mut *self.state.lock().unwrap(), state);
        self.changed.notify_one();
        old
    }
}
struct Worker {
    monitor: Arc<Watch>,
    child: Arc<Mutex<Child>>,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    jobs: usize,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.monitor.set(Alarm::Stop);
        if let Ok(mut p) = self.child.lock() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}
impl Worker {
    fn start() -> Result<Self> {
        let mut command = Command::new(std::env::current_exe()?);
        command.arg("__worker").env_clear();
        if let Some(file) = std::env::var_os("CROWSER_EXTRA_CA_CERTS") {
            command.env("CROWSER_EXTRA_CA_CERTS", file);
        }
        // Winsock needs the system installation path, even for loopback sockets.
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        let mut p = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = p.stdin.take().context("worker input")?;
        let output = BufReader::new(p.stdout.take().context("worker output")?);
        let child = Arc::new(Mutex::new(p));
        Ok(Self {
            monitor: Watch::start(child.clone()),
            child,
            input,
            output,
            jobs: 0,
        })
    }
    fn exchange(
        &mut self,
        j: &Job,
        s: &mut Session,
        id: &str,
        max: usize,
    ) -> Result<(String, Vec<u8>)> {
        self.jobs += 1;
        // ChildStdin is unbuffered. Send one frame per job, not one write per token.
        let mut frame = serde_json::to_vec(&(j, &*s, id, max))?;
        frame.push(b'\n');
        self.input.write_all(&frame)?;
        self.input.flush()?;
        let mut line = String::new();
        self.output.read_line(&mut line)?;
        let reply: V = serde_json::from_str(&line).context("internal: page worker exited")?;
        if let Some(e) = reply["error"].as_str() {
            bail!("{e}")
        }
        let size = reply["size"].as_u64().context("internal: missing size")? as usize;
        ensure!(size <= max, "too_large: output limit exceeded");
        let mut out = vec![0; size];
        self.output.read_exact(&mut out)?;
        *s = serde_json::from_value(reply["session"].clone())?;
        Ok((
            reply["type"]
                .as_str()
                .unwrap_or("application/octet-stream")
                .into(),
            out,
        ))
    }
}
#[derive(Default)]
struct PoolState {
    idle: Vec<Worker>,
    running: usize,
    waiting: usize,
    recycles: usize,
    timeouts: usize,
    crashes: usize,
    memory_kills: usize,
    cancellations: usize,
    active: std::collections::HashSet<u32>,
}
#[derive(Default)]
pub struct Pool {
    state: Mutex<PoolState>,
    available: Condvar,
}
impl Pool {
    pub fn reserve(&self, n: usize) -> Result<()> {
        let mut s = self.state.lock().unwrap();
        while s.idle.len() + s.running < n {
            s.idle.push(Worker::start()?);
        }
        Ok(())
    }
    pub fn busy(&self) -> usize {
        let s = self.state.lock().unwrap();
        s.running + s.waiting
    }
    pub fn metrics(&self, requests: usize) -> String {
        let s = self.state.lock().unwrap();
        let mb: usize = s
            .idle
            .iter()
            .map(|w| resident_mb(w.child.lock().unwrap().id()))
            .chain(s.active.iter().map(|p| resident_mb(*p)))
            .sum();
        let mut out = String::new();
        for (name, n) in [
            (r#"workers{state="idle"}"#, s.idle.len()),
            (r#"workers{state="busy"}"#, s.running),
            ("queue", s.waiting),
            ("worker_recycles_total", s.recycles),
            ("worker_timeouts_total", s.timeouts),
            ("worker_crashes_total", s.crashes),
            ("worker_memory_kills_total", s.memory_kills),
            ("worker_cancellations_total", s.cancellations),
            ("requests_total", requests),
            (
                r#"memory_bytes{role="service"}"#,
                resident_mb(std::process::id()) * 1048576,
            ),
            (r#"memory_bytes{role="workers"}"#, mb * 1048576),
        ] {
            out.push_str(&format!("blood_browser_{name} {n}\n"))
        }
        out
    }
    pub fn run(
        &self,
        opts: &Options,
        j: &Job,
        session: &mut Session,
        id: &str,
        client: &std::net::TcpStream,
    ) -> Result<(String, Vec<u8>)> {
        let deadline = Instant::now() + Duration::from_millis(j.timeout_ms.min(opts.timeout));
        let mut state = self.state.lock().unwrap();
        let cap = opts.in_flight.unwrap_or(opts.workers);
        if state.running >= cap {
            ensure!(state.waiting < opts.queue, "busy: queue full");
            state.waiting += 1;
            let (mut guard, timeout) = self
                .available
                .wait_timeout_while(
                    state,
                    deadline.saturating_duration_since(Instant::now()),
                    |s| s.running >= cap,
                )
                .unwrap();
            guard.waiting -= 1;
            ensure!(!timeout.timed_out(), "timeout: waiting for page worker");
            state = guard;
        }
        state.running += 1;
        let idle = state.idle.pop();
        drop(state);
        let mut cached = None;
        let mut pid = 0;
        let mut recycled = false;
        let result = (|| {
            let mut worker = if let Some(w) = idle {
                w
            } else {
                Worker::start()?
            };
            let child = worker.child.clone();
            let memory = opts.memory_mb;
            let peer = client.try_clone()?;
            peer.set_nonblocking(true)?;
            pid = child.lock().unwrap().id();
            self.state.lock().unwrap().active.insert(pid);
            worker.monitor.set(Alarm::Running {
                until: deadline,
                limit: memory,
                peer,
            });
            let out = worker.exchange(j, session, id, opts.max_output);
            if let Alarm::Killed(reason) = worker.monitor.set(Alarm::Idle) {
                bail!("{reason}")
            }
            recycled = worker.jobs >= opts.max_pages || opts.cold_workers;
            if out.is_ok() && !opts.cold_workers && worker.jobs < opts.max_pages {
                cached = Some(worker)
            }
            out
        })();
        let mut state = self.state.lock().unwrap();
        let _ = client.set_nonblocking(false);
        state.running -= 1;
        state.active.remove(&pid);
        if recycled {
            state.recycles += 1
        }
        if let Err(ref e) = result {
            let text = e.to_string();
            if text.starts_with("timeout:") {
                state.timeouts += 1
            } else if text.contains("client disconnected") {
                state.cancellations += 1
            } else if text.contains("worker memory limit") {
                state.memory_kills += 1
            } else if text.contains("worker exited") || e.is::<std::io::Error>() {
                state.crashes += 1
            }
        }
        if let Some(w) = cached
            && state.idle.len() < opts.workers
        {
            state.idle.push(w)
        }
        self.available.notify_one();
        result
    }
}
fn resident_mb(pid: u32) -> usize {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))?
                .split_whitespace()
                .nth(1)?
                .parse::<usize>()
                .ok()
        })
        .unwrap_or(0)
        / 1024
}
