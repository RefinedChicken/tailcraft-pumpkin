//! Tailcraft for Pumpkin: runs the Tailcraft helper so this server has a
//! permanent `tc...` address that players with the Tailcraft mod can join.
//!
//! This is a native plugin: it only works inside the Pumpkin binary it was built
//! with (see scripts/build.sh). It deliberately avoids tokio: the plugin carries
//! its own copy, which has no runtime in the server's threads.

mod commands;

use std::sync::{Arc, Mutex};

use pumpkin::plugin::Context;
use pumpkin_api_macros::{plugin_impl, plugin_method};
use tailcraft_host::{Host, HostConfig, Notice, forward_target, install_helper};

const HELPER: &[u8] = include_bytes!(env!("TAILCRAFT_HELPER_BIN"));

#[plugin_method]
async fn on_load(&self, context: Arc<Context>) -> Result<(), String> {
    context.init_log();
    let dir = context.get_data_folder();
    let target = forward_target(context.server.advanced_config.networking.java.address);

    let helper = match install_helper(&dir, HELPER) {
        Ok(path) => path,
        Err(e) => {
            context.log(format!(
                "Tailcraft could not write its network helper to {}: {e}. The server is still reachable on its normal port.",
                dir.display()
            ));
            return Ok(());
        }
    };

    let log = Arc::clone(&context);
    let host = Arc::new(Host::start(
        HostConfig {
            helper,
            target,
            key_file: dir.join("server.key"),
            address_file: dir.join("address.txt"),
            log_file: dir.join("helper.log"),
        },
        Box::new(move |notice| log_notice(&log, notice)),
    ));
    *self.host.lock().unwrap() = Some(Arc::clone(&host));
    commands::register(&context, host, target)
}

#[plugin_method]
async fn on_unload(&self, _context: Arc<Context>) -> Result<(), String> {
    if let Some(host) = self.host.lock().unwrap().take() {
        host.stop();
    }
    Ok(())
}

fn log_notice(context: &Context, notice: Notice) {
    match notice {
        Notice::Ready(address) => {
            for line in [
                "================================================================",
                "Tailcraft is ready. Players with the Tailcraft mod can join by pasting this",
                "address into Add Server or Direct Connect:",
                &address,
                "Anyone with this address can reach the server; whitelist and online-mode still",
                "apply. It is also saved in plugins/data/tailcraft/address.txt. Make a new one with",
                "/tailcraft regenerate.",
                "================================================================",
            ] {
                context.log(line);
            }
        }
        Notice::Retrying { reason, delay } => context.log(format!(
            "Tailcraft lost its connection ({reason}). Retrying in {} seconds. The server is still reachable on its normal port.",
            delay.as_secs()
        )),
        Notice::LaunchFailed(message) => context.log(format!(
            "Tailcraft could not start its network helper: {message}. The server is still reachable on its normal port."
        )),
    }
}

#[plugin_impl]
pub struct Tailcraft {
    host: Mutex<Option<Arc<Host>>>,
}

impl Tailcraft {
    pub fn new() -> Self {
        Tailcraft { host: Mutex::new(None) }
    }
}

impl Default for Tailcraft {
    fn default() -> Self {
        Self::new()
    }
}
