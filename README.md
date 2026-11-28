# Tailcraft for Pumpkin

> [!WARNING]
> ALL code in this project is 100% AI generated.
> This is a hobby project, and I am not a developer of any sort!
> It is not an official product, and has had no security audit.
> The plugin runs a bundled executable on your server that may flag anti-virus!
> It replaces your Pumpkin server binary with one built by this project.
> Use at your own risk: keep servers on online-mode to avoid username spoofing,
> and don't run it anywhere the above is a dealbreaker.

Let players join your [Pumpkin](https://github.com/Pumpkin-MC/Pumpkin) server
without port forwarding. Tailcraft for Pumpkin is a server plugin that gives a
Pumpkin server a permanent Tailcraft address. Players paste it into Minecraft
and connect through [Tailcat](https://github.com/tailscale/tailcat): userspace
WireGuard, direct NAT traversal when possible, and Tailscale's DERP relays when
not.

It is the server side of [Tailcraft](https://github.com/RefinedChicken/tailcraft).
Players need the Tailcraft mod on their client (Fabric, Minecraft 26.3, the
version Pumpkin serves); nothing changes for them compared to a Fabric server
running Tailcraft.

> [!NOTE]
> This is a community project. It is not made, supported or endorsed by
> Tailscale or by the Pumpkin project.

## Running a server

Each release has two files, built together for Linux on x86-64 CPUs with AVX2
(`x86-64-v3`, the same CPUs Pumpkin's own `X64-v3` builds need; most CPUs
since about 2015):

| File | What it is |
| --- | --- |
| `pumpkin` | The Pumpkin server, built from the Pumpkin release named in the release notes. |
| `libtailcraft.so` | The Tailcraft plugin. |

**Use both files from the same release.** Pumpkin plugins like this one only
work inside the exact server binary they were built with; see
[Why the server binary comes from here](#why-the-server-binary-comes-from-here).

1. Stop the server.
2. Replace your Pumpkin server binary with `pumpkin` from the release (keep the
   old one as a backup) and make it executable.
3. Put `libtailcraft.so` in the server's `plugins/` folder.
4. Start the server. When it's ready, the console prints a Tailcraft address (a
   long string starting with `tc`). It is also saved in
   `plugins/data/tailcraft/address.txt`.
5. Send that address to your players.

The address stays the same across restarts. The server's normal port keeps
working as before, for LAN players and troubleshooting.

### Crafty Controller

In the server's folder, keep Crafty's server binary name (for example
`pumpkin-X64-v3-Linux`) but replace its contents with the release's `pumpkin`,
put `libtailcraft.so` in `plugins/`, and make both owned by the `crafty` user.
`scripts/deploy.sh` does all of this for you:

```sh
scripts/deploy.sh <release tag> <server folder> <binary name>
```

It stops nothing and starts nothing: stop the server in Crafty first, start it
again afterwards. Don't let Crafty update Pumpkin on its own while Tailcraft is
installed.

### Things to know

- **The address is like a public IP.** Anyone who has it can reach your
  server. Minecraft's own protections still apply: online-mode login,
  whitelist, bans and ops.
- **Tailcraft players show up as `127.0.0.1`**, because the helper connects to
  the server locally. IP bans don't work for them; ban by name instead.
- **`plugins/data/tailcraft/server.key` is the server's identity.** Keep it
  private. Anyone who copies it can impersonate your server. Back it up if you
  want to keep the address when you move the server.
- The helper's own network log is in `plugins/data/tailcraft/helper.log`
  (started fresh each time the server starts).
- To turn Tailcraft off, delete `plugins/libtailcraft.so`. Delete
  `plugins/data/tailcraft/` too to forget the address.
- Only Java Edition players are covered. Bedrock players connect to Pumpkin's
  Bedrock port as usual.

Commands (op level 4 or the console):

| Command | What it does |
| --- | --- |
| `/tailcraft address` | Shows the address again (click to copy in game). |
| `/tailcraft regenerate` | Explains what regenerating does, with a **[Confirm]** link. Changes nothing. |
| `/tailcraft regenerate confirm` | Disconnects everyone who joined through Tailcraft, then replaces the address. The old one stops working and players have to update their saved server. Players on the normal port stay connected. |

If the network helper loses its connection, Tailcraft logs a warning and
retries automatically (after 5 seconds, doubling up to 5 minutes). The server
keeps running either way.

## Joining a server

Players install [Tailcraft](https://github.com/RefinedChicken/tailcraft) for
Minecraft 26.3 and Fabric API, then paste the `tc...` address into **Add
Server** or **Direct Connection**. The server shows its MOTD and player count,
and they join like any other server.

## How it works

The plugin is a native Pumpkin plugin (`libtailcraft.so`). It contains
Tailcraft's Go helper (`helper/`, the same helper the Tailcraft mod uses).
When the server starts, the plugin writes the helper to
`plugins/data/tailcraft/` and runs it as a child process. The helper runs a
Tailcat server that accepts only virtual TCP port 25565 and forwards it to the
Pumpkin server's Java port. When the server stops, the helper stops too, even
if the server is killed.

The address contains the server's public keys, a WireGuard pre-shared key and
a relay region ID. The region is pinned on first start so the address never
changes.

### Why the server binary comes from here

Pumpkin loads native plugins as shared libraries and hands them its own Rust
types. Rust has no stable ABI, so a native plugin only works inside a Pumpkin
binary built from the same source, dependencies, features, compiler and flags.
Pumpkin checks only an API version number, so a mismatch can crash the server
instead of being refused. To rule that out, this project builds the Pumpkin
server and the plugin together in one `cargo build`, and each release ships
both.

## Updating Pumpkin

When Pumpkin releases a new version, a new Tailcraft for Pumpkin release is
needed (the plugin API may also have changed):

1. Move the `pumpkin` submodule to the new Pumpkin release commit.
2. Update the Rust version in `scripts/cargo.sh` if the new Pumpkin needs it.
3. Build, test, commit, and tag a release. GitHub Actions builds and publishes
   both files.
4. Deploy BOTH files from that release.

## Building

Requirements: Linux x86-64 (the build targets `x86-64-v3`; to build for older
CPUs, change `RUSTFLAGS` in `scripts/cargo.sh`), Rust via [rustup](https://rustup.rs), Go 1.27+,
`build-essential`, `cmake` and `pkg-config`. The final link of a release build
needs about 8 GB of RAM.

```sh
git clone --recurse-submodules https://github.com/RefinedChicken/tailcraft-pumpkin.git
cd tailcraft-pumpkin
scripts/build.sh            # writes dist/pumpkin and dist/libtailcraft.so
```

The first build takes about 30 minutes on 4 cores; later builds take a few
minutes. Pushing a `v*` tag makes GitHub Actions build the same two files and
attach them to a release.

Every cargo command goes through `scripts/cargo.sh`: it adds this repo's crates
to Pumpkin's Cargo workspace for the duration of the command, so the server and
the plugin share one lock file and one set of compiler flags. On first use it
also moves the submodule's git directory into `pumpkin/.git`, because
Pumpkin's `pumpkin-core/build.rs` watches `.git/HEAD`, which doesn't exist in a
normal submodule and would make every build start from scratch.

Tests:

```sh
CARGO_TARGET_DIR=$PWD/target/test scripts/cargo.sh test -p tailcraft-host
# Against the real helper and Tailcat's relays (needs internet):
TAILCRAFT_HELPER=$PWD/target/helper/tailcraft-helper \
  CARGO_TARGET_DIR=$PWD/target/test \
  scripts/cargo.sh test -p tailcraft-host --test real_helper -- --ignored
```

### Development

- `scripts/testserver.sh start <pumpkin.toml>` runs a throwaway server from
  `dist/` in `testserver/`, on port 25570, using a copy of the given config.
  `scripts/testserver.sh cmd tailcraft address` sends a console command;
  `scripts/testserver.sh stop` stops it.
- `scripts/tunnel-ping.sh <tc address>` pings a server through its Tailcraft
  address, the way the client mod does.
- `crates/tailcraft-host` runs and supervises the helper and knows nothing about
  Pumpkin; `crates/tailcraft` is the Pumpkin plugin.

## License

The Go helper in `helper/` comes from Tailcraft and Tailscale's Tailcat for
Minecraft, under the BSD-3-Clause license in `helper/LICENSE`.
