<div align="center">

# Plugbay

**A desktop control hub for Bluetooth earbuds and a smartwatch.**

[English](README.md) · [Русский](README.ru.md)

[Download](#download) · [Features](#features) · [Development](#development)

![CI](https://img.shields.io/github/actions/workflow/status/Artegonist/Plugbay/ci.yml?branch=dev1&label=CI)
![Rust](https://img.shields.io/badge/Rust-1.88%2B-orange)
![License](https://img.shields.io/github/license/Artegonist/Plugbay)

</div>

Plugbay combines a Rust device model, protocol drivers, native Bluetooth transports, and an `iced` desktop app for macOS and Linux. It currently targets HUAWEI FreeBuds 5i, CMF Buds Pro 2, and CMF Watch Pro 2.

> Plugbay is built with help from AI tools. Contributors review and edit the code. Device integrations are experimental until verified with physical hardware.

## Contents

- [Screenshots](#screenshots)
- [Features](#features)
- [Supported devices](#supported-devices)
- [Download and install](#download-and-install)
- [Emulator Mode](#emulator-mode)
- [Command line](#command-line)
- [Development](#development)
- [Architecture](#architecture)
- [License](#license)

## Screenshots

The macOS images below show the built-in emulator. Readings and device responses are synthetic.

| macOS overview | FreeBuds 5i |
| --- | --- |
| ![Plugbay overview in emulator mode on macOS](docs/screenshots/overview.webp) | ![FreeBuds 5i controls on macOS](docs/screenshots/freebuds-5i.webp) |
| CMF Watch Pro 2 | CMF Buds Pro 2 |
| ![Watch finish selector on macOS](docs/screenshots/cmf-watch-pro-2.webp) | ![CMF Buds Pro 2 controls on macOS](docs/screenshots/cmf-buds-pro-2.webp) |

Linux screenshots are captured from Snowflake 2.0 running Hyprland on Wayland:

| Linux overview | Linux Emulator Mode settings |
| --- | --- |
| ![Plugbay running on Linux](docs/screenshots/linux-overview.png) | ![Emulator Mode settings on Linux](docs/screenshots/linux-emulator-settings.png) |

## Features

- View connection and battery readings, with periodic refresh in a native session.
- Change ANC and equalizer presets on supported earbuds.
- Pair the CMF Watch Pro 2, synchronize its clock, and send a test notification.
- Browse a timestamped activity log and search devices with `Cmd+K` or `Ctrl+K`.
- Choose a light or dark palette, watch finish, and whether device animations run.
- Switch Emulator Mode on or off in Settings. The choice is saved between launches.
- Try the same device flows without a Bluetooth adapter or permissions.

## Supported devices

| Device | Transport | Controls | Validation |
| --- | --- | --- | --- |
| HUAWEI FreeBuds 5i | Bluetooth Classic RFCOMM, channel 16 | Battery, ANC, equalizer | Protocol tests and emulator; hardware validation pending |
| CMF Buds Pro 2 | Bluetooth Classic RFCOMM, SDP UUID selection (B172 family) | Battery, ANC, equalizer | Protocol tests and emulator; hardware validation pending |
| CMF Watch Pro 2 | BLE GATT, service FFF0 | Battery, clock sync, test notification | Protocol tests and emulator; hardware validation pending |
| Emulator | In-process virtual devices | Simulated readings, controls, colors, and activity | Automated tests; no adapter required |

Native discovery starts when you choose **Start scan**. Pair earbuds in the operating system first; confirm watch pairing on the watch. Native operation depends on the adapter, permissions, system Bluetooth services, and device firmware. Physical hardware has not been validated for this release.

## Download and install

Find available builds on the [GitHub Releases page](https://github.com/Artegonist/Plugbay/releases). Release workflows attach Apple Silicon macOS `.app` archives and Linux `x86_64` / `aarch64` `.tar.gz` packages, plus `SHA256SUMS.txt`. Draft releases are not published as stable downloads.

### macOS · Apple Silicon

Open the `.dmg` and copy `Plugbay.app`, or extract the `.zip`. The app uses an ad-hoc signature and is not notarized. After downloading from a source you trust, remove the quarantine attribute if Gatekeeper prevents launch:

```bash
xattr -cr Plugbay.app
open Plugbay.app
```

The bundle contains the Bluetooth usage description. For native Bluetooth access, launch the app bundle; macOS may not grant the same permission flow to a bare executable in Terminal. The app asks the system to discover devices only after you start a scan.

### Linux · x86_64 and ARM64

Extract the archive for your architecture and install it for your user:

```bash
tar -xzf Plugbay-<version>-linux-<architecture>.tar.gz
cd Plugbay-<version>-linux-<architecture>
./install.sh
```

For a system-wide install, use `sudo ./install.sh --prefix /usr/local`. The package includes the executable, desktop entry, scalable SVG icon, license, and documentation. User installs place the executable in `~/.local/bin`; add that directory to `PATH` if your desktop session does not already include it.

For native Bluetooth, use a running BlueZ service with access to the adapter. Plugbay supports Wayland and X11; the Linux UI is also exercised on Hyprland. Emulator Mode does not require Bluetooth or BlueZ.

## Emulator Mode

Emulator Mode is off by default. Open **Settings → Разработка и проверка → Режим эмулятора** to turn it on. Plugbay saves the preference in its user configuration directory:

- Linux: `$XDG_CONFIG_HOME/plugbay/settings.toml` or `~/.config/plugbay/settings.toml`.
- macOS: `~/Library/Application Support/plugbay/settings.toml`.

It creates virtual FreeBuds 5i, CMF Buds Pro 2, and CMF Watch Pro 2 with synthetic battery, ANC, equalizer, watch-finish, and activity data. Commands stay inside the emulator and are never sent to physical devices. The window title and toolbar badge identify the active mode. **Reset emulator state** restores its initial readings and controls.

The `--mock` CLI option remains available and starts the app or command in Emulator Mode even when the saved preference is off:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

## Command line

The CLI requires `--mock` and uses a separate in-process emulator. It does not control an open GUI or physical hardware:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- --mock status --json
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc transparency
```

ANC modes are `off`, `on`, and `transparency`. JSON status includes `text`, `tooltip`, a `mock` marker, and the device snapshot; it can feed a status bar such as Waybar. A sample user service is in [packaging/linux/plugbay.service](packaging/linux/plugbay.service).

## Development

Install stable Rust 1.88 or newer with [rustup](https://rustup.rs/).

### macOS

Install Xcode Command Line Tools with `xcode-select --install`. Start the emulator with:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

For native Bluetooth, build and launch the app bundle with `packaging/macos/package.sh` after a release build.

### Debian and Ubuntu

Install Rust and the libraries needed by the Linux GUI and Bluetooth backend:

```bash
sudo apt update
sudo apt install build-essential pkg-config libdbus-1-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0 libx11-dev libx11-xcb-dev libxcursor-dev libxi-dev libxrandr-dev libxcb1-dev libxcb-shm0-dev libxcb-render0-dev libxcb-randr0-dev libxcb-xfixes0-dev bluez
```

Build the workspace or run the emulator:

```bash
cargo build --workspace --locked
cargo run --locked -p plugbay-ui -- --mock
```

### Checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked -p plugbay-ui
```

CI runs formatting, Clippy, and tests on macOS, Linux x86_64, and Linux ARM64. Release builds are created for Apple Silicon macOS and both Linux architectures. The CI workflow currently targets Rust 1.88.

## Architecture

- `plugbay-core` — device models, capabilities, snapshots, commands, and activity events.
- `plugbay-protocols` — packet parsing and stateful drivers for supported devices.
- `plugbay-bt` — bounded command worker, virtual devices, and platform transports: BlueZ on Linux; IOBluetooth for RFCOMM and CoreBluetooth for BLE on macOS.
- `plugbay-ui` — the `iced` desktop app, settings, and mock-only CLI.

The interface bundles Inter and IBM Plex Mono with their SIL Open Font License files. Palette and spacing notes are in [docs/design.md](docs/design.md); reusable UI values are in [design_tokens.rs](crates/plugbay-ui/src/design_tokens.rs). `examples/bloodsnow.toml` shows a static palette override.

Create feature branches from `dev1` and open pull requests back to `dev1`. Report whether validation used the emulator or physical hardware. For a stacked change, name its feature-branch base in the PR description.

## License

Plugbay is distributed under [GPL-3.0-only](LICENSE).
