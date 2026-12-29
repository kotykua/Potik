<p align="center">
  <img src="packaging/io.github.kotykua.Potik.png" alt="Potik logo" width="140"/>
</p>

<h1 align="center">Potik · Flow</h1>

<p align="center">
  <b>A fast and tidy download manager for Linux</b><br/>
  GTK 4.10+ / libadwaita · Rust · aria2 engine
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache%202.0-blue?style=flat-square" alt="Apache 2.0 License"/></a>
  <img src="https://img.shields.io/badge/Rust-1.92%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust"/>
  <img src="https://img.shields.io/badge/GTK-4.10%2B-4a86cf?style=flat-square&logo=gtk&logoColor=white" alt="GTK 4.10+"/>
  <img src="https://img.shields.io/badge/libadwaita-1.5%2B-3584e4?style=flat-square&logo=gnome&logoColor=white" alt="libadwaita"/>
  <img src="https://img.shields.io/badge/platform-Linux-fcc624?style=flat-square&logo=linux&logoColor=black" alt="Linux"/>
  <a href="https://github.com/kotykua/Potik/issues"><img src="https://img.shields.io/badge/PRs-welcome-brightgreen?style=flat-square" alt="PRs welcome"/></a>
  <a href="https://sonarcloud.io/summary/new_code?id=kotykua_Potik"><img src="https://sonarcloud.io/api/project_badges/measure?project=kotykua_Potik&metric=sqale_rating" alt="Maintainability Rating"/></a>
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#installation">Installation</a> ·
  <a href="#usage">Usage</a> ·
  <a href="#how-it-works">How It Works</a> ·
  <a href="#security">Security</a> ·
  <a href="#license">License</a>
</p>

---

**Potik** (Ukrainian for *"Flow"*) is a lightweight graphical download manager featuring a native GTK 4 / libadwaita interface and the [aria2](https://aria2.github.io/) engine. Multi-connection downloads, mirror support, resuming, SHA-256 and GPG signature verification — all within a clean, adaptive window. The user interface is entirely in Ukrainian.

> Application ID: `io.github.kotykua.Potik`

<!-- When a screenshot is ready, add it here:
<p align="center"><img src="packaging/screenshot.png" alt="Potik screenshot" width="820"/></p>
-->

## Features

**Downloads**
- ⚡ Up to **32 connections** per file (up to 16 per server) — segmented downloading via aria2.
- 🪞 **Mirrors** for the same file: additional URLs accelerate downloads beyond a single server's limit.
- ⏸️ Pause, resume, and retry; up to **3 active tasks** simultaneously, with the rest queued.
- 🐢 Speed limit per task (KiB/s, `0` for unlimited).
- ♻️ **Resume existing partial files** with integrity verification before starting.

**Network**
- 🔐 HTTP Basic authentication in dedicated fields — credentials are not embedded in the URL.
- 🎭 Custom `User-Agent` and `Referer` for each download.
- 🧭 Automatic link probing before adding: checks `Range` support (resumability) and warns if the target resembles an HTML page rather than a direct file.
- 📡 "Waiting for connection" state when the network drops — preventing false speeds and progress spikes.

**File Integrity**
- #️⃣ **SHA-256** verification upon download completion.
- ✍️ Detached **GPG/PGP** signature verification with key fingerprint display. Keys are searched only in the local keyring — no automatic network fetching.

**Reliability**
- 💾 The queue survives application restarts: metadata and the aria2 session are saved atomically.
- 🧷 Chunk map checkpoints (`.aria2`) every ~2 seconds with `fsync` — ensuring downloads do not start from scratch even after a crash.
- 🧩 Automatic recovery of tasks that aria2 had already saved prior to the application's state.

**Interface**
- 🎨 Native GTK 4 + libadwaita, with adaptive layouts for narrow windows.
- 🗂️ Filters with counters: *All · Active · Queued · Completed · Errors*.
- ⌨️ <kbd>Ctrl</kbd>+<kbd>N</kbd> for a new download; paste URLs from the clipboard with a single click.
- 📂 Open the finished file or reveal it in the file manager directly from the list.

## Installation

### Dependencies

Runtime requires the `aria2c` command (`aria2` package), and `gpg` for signature verification (optional). For building: Rust **1.92+**, GTK **4.10+**, and up-to-date GTK 4 / libadwaita packages from your distribution.

**Arch Linux / Manjaro**
```bash
sudo pacman -S --needed aria2 gtk4 libadwaita glib2-devel rust
sudo pacman -S --needed gnupg        # optional, for GPG/PGP signatures
```

**Fedora**
```bash
sudo dnf install aria2 gtk4-devel libadwaita-devel glib2-devel cargo
sudo dnf install gnupg2              # optional
```

**Debian / Ubuntu**
```bash
sudo apt install aria2 libgtk-4-dev libadwaita-1-dev libglib2.0-dev-bin cargo
sudo apt install gnupg               # optional
```

> 💡 Potik uses newer GTK/libadwaita APIs, so packages on LTS distributions may be outdated. Rolling release or newer distributions (Arch, Fedora, etc.) are recommended.

### Building from Source

```bash
git clone https://github.com/kotykua/Potik.git
cd Potik
cargo build --release
cargo run --release
```

The compiled binary will be located in `target/release/`.

## Usage

1. Click **"Add URL"** (or press <kbd>Ctrl</kbd>+<kbd>N</kbd>) and paste the link. Potik will immediately check if the server supports resuming and warn about indirect links.
2. If needed, specify the filename, destination folder, number of connections, and speed limit.
3. Expand **"Connection Options"** to add mirrors, `User-Agent`, `Referer`, or HTTP authentication credentials.
4. Expand **"File Verification"** to provide a SHA-256 hash or a `.sig`/`.asc` signature file.
5. Have a partial file? Enable **"Resume existing file"** and provide its exact name — Potik will verify it and continue from where it left off.
6. Manage tasks from the list: pause, resume, retry, or open the file/folder.

Default download folder, connection count, speed limits, default `User-Agent`, and the default “start immediately” / “auto-resume” behaviour can be configured in **Settings**.

## How It Works

The interface never blocks: all network and disk operations occur in a worker thread, while the UI communicates with it via message channels.

```text
┌────────────────┐   mpsc    ┌────────────────┐  JSON-RPC  ┌────────────────┐
│       UI       │ ◄───────► │     engine     │ ◄────────► │     aria2c     │
│ GTK4/libadwaita│           │ (worker thread)│            │   127.0.0.1    │
└────────────────┘           └───────┬────────┘            └────────────────┘
                                     │
                    ┌────────────────┼────────────────┐
                    ▼                ▼                ▼
             downloads.json    checkpoints/     SHA-256 · GPG
             queue.session     (every ~2 s)    (background thread)
```

| Module | Purpose |
|---|---|
| `src/aria.rs` | Spawns and manages `aria2c`, JSON-RPC client |
| `src/engine.rs` | Download queue, task lifecycle, state synchronization |
| `src/checkpoint.rs` | Atomic writes, `.aria2` checkpoints, `fsync` |
| `src/probe.rs` | Link probing: `Range` support, content type, HTTP parameters |
| `src/verification.rs` | SHA-256 (ring) and GPG signature verification |
| `src/process.rs` | Anonymous files (memfd), child process termination, random values |
| `src/settings.rs` | Application settings |
| `src/ui.rs`, `src/ui/dialogs.rs` | GTK 4 / libadwaita UI and dialogs |

**Data Storage Locations**

| Path | Contents |
|---|---|
| `~/.local/share/potik/downloads.json` | Queue and task metadata |
| `~/.local/share/potik/queue.session` | aria2 session (sanitized of credentials) |
| `~/.local/share/potik/checkpoints/` | Copies of `.aria2` checkpoint files |
| `~/.config/potik/settings.json` | Application settings |

## Security

Potik is designed to prevent secrets from leaking into `ps` output or onto disk:

- 🔒 The aria2 RPC server listens **only on `127.0.0.1`** on a random port with a random token.
- 🎫 The token is passed via an anonymous memory file (`memfd`) — not in process arguments.
- 🧠 Login and password exist only in RAM; the "raw" session containing secrets resides in tmpfs (`/dev/shm`), and only a sanitized version is written to disk.
- 🗄️ State files are created with `0600` permissions, directories with `0700`; writes are atomic and followed by `fsync`.
- 👶 `aria2c` automatically terminates alongside the application (`PR_SET_PDEATHSIG`) — no orphaned processes.
- 🚫 HTTP/HTTPS only: torrents, metalink, and DHT are disabled.
- 1️⃣ Single instance per queue enforced via `instance.lock` file locking.

## Contributing

[Issues](https://github.com/kotykua/Potik/issues) and pull requests are welcome!
Before submitting, please check your code:

```bash
cargo fmt --all
cargo clippy --all-targets
```

## License

Distributed under the terms of the **Apache License, Version 2.0** — see the [LICENSE](LICENSE) file or the [license text](https://www.apache.org/licenses/LICENSE-2.0).

---

<p align="center">
  <sub>Created with ❤️ in Rust · <a href="https://github.com/kotykua/Potik">github.com/kotykua/Potik</a></sub>
</p>