# Tailcraft for Pumpkin Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A native Pumpkin plugin (`libtailcraft.so`) that runs the Tailcraft Go helper so a Pumpkin server has a permanent `tc...` address the existing Tailcraft client mod can join.

**Architecture:** Two Rust crates join Pumpkin's own Cargo workspace (the pinned `pumpkin/` submodule) at build time, so the server binary and the plugin are built in one `cargo build` and always match. `tailcraft-host` (std + serde_json, no Pumpkin types) owns everything about the helper process: target address, event parsing, start/stop/retry/regenerate. `tailcraft` (cdylib) is thin Pumpkin glue: on load it writes out the embedded helper, starts a `tailcraft-host::Host`, logs the banner, and registers `/tailcraft`.

**Tech Stack:** Rust 1.99.1, Pumpkin `eda6944` (`pumpkin-core` native plugin API v5), Go 1.27.4 helper from Tailcraft v0.6.1, serde_json, std threads/processes.

**Spec:** `docs/superpowers/specs/2026-11-28-tailcraft-pumpkin-design.md`

## Global Constraints

- All work happens on the Crafty host, in `~/tailcraft-pumpkin`; Linux x86_64 only.
- Pumpkin pinned at `eda69440e6369c5f8a05c3f69fc809c40dab93a6`. Never commit changes inside `pumpkin/`; workspace edits are made by script and reverted.
- Every cargo invocation goes through `scripts/cargo.sh` (same `RUSTFLAGS="-C target-cpu=x86-64-v3"`, same `CARGO_TARGET_DIR=<repo>/target`, `nice -n 19`, `oom_score_adj=1000`). Server and plugin are produced by ONE `cargo build --release -p pumpkin -p tailcraft`.
- `helper/` is the Tailcraft v0.6.1 helper, unchanged. Virtual port 25565.
- Key file `plugins/data/tailcraft/server.key`; address file `plugins/data/tailcraft/address.txt`. The key never appears in logs or the address file.
- Retry backoff: 5 s, doubling, capped at 300 s; reset to 5 s after a `ready`. Startup timeout 45 s.
- Commands: `/tailcraft address`, `/tailcraft regenerate`; permission node `tailcraft:command.tailcraft`, default `Op(PermissionLvl::Four)`.
- Plugin code never uses tokio (the plugin carries its own tokio copy with no runtime). Use std threads and `std::process`. Call `context.init_log()` before `context.log`.
- Commits: normal English messages ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; push with `git push` (deploy key already configured).

## Review Focus

1. Helper dies after `ready` (DERP drop, crash): address cleared, retry with backoff, same address returns. Tested in Task 2 (`retries_after_error_event`).
2. Server stops while a helper is starting or a retry is pending: no helper process survives, no relaunch fires. Tested in Task 2 (`stop_during_retry_launches_nothing`).
3. Regenerate while the previous helper is still starting: old helper killed, its late events ignored, only the new address reported. Tested in Task 2 (`regenerate_ignores_old_helper`).
4. Pumpkin killed hard by Crafty, then restarted: helper exits on stdin EOF; rewriting the helper binary must not fail with "text file busy". Tested in Task 3 (`install_helper_replaces_running_binary`).
5. Helper cannot run (missing, not executable, noexec): one clear error, no retry loop, server unaffected. Tested in Task 2 (`launch_failure_reports_once`).

---

### Task 1: Workspace wiring and pure helpers

**Files:**
- Create: `scripts/cargo.sh`
- Create: `crates/tailcraft-host/Cargo.toml`, `crates/tailcraft-host/src/lib.rs`, `crates/tailcraft-host/src/target.rs`, `crates/tailcraft-host/src/event.rs`

**Interfaces:**
- Produces: `scripts/cargo.sh <cargo args...>`; `tailcraft_host::forward_target(java: SocketAddr) -> SocketAddr`; `tailcraft_host::HelperEvent { kind: String, mode: Option<String>, address: Option<String>, code: Option<String>, message: Option<String> }` (`kind` deserialized from JSON `"type"`); `tailcraft_host::parse_event(line: &str) -> Option<HelperEvent>`.

- [ ] **Step 1: Write `scripts/cargo.sh`.** It: `set -euo pipefail`; resolves repo root; `git -C pumpkin checkout -- Cargo.toml Cargo.lock`; inserts `"../crates/tailcraft-host",` and `"../crates/tailcraft",` (the latter only if `crates/tailcraft/Cargo.toml` exists) into the `members = [` list of `pumpkin/Cargo.toml`; sources `~/.cargo/env`; sets the env from Global Constraints; writes `1000` to `/proc/self/oom_score_adj`; runs `nice -n 19 cargo --manifest-path pumpkin/Cargo.toml "$@"`; on exit (trap) restores `pumpkin/Cargo.toml` but keeps `pumpkin/Cargo.lock` untouched until the next run. Each crate's `Cargo.toml` sets `[package] workspace = "../../pumpkin"`, `edition = "2024"`, `publish = false`.
- [ ] **Step 2: Write failing tests** in `target.rs` and `event.rs`:
  - `forward_target("0.0.0.0:25565") == "127.0.0.1:25565"`, `"[::]:25570" -> "127.0.0.1:25570"`, `"127.0.0.1:25565"` unchanged, `"[::1]:25565"` unchanged, `"192.0.2.10:25565"` unchanged.
  - `parse_event(r#"{"type":"ready","mode":"host","address":"tcABC"}"#)` gives kind `ready`, address `Some("tcABC")`; error line gives code and message; `"not json"` and `""` give `None`; unknown extra fields are ignored.
- [ ] **Step 3: Run** `scripts/cargo.sh test -p tailcraft-host`. Expected: compile errors / FAIL.
- [ ] **Step 4: Implement** `forward_target` and `parse_event` (serde_json, `#[serde(rename = "type")]`).
- [ ] **Step 5: Run** `scripts/cargo.sh test -p tailcraft-host` → all pass; `git -C pumpkin status --short` shows only `Cargo.lock` modified (or nothing).
- [ ] **Step 6: Commit** "Add tailcraft-host crate with forward target and helper event parsing".

### Task 2: Helper supervisor

**Files:**
- Create: `crates/tailcraft-host/src/supervisor.rs`
- Create: `crates/tailcraft-host/tests/supervisor.rs` (fake helpers as shell scripts written to a temp dir), `crates/tailcraft-host/tests/real_helper.rs`

**Interfaces:**
- Consumes: `parse_event`, `HelperEvent` (Task 1).
- Produces:
  - `pub struct HostConfig { pub helper: PathBuf, pub target: SocketAddr, pub key_file: PathBuf, pub address_file: PathBuf }`
  - `pub enum Notice { Ready(String), Retrying { reason: String, delay: Duration }, LaunchFailed(String) }`
  - `pub struct Host` with `Host::start(config: HostConfig, notify: Box<dyn Fn(Notice) + Send + Sync>) -> Host`, `fn address(&self) -> Option<String>`, `fn regenerate(&self) -> std::io::Result<()>` (deletes key file, restarts with fresh backoff), `fn stop(&self)` (idempotent; also called from `Drop`).
  - `pub fn next_delay(current: Duration) -> Duration`.

Behavior: launches `helper host --target <ip:port> --key-file <key_file>` with piped stdin/stdout, stderr inherited; one reader thread per process parses stdout lines. A generation counter guards every event and timer: anything from a replaced helper is ignored. `ready` → store address, write `address_file` (address + `\n`), reset backoff, `Notice::Ready`. `error` event, EOF before/after ready, or no `ready` within 45 s → kill that helper, clear address, `Notice::Retrying { reason: "<code>: <message>" or "helper exited", delay }`, schedule relaunch after `delay` on a timer thread. `Command::spawn` error → `Notice::LaunchFailed(msg)` and no retry. Stopping a helper = drop stdin, wait up to 3 s, then `kill` + `wait` (no zombies). The 45 s / 5 s / 300 s values are fields with those defaults; tests may shorten them via a `#[doc(hidden)] pub fn start_with_timings(...)`.

- [ ] **Step 1: Write failing tests** in `tests/supervisor.rs` with fake helper scripts (`#!/bin/sh` that `echo` JSON lines then `cat >/dev/null` to wait for stdin EOF, or exit):
  - `ready_sets_address_and_file`: fake prints ready `tcFAKE`; within 2 s `notice == Ready("tcFAKE")`, `address() == Some("tcFAKE")`, address file reads `"tcFAKE\n"`; the fake received args `host --target 127.0.0.1:25570 --key-file <key>` (fake writes `$@` to a file).
  - `retries_after_error_event`: fake prints ready then error `{"type":"error","code":"derp_unreachable","message":"x"}`; expect `Retrying { reason: "derp_unreachable: x", .. }`, `address() == None`, then a second `Ready` (count launches via a counter file) with shortened timings.
  - `startup_timeout_retries`: fake prints nothing; with startup timeout 200 ms expect `Retrying`.
  - `stop_during_retry_launches_nothing`: fake exits immediately; call `stop()` right after the first `Retrying`; wait past the delay; launch counter stays 1; no fake process left (`pgrep -f <fake path>` empty).
  - `regenerate_ignores_old_helper`: first fake run sleeps 1 s then prints ready `tcOLD`; call `regenerate()` before that; second run prints `tcNEW` at once; only `Ready("tcNEW")` is ever notified; key file deleted before the second launch (create it beforehand).
  - `launch_failure_reports_once`: helper path does not exist; exactly one `LaunchFailed`, no `Retrying` within 1 s.
  - `next_delay`: 5 s → 10 s, 160 s → 300 s, 300 s → 300 s.
- [ ] **Step 2: Run** `scripts/cargo.sh test -p tailcraft-host` → FAIL.
- [ ] **Step 3: Implement `supervisor.rs`** per the behavior above.
- [ ] **Step 4: Run** `scripts/cargo.sh test -p tailcraft-host` → all pass, three runs in a row (catch timing flakes).
- [ ] **Step 5: Real-helper test** `tests/real_helper.rs`, `#[ignore]`, reads `TAILCRAFT_HELPER` env: start with a temp key file and target `127.0.0.1:25570`; `Ready` within 45 s and address starts with `"tc"`; stop; start again with the same key → same address; `regenerate()` → different address; key file never contains the address and the address file never contains key material (file is exactly one line starting `tc`). Build the helper with `CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o target/helper/tailcraft-helper ./cmd/tailcraft-helper` (in `helper/`, `PATH=$PATH:/usr/local/go/bin`). Run `TAILCRAFT_HELPER=$PWD/target/helper/tailcraft-helper scripts/cargo.sh test -p tailcraft-host -- --ignored` → pass.
- [ ] **Step 6: Commit** "Add helper supervisor with retry, regenerate and stop".

### Task 3: Pumpkin plugin and build script

**Files:**
- Create: `crates/tailcraft/Cargo.toml` (`crate-type = ["cdylib"]`; deps: `pumpkin = { package = "pumpkin-core", path = "../../pumpkin/crates/pumpkin-core" }`, `pumpkin-util`, `pumpkin-api-macros` by path, `tokio` with the same features the macro needs (`rt-multi-thread`), `tailcraft-host` by path; `description` and `authors = ["RefinedChicken"]` set, since the macro reads them), `crates/tailcraft/build.rs`, `crates/tailcraft/src/lib.rs`, `crates/tailcraft/src/commands.rs`
- Create: `crates/tailcraft-host/src/install.rs` (kept out of the plugin crate so its test does not compile Pumpkin)
- Create: `scripts/build.sh`

**Interfaces:**
- Consumes: `Host`, `HostConfig`, `Notice`, `forward_target` (Tasks 1–2).
- Produces: `tailcraft_host::install_helper(dir: &Path, bytes: &[u8]) -> io::Result<PathBuf>` (writes `tailcraft-helper.tmp`, sets mode 0755, renames to `tailcraft-helper`, returns that path); `scripts/build.sh` → `dist/pumpkin`, `dist/libtailcraft.so`.

- [ ] **Step 1: Failing test** in `install.rs`: `install_helper_replaces_running_binary`: install a script that `sleep 5`s, start it, install different bytes over it while it runs → `Ok`, file has the new bytes, mode `0o755`. Run `scripts/cargo.sh test -p tailcraft-host` → FAIL; implement; → PASS.
- [ ] **Step 2: `build.rs`**: `cargo:rerun-if-env-changed=TAILCRAFT_HELPER_BIN` and `rerun-if-changed=<that path>`; panic with "build with scripts/build.sh" if unset. `lib.rs` embeds `include_bytes!(env!("TAILCRAFT_HELPER_BIN"))`.
- [ ] **Step 3: `lib.rs`** with `#[plugin_method]` `on_load` / `on_unload` and `#[plugin_impl] pub struct Tailcraft { host: Mutex<Option<Arc<Host>>> }` (follow the macro's expectations at `eda6944`: `Tailcraft::new()`, imports from `pumpkin::plugin`). `on_load`: `context.init_log()`; data dir = `context.get_data_folder()`; `install_helper`; target = `forward_target(context.server.advanced_config.networking.java.address)`; start `Host`; register permission `tailcraft:command.tailcraft` (`Op(PermissionLvl::Four)`, description "Show or regenerate the Tailcraft address") and the command; return `Ok(())` even if the helper fails (log instead). `on_unload`: `host.stop()`. Notice → log:
  - `Ready(addr)`: banner, one `context.log` line each:
    ```
    ================================================================
    Tailcraft is ready. Players with the Tailcraft mod can join by pasting this
    address into Add Server or Direct Connect:
    <addr>
    Anyone with this address can reach the server; whitelist and online-mode still
    apply. It is also saved in plugins/data/tailcraft/address.txt. Make a new one with
    /tailcraft regenerate.
    ================================================================
    ```
  - `Retrying`: `Tailcraft lost its connection (<reason>). Retrying in <n> seconds. The server is still reachable on its normal port.`
  - `LaunchFailed`: `Tailcraft could not start its network helper: <msg>. The server is still reachable on its normal port.`
- [ ] **Step 4: `commands.rs`**: `command("tailcraft", "Show or regenerate the Tailcraft address")` with `literal("address")` and `literal("regenerate")`, registered via `context.register_command(node, "command.tailcraft")`. `address` → feedback the address (click-to-copy if `TextComponent` supports a copy-to-clipboard click event, else plain), or `Tailcraft is not connected yet.` `regenerate` → `host.regenerate()`, feedback `Making a new Tailcraft address. The old address no longer works. The new one will be printed in the console; run /tailcraft address in a few seconds.` (`broadcast_to_ops = true`), or the io error.
- [ ] **Step 5: `scripts/build.sh`**: builds the helper (Task 2 Step 5 command) into `target/helper/`; exports `TAILCRAFT_HELPER_BIN`; `scripts/cargo.sh build --release -p pumpkin -p tailcraft`; copies `target/release/pumpkin` and `target/release/libtailcraft.so` to `dist/`; prints `sha256sum dist/*`. If the link is OOM-killed, rerun with `CARGO_PROFILE_RELEASE_LTO=thin` exported (applies to both outputs) and record that in the README.
- [ ] **Step 6: Verify** `scripts/build.sh` succeeds; `nm -D --defined-only dist/libtailcraft.so | grep -E ' (PUMPKIN_API_VERSION|METADATA|plugin)$'` shows all three.
- [ ] **Step 7: Commit** "Add Pumpkin plugin, embedded helper and build script".

### Task 4: End-to-end on a throwaway server

**Files:**
- Create: `scripts/testserver.sh` (makes `testserver/` with `dist/pumpkin`, `plugins/libtailcraft.so`, `eula.txt`, and after first boot sets `[networking.java] address = "0.0.0.0:25570"`, disables bedrock, `online_mode` left default; runs the server with stdin from a FIFO `testserver/console` so commands can be sent)
- Create: `scripts/tunnel-ping.sh <address>` (runs `target/helper/tailcraft-helper join --address <addr>` with stdin held open, reads the `ready` loopback port, sends a status handshake with `printf` + `nc`, prints the JSON status, exits 0 if it contains `"version"`)

- [ ] **Step 1:** Start the test server; log shows the banner with a `tc...` address within 45 s; `plugins/data/tailcraft/{server.key,address.txt,tailcraft-helper}` exist; the Crafty server on 25565 is untouched.
- [ ] **Step 2:** `scripts/tunnel-ping.sh "$(cat testserver/plugins/data/tailcraft/address.txt)"` → status JSON with Pumpkin's MOTD.
- [ ] **Step 3:** `echo "tailcraft address" > testserver/console` → address printed; restart the server → same address; `tailcraft regenerate` → new banner, old address fails `tunnel-ping.sh`, new one passes.
- [ ] **Step 4:** Stop the server with `stop`; `pgrep -f tailcraft-helper` is empty. Start it and `kill -9` the server; within 5 s `pgrep -f tailcraft-helper` is empty (stdin EOF).
- [ ] **Step 5:** Ask the owner to join `testserver`'s address with the Tailcraft 26.3 client and run `/tailcraft address` as an op.
- [ ] **Step 6: Commit** "Add test server and tunnel ping scripts".

### Task 5: README and deploy

**Files:**
- Modify: `README.md` (what it is; build: `git submodule update --init && scripts/build.sh`; deploy into Crafty: stop server, copy `dist/pumpkin` over the server's Pumpkin binary, copy `dist/libtailcraft.so` to `plugins/`, `chown crafty:crafty`, start; updating Pumpkin: move the submodule to the new release commit, rebuild, redeploy both files; the address and its secrecy; the key lives in `plugins/data/tailcraft/server.key`)

- [ ] **Step 1:** Write README sections above.
- [ ] **Step 2:** Commit "Document build, deploy and Pumpkin updates" and push.
- [ ] **Step 3:** Deploy into Crafty ONLY after the owner says so (back up the existing `pumpkin-X64-v3-Linux` as `pumpkin-X64-v3-Linux.orig` first).
