//! Keeps one Tailcraft helper running in host mode. The helper is restarted with
//! backoff when it fails, so the server recovers on its own. Nothing here can
//! affect the Minecraft server's normal port.

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crate::event::parse_event;

/// How long a helper gets to close after its stdin is closed, before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(3);

pub struct HostConfig {
    /// The helper executable.
    pub helper: PathBuf,
    /// Where tunnel connections are forwarded (the Java listener).
    pub target: SocketAddr,
    /// Persistent identity; the helper creates it on first use.
    pub key_file: PathBuf,
    /// Rewritten with the address on every `ready`. Informational only.
    pub address_file: PathBuf,
    /// The helper's own diagnostic output (stderr). Started fresh by each
    /// `Host`, so it holds the current server run only.
    pub log_file: PathBuf,
}

/// What the host reports to its owner, for logging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// The helper is reachable at this address.
    Ready(String),
    /// The helper failed and will be started again after `delay`.
    Retrying { reason: String, delay: Duration },
    /// The helper could not be started at all; there is no retry.
    LaunchFailed(String),
}

#[derive(Debug, Clone, Copy)]
pub struct Timings {
    pub startup_timeout: Duration,
    pub min_retry: Duration,
    pub max_retry: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Timings {
            startup_timeout: Duration::from_secs(45),
            min_retry: Duration::from_secs(5),
            max_retry: Duration::from_secs(300),
        }
    }
}

pub fn next_delay(current: Duration, max: Duration) -> Duration {
    (current * 2).min(max)
}

type Notify = Box<dyn Fn(Notice) + Send + Sync>;

pub struct Host {
    inner: Arc<Inner>,
}

struct Inner {
    config: HostConfig,
    timings: Timings,
    /// Opened (truncated) once per Host; every helper it launches appends to it.
    log: Option<std::fs::File>,
    notify: Notify,
    state: Mutex<State>,
}

struct State {
    /// Bumped whenever the current helper is replaced, so late events and
    /// timers from older helpers are ignored.
    generation: u64,
    stopped: bool,
    ready: bool,
    address: Option<String>,
    retry_delay: Duration,
    running: Option<Running>,
}

struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
}

impl Running {
    /// Closes stdin (the helper exits on EOF), then kills it if it lingers.
    fn stop(mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + STOP_GRACE;
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Host {
    pub fn start(config: HostConfig, notify: Notify) -> Host {
        Self::start_with_timings(config, Timings::default(), notify)
    }

    pub fn start_with_timings(config: HostConfig, timings: Timings, notify: Notify) -> Host {
        // Best effort: without a log file the helper output is dropped, never sent to the console.
        let log = std::fs::File::create(&config.log_file).ok();
        let inner = Arc::new(Inner {
            config,
            timings,
            log,
            notify,
            state: Mutex::new(State {
                generation: 0,
                stopped: false,
                ready: false,
                address: None,
                retry_delay: timings.min_retry,
                running: None,
            }),
        });
        let notice = Inner::launch(&inner, &mut inner.lock());
        inner.emit(notice);
        Host { inner }
    }

    pub fn address(&self) -> Option<String> {
        self.inner.lock().address.clone()
    }

    /// Deletes the identity and starts a helper with a new one. The new address
    /// arrives as a `Notice::Ready`.
    pub fn regenerate(&self) -> std::io::Result<()> {
        let (old, expected) = {
            let mut state = self.inner.lock();
            if state.stopped {
                return Err(std::io::Error::other("Tailcraft is not running"));
            }
            let old = state.replace();
            state.retry_delay = self.inner.timings.min_retry;
            (old, state.generation)
        };
        if let Some(old) = old {
            old.stop();
        }
        match std::fs::remove_file(&self.inner.config.key_file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let notice = {
            let mut state = self.inner.lock();
            if state.generation != expected || state.stopped {
                return Ok(());
            }
            Inner::launch(&self.inner, &mut state)
        };
        self.inner.emit(notice);
        Ok(())
    }

    /// Stops the helper for good. Safe to call more than once.
    pub fn stop(&self) {
        let old = {
            let mut state = self.inner.lock();
            state.stopped = true;
            state.replace()
        };
        if let Some(old) = old {
            old.stop();
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

impl State {
    /// Retires the current helper: its events are ignored from now on.
    fn replace(&mut self) -> Option<Running> {
        self.generation += 1;
        self.ready = false;
        self.address = None;
        self.running.take()
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Notices are emitted after the lock is released, so the owner's callback
    /// may call back into the host.
    fn emit(&self, notice: Option<Notice>) {
        if let Some(notice) = notice {
            (self.notify)(notice);
        }
    }

    fn launch(inner: &Arc<Inner>, state: &mut State) -> Option<Notice> {
        if state.stopped {
            return None;
        }
        state.generation += 1;
        state.ready = false;
        let generation = state.generation;
        let config = &inner.config;
        let spawned = Command::new(&config.helper)
            .arg("host")
            .arg("--target")
            .arg(config.target.to_string())
            .arg("--key-file")
            .arg(&config.key_file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(inner.log.as_ref().and_then(|f| f.try_clone().ok()).map_or_else(Stdio::null, Stdio::from))
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            // A missing binary or a host that blocks running executables: retrying won't help.
            Err(e) => return Some(Notice::LaunchFailed(e.to_string())),
        };
        let stdout = child.stdout.take().expect("stdout is piped");
        let stdin = child.stdin.take();
        state.running = Some(Running { child, stdin });

        let reader = Arc::clone(inner);
        thread::Builder::new()
            .name("tailcraft-helper-events".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    let Some(event) = parse_event(&line) else { continue };
                    match event.kind.as_str() {
                        "ready" => {
                            if let Some(address) = event.address {
                                Inner::on_ready(&reader, generation, address);
                            }
                        }
                        "error" => {
                            let reason = format!(
                                "{}: {}",
                                event.code.unwrap_or_default(),
                                event.message.unwrap_or_default()
                            );
                            Inner::on_failure(&reader, generation, reason);
                        }
                        _ => {}
                    }
                }
                Inner::on_failure(&reader, generation, "helper exited".into());
            })
            .expect("spawn helper event thread");

        let watchdog = Arc::clone(inner);
        let timeout = inner.timings.startup_timeout;
        thread::Builder::new()
            .name("tailcraft-helper-startup".into())
            .spawn(move || {
                thread::sleep(timeout);
                let late = {
                    let state = watchdog.lock();
                    state.generation == generation && !state.ready
                };
                if late {
                    let reason = format!("no ready event within {} seconds", timeout.as_secs_f32());
                    Inner::on_failure(&watchdog, generation, reason);
                }
            })
            .expect("spawn helper startup thread");
        None
    }

    fn on_ready(inner: &Arc<Inner>, generation: u64, address: String) {
        {
            let mut state = inner.lock();
            if state.generation != generation || state.stopped {
                return;
            }
            state.ready = true;
            state.address = Some(address.clone());
            state.retry_delay = inner.timings.min_retry;
        }
        // Best effort: the file is only a convenience copy of the address.
        let _ = std::fs::write(&inner.config.address_file, format!("{address}\n"));
        inner.emit(Some(Notice::Ready(address)));
    }

    fn on_failure(inner: &Arc<Inner>, generation: u64, reason: String) {
        let (old, delay, expected) = {
            let mut state = inner.lock();
            if state.generation != generation || state.stopped {
                return;
            }
            let old = state.replace();
            let delay = state.retry_delay;
            state.retry_delay = next_delay(delay, inner.timings.max_retry);
            (old, delay, state.generation)
        };
        if let Some(old) = old {
            old.stop();
        }
        inner.emit(Some(Notice::Retrying { reason, delay }));

        let retry = Arc::clone(inner);
        thread::Builder::new()
            .name("tailcraft-helper-retry".into())
            .spawn(move || {
                thread::sleep(delay);
                let notice = {
                    let mut state = retry.lock();
                    if state.generation != expected {
                        return;
                    }
                    Inner::launch(&retry, &mut state)
                };
                retry.emit(notice);
            })
            .expect("spawn helper retry thread");
    }
}
