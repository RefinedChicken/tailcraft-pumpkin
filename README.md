# Tailcraft for Pumpkin

A native [Pumpkin](https://github.com/Pumpkin-MC/Pumpkin) plugin that gives a
Pumpkin server a permanent [Tailcraft](https://github.com/RefinedChicken/tailcraft)
address. Players with the Tailcraft client mod paste the address into Add Server
or Direct Connect and join, with no port forwarding. The client mod needs no
changes: the plugin runs the same Go helper the Fabric server side used.

On start the console prints:

```
================================================================
Tailcraft is ready. Players with the Tailcraft mod can join by pasting this
address into Add Server or Direct Connect:
tc...
...
================================================================
```

The address stays the same across restarts. It is also saved in
`plugins/data/tailcraft/address.txt`. Ops (level 4) and the console can run:

- `/tailcraft address`: show the address again (click to copy in game).
- `/tailcraft regenerate`: explains what regenerating does and offers a
  [Confirm] link; `/tailcraft regenerate confirm` does it. Players connected
  through Tailcraft are kicked with a message first, then the old address
  stops working and a new one is printed in the console.

**The address is semi-secret.** It contains the tunnel's pre-shared key, so
anyone who has it can reach the server's Java port. Minecraft's own online-mode
auth, whitelist and bans still apply. The identity lives in
`plugins/data/tailcraft/server.key`; keep that file private and out of backups
you share.

The helper's own network diagnostics go to `plugins/data/tailcraft/helper.log`
(fresh each server start), not the console.

If the tunnel can't connect, the plugin retries (5 s, doubling to 5 min). The
server's normal port is never affected. Bedrock players are not covered.

## Why you must build Pumpkin too

Pumpkin's native plugins have no stable ABI: a plugin only works inside the
exact Pumpkin binary it was compiled with (same source, dependencies, features,
compiler and flags). Pumpkin only checks an API version number, so a mismatch
can crash the server instead of being refused. `scripts/build.sh` therefore
builds the Pumpkin server and the plugin together, in one `cargo build`, and you
deploy both.

## Build (Linux x86_64)

Needs `git`, Rust via rustup, Go 1.27+, `build-essential`, `cmake`, `pkg-config`.

```sh
git clone --recurse-submodules git@github.com:RefinedChicken/tailcraft-pumpkin.git
cd tailcraft-pumpkin
scripts/build.sh            # about 30 min on 4 cores; the final link needs ~7.6 GB RAM
```

Outputs `dist/pumpkin` and `dist/libtailcraft.so`. If the final link runs out of
memory, run `CARGO_PROFILE_RELEASE_LTO=thin scripts/build.sh` (or give the
machine more RAM). The build runs at low priority with a high OOM score, so on a
shared machine the kernel kills the build before a live server.

`scripts/cargo.sh` is how every cargo command runs here: it adds this repo's
crates to Pumpkin's workspace for the duration of the command. On first use it
also moves the submodule's git data into `pumpkin/.git` as a real directory:
Pumpkin's `pumpkin-core/build.rs` watches `../../.git/HEAD`, which does not exist
in a normal submodule (there `pumpkin/.git` is a pointer file), and Cargo then
rebuilds all of Pumpkin on every build. Tests:

```sh
CARGO_TARGET_DIR=$PWD/target/test scripts/cargo.sh test -p tailcraft-host
TAILCRAFT_HELPER=$PWD/target/helper/tailcraft-helper \
  CARGO_TARGET_DIR=$PWD/target/test \
  scripts/cargo.sh test -p tailcraft-host --test real_helper -- --ignored
```

`scripts/testserver.sh start|cmd|stop` runs a throwaway server on port 25570,
and `scripts/tunnel-ping.sh <address>` pings a server through its address.

## Deploy into Crafty Controller

1. Stop the server in Crafty.
2. In the server's folder, keep a copy of Crafty's binary
   (`cp pumpkin-X64-v3-Linux pumpkin-X64-v3-Linux.orig`), then replace it with
   `dist/pumpkin` under the same name.
3. Copy `dist/libtailcraft.so` into the server's `plugins/` folder.
4. `chown crafty:crafty` both files.
5. Start the server and copy the address from the console.

To remove Tailcraft, delete `plugins/libtailcraft.so` (and
`plugins/data/tailcraft/` to forget the address).

## Updating Pumpkin

1. Point the submodule at the new Pumpkin release:
   `git -C pumpkin fetch --tags && git -C pumpkin checkout <release commit>`.
2. Update the Rust toolchain if the new Pumpkin needs it (`rustup update`).
3. `scripts/build.sh`, fix anything the plugin API changed, and commit the
   submodule bump.
4. Deploy BOTH new files (steps above). Never let Crafty update the Pumpkin
   binary on its own while the plugin is installed.

## Layout

- `crates/tailcraft-host`: runs and supervises the helper; no Pumpkin types.
- `crates/tailcraft`: the Pumpkin plugin (`libtailcraft.so`), with the helper
  binary embedded.
- `helper/`: the Go helper from Tailcraft v0.6.1, unchanged (BSD-3-Clause,
  see `helper/LICENSE`).
- `pumpkin/`: Pumpkin, pinned as a submodule.
- `docs/superpowers/`: design and implementation plan.
