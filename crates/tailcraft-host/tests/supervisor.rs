//! Supervisor behavior against fake helpers (small shell scripts).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use tailcraft_host::{Host, HostConfig, Notice, Timings, next_delay};

const FAST: Timings = Timings {
    startup_timeout: Duration::from_secs(5),
    min_retry: Duration::from_millis(200),
    max_retry: Duration::from_millis(800),
};

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tailcraft-host-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Fixture { dir }
    }

    /// Writes a fake helper. `body` runs after the script logs its launch and
    /// arguments; `$n` is this launch's number, starting at 1.
    fn helper(&self, body: &str) -> PathBuf {
        let path = self.dir.join("fake-helper");
        let script = format!(
            "#!/bin/sh\necho x >> '{d}/launches'\nn=$(wc -l < '{d}/launches')\necho \"$@\" > '{d}/args'\n{body}\n",
            d = self.dir.display()
        );
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn config(&self, helper: PathBuf) -> HostConfig {
        HostConfig {
            helper,
            target: "127.0.0.1:25570".parse().unwrap(),
            key_file: self.dir.join("server.key"),
            address_file: self.dir.join("address.txt"),
            log_file: self.dir.join("helper.log"),
        }
    }

    fn launches(&self) -> usize {
        fs::read_to_string(self.dir.join("launches")).map_or(0, |s| s.lines().count())
    }

    fn start(&self, helper: PathBuf, timings: Timings) -> (Host, Receiver<Notice>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let host = Host::start_with_timings(
            self.config(helper),
            timings,
            Box::new(move |notice| {
                let _ = tx.lock().unwrap().send(notice);
            }),
        );
        (host, rx)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn next(rx: &Receiver<Notice>) -> Notice {
    rx.recv_timeout(Duration::from_secs(5)).expect("no notice within 5 s")
}

fn running(path: &Path) -> bool {
    Command::new("pgrep")
        .arg("-f")
        .arg(path)
        .output()
        .unwrap()
        .status
        .success()
}

const READY: &str = r#"echo '{"type":"ready","mode":"host","address":"tcFAKE"}'"#;

#[test]
fn ready_sets_address_and_file() {
    let f = Fixture::new("ready");
    let helper = f.helper(&format!("{READY}\ncat > /dev/null"));
    let (host, rx) = f.start(helper, FAST);

    assert_eq!(next(&rx), Notice::Ready("tcFAKE".into()));
    assert_eq!(host.address().as_deref(), Some("tcFAKE"));
    assert_eq!(fs::read_to_string(f.dir.join("address.txt")).unwrap(), "tcFAKE\n");
    let args = fs::read_to_string(f.dir.join("args")).unwrap();
    assert_eq!(
        args.trim(),
        format!("host --target 127.0.0.1:25570 --key-file {}", f.dir.join("server.key").display())
    );
    host.stop();
}

#[test]
fn retries_after_error_event() {
    let f = Fixture::new("retry");
    let helper = f.helper(&format!(
        "{READY}\nif [ \"$n\" = 1 ]; then echo '{{\"type\":\"error\",\"code\":\"derp_unreachable\",\"message\":\"x\"}}'; fi\ncat > /dev/null"
    ));
    let (host, rx) = f.start(helper, FAST);

    assert_eq!(next(&rx), Notice::Ready("tcFAKE".into()));
    assert_eq!(
        next(&rx),
        Notice::Retrying { reason: "derp_unreachable: x".into(), delay: FAST.min_retry }
    );
    assert_eq!(host.address(), None);
    assert_eq!(next(&rx), Notice::Ready("tcFAKE".into()));
    assert_eq!(f.launches(), 2);
    host.stop();
}

#[test]
fn exit_before_ready_retries_with_growing_delay() {
    let f = Fixture::new("exit");
    let helper = f.helper("exit 1");
    let (host, rx) = f.start(helper, FAST);

    let Notice::Retrying { reason, delay } = next(&rx) else { panic!("expected Retrying") };
    assert_eq!(reason, "helper exited");
    assert_eq!(delay, FAST.min_retry);
    assert_eq!(next(&rx), Notice::Retrying { reason: "helper exited".into(), delay: FAST.min_retry * 2 });
    host.stop();
}

#[test]
fn startup_timeout_retries() {
    let f = Fixture::new("timeout");
    let helper = f.helper("cat > /dev/null");
    let timings = Timings { startup_timeout: Duration::from_millis(200), ..FAST };
    let (host, rx) = f.start(helper.clone(), timings);

    let Notice::Retrying { reason, .. } = next(&rx) else { panic!("expected Retrying") };
    assert!(reason.contains("ready"), "{reason}");
    host.stop();
    assert!(!running(&helper));
}

#[test]
fn stop_during_retry_launches_nothing() {
    let f = Fixture::new("stop");
    let helper = f.helper("exit 1");
    let timings = Timings { min_retry: Duration::from_millis(500), ..FAST };
    let (host, rx) = f.start(helper.clone(), timings);

    assert!(matches!(next(&rx), Notice::Retrying { .. }));
    host.stop();
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(f.launches(), 1);
    assert!(!running(&helper));
}

#[test]
fn stop_ends_a_running_helper() {
    let f = Fixture::new("stoprun");
    let helper = f.helper(&format!("{READY}\ncat > /dev/null"));
    let (host, rx) = f.start(helper.clone(), FAST);

    assert_eq!(next(&rx), Notice::Ready("tcFAKE".into()));
    assert!(running(&helper));
    host.stop();
    assert!(!running(&helper));
    assert_eq!(host.address(), None);
}

#[test]
fn regenerate_ignores_old_helper() {
    let f = Fixture::new("regen");
    fs::write(f.dir.join("server.key"), "old key").unwrap();
    let helper = f.helper(&format!(
        "if [ \"$n\" = 1 ]; then sleep 1; echo '{{\"type\":\"ready\",\"address\":\"tcOLD\"}}'; else test -e '{d}/server.key' && echo key-present > '{d}/key-check'; echo '{{\"type\":\"ready\",\"address\":\"tcNEW\"}}'; fi\ncat > /dev/null",
        d = f.dir.display()
    ));
    let (host, rx) = f.start(helper, FAST);

    std::thread::sleep(Duration::from_millis(200));
    host.regenerate().unwrap();
    assert_eq!(next(&rx), Notice::Ready("tcNEW".into()));
    assert!(rx.recv_timeout(Duration::from_millis(1500)).is_err(), "old helper's ready leaked");
    assert_eq!(host.address().as_deref(), Some("tcNEW"));
    assert!(!f.dir.join("key-check").exists(), "key file still present at second launch");
    host.stop();
}

#[test]
fn regenerate_after_stop_is_an_error() {
    let f = Fixture::new("regenstop");
    let helper = f.helper(&format!("{READY}\ncat > /dev/null"));
    let (host, rx) = f.start(helper, FAST);
    assert_eq!(next(&rx), Notice::Ready("tcFAKE".into()));
    host.stop();
    assert!(host.regenerate().is_err());
}

#[test]
fn launch_failure_reports_once() {
    let f = Fixture::new("missing");
    let (host, rx) = f.start(f.dir.join("does-not-exist"), FAST);

    assert!(matches!(next(&rx), Notice::LaunchFailed(_)));
    assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());
    host.stop();
}

#[test]
fn backoff_doubles_up_to_five_minutes() {
    assert_eq!(next_delay(Duration::from_secs(5), Duration::from_secs(300)), Duration::from_secs(10));
    assert_eq!(next_delay(Duration::from_secs(160), Duration::from_secs(300)), Duration::from_secs(300));
    assert_eq!(next_delay(Duration::from_secs(300), Duration::from_secs(300)), Duration::from_secs(300));
}

#[test]
fn default_timings_match_the_spec() {
    let t = Timings::default();
    assert_eq!(t.startup_timeout, Duration::from_secs(45));
    assert_eq!(t.min_retry, Duration::from_secs(5));
    assert_eq!(t.max_retry, Duration::from_secs(300));
}

#[test]
fn helper_stderr_goes_to_log_file_not_the_console() {
    let f = Fixture::new("stderr");
    fs::write(f.dir.join("helper.log"), "from an earlier run\n").unwrap();
    let helper = f.helper(&format!("echo \"diagnostic $n\" >&2\n{READY}\ncat > /dev/null"));
    let (host, rx) = f.start(helper, FAST);

    assert_eq!(next(&rx), Notice::Ready("tcFAKE".into()));
    host.stop();
    let log = fs::read_to_string(f.dir.join("helper.log")).unwrap();
    assert_eq!(log, "diagnostic 1\n", "log should hold only this run's helper output");
}
