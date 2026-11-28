//! Runs the real Go helper against Tailcat's public DERP servers.
//!
//! TAILCRAFT_HELPER=$PWD/target/helper/tailcraft-helper \
//!     scripts/cargo.sh test -p tailcraft-host --test real_helper -- --ignored

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use tailcraft_host::{Host, HostConfig, Notice};

fn start(dir: &std::path::Path) -> (Host, Receiver<Notice>) {
    let helper = PathBuf::from(std::env::var("TAILCRAFT_HELPER").expect("set TAILCRAFT_HELPER"));
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let host = Host::start(
        HostConfig {
            helper,
            target: "127.0.0.1:25570".parse().unwrap(),
            key_file: dir.join("server.key"),
            address_file: dir.join("address.txt"),
            log_file: dir.join("helper.log"),
        },
        Box::new(move |n| {
            let _ = tx.lock().unwrap().send(n);
        }),
    );
    (host, rx)
}

fn ready(rx: &Receiver<Notice>) -> String {
    match rx.recv_timeout(Duration::from_secs(45)).expect("no notice within 45 s") {
        Notice::Ready(address) => address,
        other => panic!("expected Ready, got {other:?}"),
    }
}

#[test]
#[ignore = "needs the real helper and internet access"]
fn real_helper_keeps_and_regenerates_its_address() {
    let dir = std::env::temp_dir().join(format!("tailcraft-real-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let (host, rx) = start(&dir);
    let first = ready(&rx);
    assert!(first.starts_with("tc"), "{first}");
    host.stop();
    drop(host);

    let (host, rx) = start(&dir);
    assert_eq!(ready(&rx), first, "address changed across restart");

    host.regenerate().unwrap();
    let second = ready(&rx);
    assert!(second.starts_with("tc"));
    assert_ne!(second, first);

    let key = fs::read(dir.join("server.key")).unwrap();
    assert!(!String::from_utf8_lossy(&key).contains(&second), "key file contains the address");
    assert_eq!(fs::read_to_string(dir.join("address.txt")).unwrap(), format!("{second}\n"));
    host.stop();
    let _ = fs::remove_dir_all(&dir);
}
