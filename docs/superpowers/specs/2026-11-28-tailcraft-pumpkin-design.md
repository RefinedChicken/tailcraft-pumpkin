# Tailcraft for Pumpkin: design

Date: 2026-11-28
Repo: `RefinedChicken/tailcraft-pumpkin` (private), worked on at
`root@192.0.2.10:~/tailcraft-pumpkin` (the Crafty Controller LXC)

## Intent

Tailcraft (`RefinedChicken/tailcraft`) is a Fabric mod that lets players join a
Minecraft server through a permanent Tailcat `tc...` address, with no port
forwarding. Its server side was Java (Fabric). The owner now runs
[Pumpkin](https://github.com/Pumpkin-MC/Pumpkin), a Minecraft server rewritten
in Rust, under Crafty Controller. This project gives that Pumpkin server the
same permanent Tailcraft address, so players with the existing Tailcraft client
mod (the Minecraft 26.3 jar) can paste it into Add Server / Direct Connect and
join.

Audience: the owner's own server. Anyone else who wants it is expected to
build it themselves. Pumpkin updates on Crafty are manual anyway, so a plugin
that must be rebuilt per Pumpkin version is acceptable. The owner asked for the
easiest working option.

## Goals

1. A native Pumpkin plugin, `libtailcraft.so`, that on server start:
   - starts the Tailcraft Go helper in host mode, forwarding Tailcat virtual
     port 25565 to the server's Java port;
   - keeps a persistent identity so the address survives restarts;
   - prints the address in a clear console banner and writes it to a file.
2. Same behavior as the Fabric server side:
   - `/tailcraft address`: print the address again.
   - `/tailcraft regenerate`: delete the key, start a new helper, print the
     new address, warn that the old one stops working.
   - Both commands: op level 4 or the console.
   - If the helper fails (DERP unreachable etc.), retry with backoff from 5 s,
     doubling, capped at 5 min. The server keeps running on its normal port.
   - The helper stops when the plugin unloads / the server stops.
3. Zero changes to the Tailcraft client mod. Wire compatibility comes from
   running the very same Go helper (same Tailcat version, same virtual port
   25565, same `tc...` address format).
4. One script that builds the Pumpkin server binary and the plugin together
   from source, so they always match.

## Non-goals

- Bedrock players (Pumpkin also serves Bedrock on 19132; Tailcraft is Java only).
- A WASM Pumpkin plugin, or a Rust reimplementation of Tailcat.
- Plugin signing, a plugin marketplace listing, prebuilt release artifacts.
- Singleplayer / LAN features (client-only, unchanged).
- A config file or on/off switch: removing the plugin file disables it.
- Platforms other than Linux x86_64.
- Changes to the client mod.

## Anti-goals

- Anything that can take down or block the normal Java port.
- An address that changes on restart without an admin asking.
- The private key anywhere but its key file (not in logs, not in the address
  file).
- A plugin that silently loads into a Pumpkin binary it wasn't built with.

## Constraints and facts found

- **Pumpkin plugins (v0.2.2, commit `eda6944`)** come in two kinds:
  - WASM components (the main API). Sandboxed; cannot start processes. Go
    cannot target WASI with sockets, so the Go helper cannot run there.
  - Native libraries loaded with `libloading` (`#[plugin_impl]`, exported
    symbols `PUMPKIN_API_VERSION`, `METADATA`, `plugin`). The plugin gets
    `Arc<Context>` and Rust trait objects, so there is no stable ABI: the
    plugin and the server must come from the same source, dependency
    versions, feature set, compiler and flags. The only runtime check is a
    `u32` API version, which does not catch a mismatch.
  - Native `Context` offers `get_data_folder`, `register_command`, `log`,
    and server access, which is all this plugin needs. (Verify exact
    signatures at `eda6944` during planning.)
- **The LXC**: Ubuntu 24.04, x86_64, 2 cores, 4 GB RAM + 2 GB swap. Crafty 4
  runs natively as user `crafty` (systemd `crafty.service`). The Pumpkin
  server is at
  `<crafty>/servers/<server-id>/`,
  running the official release binary `pumpkin-X64-v3-Linux`
  (release `0.2.2+26.3-26.60`, commit `eda6944`, built with rustc 1.99.1,
  `-C target-cpu=x86-64-v3`). Java listens on `0.0.0.0:25565`
  (`pumpkin.toml` `[networking.java] address`). `[plugins] enabled = true`,
  `allow_unsigned = true`.
- **Release profile** is fat LTO with `codegen-units = 1`. The final link may
  not fit in 4 GB RAM. The owner can raise the RAM on request.
- **The Go helper** (from `RefinedChicken/tailcraft`, `helper/`): one static
  binary; `host --target <ip:port> [--key-file <path>]`; prints one JSON
  event per line on stdout (`ready` with `address`, `error` with `code` and
  `message`, `stopped`); exits when stdin closes. With `--key-file` it creates
  the identity on first use and reuses it after. Logs go to stderr.
- **The address is semi-secret**: it contains the WireGuard pre-shared key, so
  anyone holding it can reach the server's Java port through the tunnel.
  Minecraft auth (online mode) still applies. Joining players appear to
  Pumpkin as `127.0.0.1`.

## Approaches considered

1. **Native plugin + Go helper as a child process, Pumpkin built from source
   alongside it.** (Chosen.) Reuses the proven helper unchanged, starts and
   stops with the server under Crafty, and building plugin + server in one
   Cargo invocation removes the ABI-mismatch risk. Cost: a long first build
   on 2 cores, and replacing Crafty's downloaded binary with our own build.
2. **Native plugin built against the official release binary** (same commit,
   rustc 1.99.1, target-cpu). Keeps the official binary, but feature
   unification and dependency resolution can still differ from the release
   build, and any mismatch shows up as a crash or memory corruption in the
   live server. Rejected: same compile cost, worse failure mode.
3. **Helper as a standalone sidecar (systemd), no plugin.** Least code, but
   Crafty doesn't manage it, and there's no banner or `/tailcraft` command.
   Rejected.
4. **WASM plugin** (cannot spawn the helper; would still need a sidecar) and
   **Rust rewrite of Tailcat on `tailscale-rs`** (experimental library, weeks
   of work, must stay wire-compatible). Rejected.

The owner picked "the easiest option"; approach 1 was proposed and approved.

## Decided

- Work happens on the LXC, as root, in `~/tailcraft-pumpkin`, pushed to the
  private GitHub repo with a repo-scoped deploy key.
- Toolchains on the LXC: rustup with Rust 1.99.1 (matches the release; any
  version works as long as plugin and server share it), Go 1.27.4.
- Pumpkin is pinned to commit `eda6944` (release `0.2.2+26.3-26.60`).
- The Go helper is copied from `RefinedChicken/tailcraft` `helper/` unchanged
  (with its BSD-3-Clause license), at tag `v0.6.1` (`afd2ee3`), the release
  the owner's client jars come from. Tailcat is pinned there to
  `v0.7.1-0.20261105151022-e00cdde6ff78`; the copy keeps that pin so server
  and client speak the same Tailcat version.
- Access (already set up): Claude reaches the LXC as `root` over SSH with a
  public key. A repo-scoped read-write deploy key
  (`~/.ssh/<deploy-key>`, SSH host alias
  `<ssh-alias>`) pushes to the private repo. The helper source
  was copied in from the public `RefinedChicken/tailcraft`, so no other
  GitHub access is needed. Toolchains are installed (rustc 1.99.1,
  go 1.27.4, cmake, pkg-config).
- *Claude's call:* the LXC also runs the live Crafty server, so builds run
  with `nice` and a raised OOM score (`oom_score_adj`), so that if memory
  runs out the kernel kills the build, not the live server.
- The helper binary is embedded in the plugin and written out to the plugin
  data folder at load, then made executable, so deploying is two files: the
  Pumpkin binary and `libtailcraft.so`.
- Key file: `<plugin data folder>/server.key`. Address file:
  `<plugin data folder>/address.txt`, rewritten whenever the helper reports
  ready; informational only.
- Forward target: `127.0.0.1:<java port>` when the configured Java address is
  unspecified (`0.0.0.0`/`::`) or loopback; otherwise the configured IP and
  port.
- Testing: a throwaway Pumpkin instance on port 25570 outside Crafty, then a
  headless tunnel ping from the owner's Mac (`tailcraft-helper join` + a
  status handshake), then a real join with the 26.3 client.
- Deployment into Crafty only when the owner says so: replace
  `pumpkin-X64-v3-Linux` in the server folder with our build and put
  `libtailcraft.so` in its `plugins/`.

## Left to the builder

- How the plugin crate joins Pumpkin's Cargo workspace so that the server and
  plugin are built in one `cargo build` (one lock file, one feature
  resolution), without forking Pumpkin. A pinned git submodule plus a small,
  scripted edit at build time is the expected shape.
- How the build script passes the helper binary to the plugin (for example an
  env var read by `include_bytes!`).
- Whether the release build needs thinner LTO to fit in RAM; if so, apply the
  same profile to both the server and the plugin (they are one invocation).
- Whether to keep `-C target-cpu=x86-64-v3` (the LXC's CPU supports v3 and
  v4, so v3 is safe and matches the binary Crafty runs now).
- Helper process supervision details (reading stdout events on a thread or
  tokio task, ignoring events from replaced helpers, stopping by closing
  stdin, then killing after a short timeout).
- Commands: how Pumpkin's command tree and permission levels map to "op 4 or
  console".
