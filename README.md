<p align="center">
  <img src="src-tauri/icons/icon.png" width="128" alt="SmolVM Desktop" />
</p>

<h1 align="center">SmolVM Desktop</h1>

<p align="center">
  A graphical front-end for <a href="https://github.com/smol-machines/smolvm">smolvm</a>, the local Linux VM tool.<br/>
  Release <strong>1.45.13+1</strong> — tracks the smolvm version it targets, plus this project's own build number (`+N`, bumped every release). Revised by: 北京老李.
</p>

---

<p align="center">
  <img src="docs/screenshots/machines.png" alt="SmolVM Desktop showing the Machines list" />
</p>

Create and run machines through a form instead of `smolvm machine create --image ... --cpus ...`. Browse files inside a running VM, watch CPU and memory, edit registries, build and install packs, and persist restart and health policies — all without leaving the window.

### What's inside

- **Machines** — start, stop, create, delete, and inspect persistent VMs, or fire off a one-shot `run -d`. The list shows the full 1.45 state set (`running`, `stopped`, `starting`, `created`, `paused`, `pausing`, `failed`, `frozen`, `exited`, `unreachable`) plus labels, `state_reason` and `last_exit`.
- **Edit while running** — smolvm 1.45 lets labels, environment variables, TCP port mappings and egress policy change on a running machine; the edit dialog enables exactly those and asks for a stop for the rest.
- **Files** — inspect the guest filesystem of any running machine.
- **Exec** — run shell commands inside a VM and stream output back live.
- **Logs** — the machine's workload output (`workload.log`), readable even while stopped.
- **Images** — cached images per machine (`machine images --json`: images + storage usage) with dry-run pruning.
- **Packs** — list cached registry artifacts and local packs (launcher stub + `.smolmachine` sidecar, sidecar, single-file, checkpoint), build with the full `pack create` option set, run/inspect (`--info`), push/pull/inspect registry refs, and prune with `--keep` / `--all` / `--artifact`.
- **Volumes** — shared folders grouped by `HOST:GUEST` with `ro` / `rw` / `staged` modes.
- **Stats** — per-machine and host CPU / memory, with a small dashboard.
- **Settings** — registry config, smolvm binary override, polling interval, destructive-action confirmations.
- **Restart & health policies** — authored at create time, persisted via generated Smolfiles, enforced by `smolvm machine monitor` (numeric second-based overrides in the Monitor tab).
- **Secrets** — host-resolved `--secret-env` / `--secret-file` / `--secret-keychain` refs, never stored on the machine record.

### Requirements

- **[smolvm](https://github.com/smol-machines/smolvm) installed and on `PATH`.** This app shells out to it for every operation. If it isn't found, the Settings page lets you point at a specific binary.

  ```bash
  brew install smol-machines/tap/smolvm            # macOS (Homebrew)
  curl -sSL https://smolmachines.com/install.sh | bash   # macOS + Linux
  ```

  Windows: unzip the `windows-x86_64` [smolvm release](https://github.com/smol-machines/smolvm/releases) and put `smolvm.exe` on `PATH` (needs the [Windows Hypervisor Platform](https://learn.microsoft.com/en-us/virtualization/api/)). Verify with `smolvm --version`.
- **Hypervisor access:** Linux needs KVM (`/dev/kvm`, user in the `kvm` group), macOS needs macOS 11+, Windows needs the Windows Hypervisor Platform enabled.
- **App runtime:** macOS 11+, Linux (glibc-based, with WebKit2GTK 4.1), or Windows 10+ with [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) installed.

## Install

### Option A — download a prebuilt installer (recommended)

Every tag `v*` builds installers for Linux, macOS and Windows via GitHub
Actions. Grab one from the
[Releases page](https://github.com/43622283/smolvm-desktop/releases)
(the version is `<smolvm version>+<build>`, e.g. `v1.45.13+1`; the build number increments on every release):

| Platform | Asset | Install |
| --- | --- | --- |
| Windows | `…_x64-setup.exe` or `…_x64_en-US.msi` | Run it (WebView2 is usually preinstalled; if not, install [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)) |
| macOS | `…_aarch64.dmg` / `…_x64.dmg` when attached to the release¹ | Drag to Applications. The build is **unsigned** — see Gatekeeper below. If no dmg is attached, build from source (Option B) |
| Debian / Ubuntu | `…_amd64.deb` | `sudo apt install ./smolvm-desktop_*.deb` |
| Fedora / RHEL | `…_x86_64.rpm` | `sudo rpm -i smolvm-desktop-*.rpm` |
| any Linux | `…_amd64.AppImage` | `chmod +x SmolVM-Desktop_*.AppImage && ./SmolVM-Desktop_*.AppImage` |

> **First:** install [smolvm](https://github.com/smol-machines/smolvm) itself and
> check `smolvm --version` works in a terminal. smolvm-desktop drives that CLI
> for every operation; it does not bundle a VM engine.

¹ macOS runners are frequently unavailable on this account, so the macOS
jobs are `continue-on-error` and the release still publishes the Linux and
Windows assets. Watch the [Actions page](https://github.com/43622283/smolvm-desktop/actions)
if you need a dmg.

**Linux one-liner** — downloads the AppImage, wires up the menu entry and
starts it (no root needed; if a system package is missing it asks for your
sudo password **once**, then saves the exact commands to
`/etc/sudoers.d/smolvm-desktop` so nothing asks again):

```bash
curl -fsSL https://raw.githubusercontent.com/43622283/smolvm-desktop/main/scripts/install-linux.sh | bash
```

Useful flags (run the script from a checkout instead of `| bash` for these):
`--deb` (install the .deb), `--build` (compile from source), `--no-sudoers`
(never persist passwordless sudo), `--no-launch` (install only),
`--help`.

The installer also drops a management script at
`~/.local/bin/smolvm-desktop-start`:

```bash
smolvm-desktop-start            # start (or bring the window up if running)
smolvm-desktop-start --status   # process, window visibility, smolvm, kvm, log
smolvm-desktop-start --show     # same as above — recovers a hidden window
smolvm-desktop-start --stop     # quit the app
smolvm-desktop-start --follow   # start and tail the app log
smolvm-desktop-start --foreground  # run in this terminal
```

### Option B — build from source

This takes about 5–10 minutes on a first build and produces a normal native
installer for your OS.

#### Prerequisites

1. **Rust** — [rustup.rs](https://rustup.rs).
2. **Bun** — `curl -fsSL https://bun.sh/install | bash` (or see [bun.sh](https://bun.sh)).
3. **Platform-specific Tauri prerequisites** — follow the [Tauri prereqs guide](https://v2.tauri.app/start/prerequisites/) for your OS. In short:
   - **macOS:** `xcode-select --install`
   - **Linux (Debian/Ubuntu):** `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`
   - **Windows:** Microsoft C++ Build Tools and WebView2.

#### Build

```bash
git clone https://github.com/43622283/smolvm-desktop.git
cd smolvm-desktop
bun install
bun run tauri build
```

The installer lands in `src-tauri/target/release/bundle/`:

| Platform | Output |
| --- | --- |
| macOS | `bundle/dmg/SmolVM Desktop_<version>_<arch>.dmg` |
| Linux | `bundle/deb/*.deb`, `bundle/appimage/*.AppImage`, `bundle/rpm/*.rpm` |
| Windows | `bundle/msi/*.msi`, `bundle/nsis/*-setup.exe` |

### macOS Gatekeeper

The macOS build is **unsigned**. On first launch, Gatekeeper will refuse to open it directly. Right-click the app in Finder, choose **Open**, then confirm. Subsequent launches work normally.

## Using smolvm-desktop

The app talks to the same smolvm installation you use from the terminal —
whatever `smolvm machine ls` shows is what appears here (same machines,
images, packs and registry config).

### 1. First launch

1. Start the app (Applications menu, or `bun run tauri dev` from source).
2. Check the **status bar** at the bottom: it shows `Engine: on` plus the
   smolvm version once the CLI responds.
3. If it says `Engine: off`, open **Settings → smolvm binary** and point it
   at your `smolvm` executable (e.g. `~/.local/bin/smolvm`), or make sure
   `smolvm` is on `PATH`, then use **Test**.
4. Optional: **Settings → Registries** to add credentials for private
   image/pull registries (`docker login`-style entries live in smolvm's own
   config, which this page edits).

### 2. Create a machine

**Machines → New machine**:

- **Mode** — *Persistent* (`smolvm machine create`, survives restarts) or
  *Ephemeral* (`smolvm machine run`, one-shot).
- **Source** — an OCI image (`alpine`, `ghcr.io/org/img`), a pack
  (`.smolmachine` stub/sidecar or a stored checkpoint directory, with an
  optional `--at` generation), or a Smolfile recipe (path or URL).
- **Basics** — name, workload command, CPUs / memory / storage / overlay,
  user.
- **Network** — `--net`, allow-listed hosts, SSH-agent forwarding; for
  ephemeral runs the image-pull proxy (`--proxy` / `--no-proxy`).
- **Mounts / Ports / Environment** — `-v HOST:GUEST[:ro|rw|staged]`,
  `-p HOST:GUEST[/udp]`, `KEY=VALUE` env, workdir, init commands.
- **Secrets** — host env var, file or keychain item injected as a guest env
  var (`--secret-env` / `--secret-file` / `--secret-keychain`); only the
  reference is stored, never the value.
- **Restart & health** — persisted into the machine record so
  `smolvm machine monitor` can enforce it.
- **Labels & runtime** — `--label KEY=VALUE` metadata plus auto-ports,
  docker socket, host proxy / host CA toggles.

Press **Create**; the machine opens on its **Logs** tab.

### 3. Work with a machine

Open a machine from the list; every machine has these tabs:

| Tab | What it does |
| --- | --- |
| **Logs** | Streams the workload's output (`workload.log`), readable even while stopped |
| **Inspect** | The raw `machine ls -v --json` record as a tree |
| **Exec** | Interactive shell / one-off commands streamed live (machine must be running) |
| **Run** | Run a command in `sh -c` and watch stdout/stderr + exit code |
| **Files** | Browse the guest filesystem (running only) |
| **Ports** | Published ports, UDP included, plus the auto-ports note |
| **Stats** | CPU / RSS sampled from the VMM process tree |
| **Monitor** | Start/stop a background `smolvm machine monitor` that enforces the restart & health policy, with per-session overrides (seconds) |

Header buttons: **Start / Stop**, **Restart**, **Edit**, **Delete**.

- While a machine is **running**, the Edit dialog allows labels, env vars,
  TCP ports and egress policy (smolvm applies them live); mounts, resources,
  workdir and GPU stay disabled until you stop it.
- **paused / frozen** machines accept label edits only — stop them first for
  anything else.

### 4. Pages

- **Images** — cached images per machine with used/total storage and a
  dry-run **Prune** preview (`machine images` / `machine prune`).
- **Packs** — *Local* lists cached registry artifacts and local packs with
  their kind (stub / sidecar / single-file / checkpoint), **Info** prints the
  manifest, **Run** executes it; *Build* drives `pack create`; *Push / Pull*
  moves artifacts to a registry and can inspect a remote ref.
- **Volumes** — every mount grouped by `HOST:GUEST` with its mode.
- **Stats** — host + per-machine CPU/memory dashboard.
- **Settings** — smolvm binary override, registries, poll interval,
  destructive-action confirmation.

### Troubleshooting

- **Launched it and nothing appears (blank window)** —
  1. On hosts whose GL/gtk stack is newer than the AppImage's bundled
     libraries, the bundled WebKit dies with `Could not create default EGL
     display: EGL_BAD_PARAMETER. Aborting...` and the window stays empty.
     `smolvm-desktop-start` detects this and automatically re-launches
     against the **host libraries** (a one-time ~263 MB extraction under
     `~/.local/share/smolvm-desktop/appimage`). Installing the **.deb** from
     the release page has the same effect by design (needs your sudo password
     once) and skips the extraction.
  2. The window may be **hidden in the tray**: closing the window only hides
     it, it does not quit. Run `smolvm-desktop-start --show` (or launch from
     the menu again — the app is single-instance and re-shows its window),
     or use the tray icon's *Open*.
  3. `smolvm-desktop-start --status` tells you exactly which of these you
     are in; the log is printed there too.
- **`Engine: off`** — smolvm isn't on `PATH`; set the binary path in
  Settings (the status bar shows the version it resolved). The app targets
  the smolvm release matching its own base version (1.45.13+1 → smolvm 1.45.13); other
  versions work but some fields may be absent.
- **Linux: machine won't start** — smolvm needs KVM: check `ls -l /dev/kvm`
  and that your user is in the `kvm` group (`sudo usermod -aG kvm $USER`,
  then re-login).
- **Pull fails** — add registry credentials under Settings → Registries, or
  set an image-pull proxy for ephemeral runs.
- **App won't open (macOS)** — the build is unsigned; right-click → **Open**
  once (see below).

## Development

```bash
bun install
bun run tauri dev
```

`bun run dev` runs the Vite frontend on its own (port 1420) if you want to iterate on the UI without launching the Tauri shell. `bun run build` type-checks and produces a production bundle.

## License

Apache License 2.0. See [LICENSE](LICENSE) for the full text.

## Links

- [smolvm](https://github.com/smol-machines/smolvm) — the CLI this app drives
- [Tauri](https://tauri.app/) — the desktop framework
