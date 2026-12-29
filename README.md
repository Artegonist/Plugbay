<div align="center">

# Plugbay

**Your devices. One quiet window.**

[English](README.md) · [Русский](README.ru.md)

[Download for Mac](#download-and-install) · [Devices](#supported-devices) · [Linux backend handoff](docs/backend.md) · [Development](#development)

![CI](https://img.shields.io/github/actions/workflow/status/Artegonist/Plugbay/ci.yml?branch=dev1&label=CI)
![Rust](https://img.shields.io/badge/Rust-1.88%2B-orange)
![License](https://img.shields.io/github/license/Artegonist/Plugbay)

</div>

Battery, noise control, equalizer and watch controls in a familiar sidebar interface, with light and dark themes and live 3D models. Built with Rust and `iced`. Seven device profiles are available in the emulator, with experimental protocol drivers for native Bluetooth.

![Plugbay overview on macOS in dark mode, using the emulator](docs/screenshots/overview.webp)

This snapshot is **0.1.0-rc.2 for macOS Apple Silicon**. The shared backend is separated from platform Bluetooth and can be developed without a Mac: [adapter contract, runnable example and checks](docs/backend.md) (Russian). Linux UI polish continues separately. The application interface is currently in Russian.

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

| Sony WH-1000XM5 | Nothing Ear (a) |
| --- | --- |
| ![Sony WH-1000XM5 in the emulator](docs/screenshots/sony-xm5.webp) | ![Nothing Ear (a) in the emulator](docs/screenshots/nothing-ear-a.webp) |

| Compact 640×520 window | Recovering from a disconnect |
| --- | --- |
| ![ANC and equalizer in the minimum window size](docs/screenshots/compact.webp) | ![Emulated connection loss and reconnect button](docs/screenshots/emulator-disconnected.webp) |

## Features

- View connection and battery readings, with periodic refresh in a native session.
- Change ANC and equalizer presets on supported earbuds.
- Pair the CMF Watch Pro 2, synchronize its clock, and send a test notification.
- Browse a timestamped activity log and search devices with `Cmd+K` or `Ctrl+K`.
- Render live 3D geometry: the FreeBuds lid pivots on its hinge and the earbuds lift out of the case. Drag to orbit and reset the viewing angle.
- Repeated clicks cannot restart an active animation or duplicate a pending control request. Controls unlock after command completion.
- Choose a light or dark palette, three watch strap finishes, a compact window and reduced motion. Software rendering uses bundled static previews.
- Switch Emulator Mode on or off in Settings. The choice is saved between launches.
- Try the same device flows without a Bluetooth adapter or permissions.

## Supported devices

| Device | Transport | Controls | Validation |
| --- | --- | --- | --- |
| HUAWEI FreeBuds 5i | Bluetooth Classic RFCOMM, channel 16 | Battery, ANC, equalizer | Protocol tests and emulator; hardware validation pending |
| CMF Buds Pro 2 | Bluetooth Classic RFCOMM, SDP UUID selection (B172 family) | Battery, ANC, equalizer | Protocol tests and emulator; hardware validation pending |
| CMF Watch Pro 2 | BLE GATT, service FFF0 | Battery, clock sync, test notification | Protocol tests and emulator; hardware validation pending |
| Sony WH-1000XM5 | Bluetooth Classic RFCOMM, Sony MDR v2 | Battery, ANC and equalizer according to reported capabilities | Experimental driver and emulator; hardware unverified |
| Nothing Ear (2) | Bluetooth Classic RFCOMM, SDP B155 | Battery, ANC, equalizer | Experimental driver and emulator; hardware unverified |
| Nothing Ear (a) | Bluetooth Classic RFCOMM, SDP B162 | Battery, ANC, equalizer | Experimental driver and emulator; hardware unverified |
| Nothing Ear (2024) | Bluetooth Classic RFCOMM, SDP B171 | Battery, ANC, equalizer | Experimental driver and emulator; hardware unverified |
| Emulator | In-process virtual devices | Simulated readings, controls, colors, and activity | Automated tests; no adapter required |

Native discovery starts when you choose **Start scan**. Pair earbuds in the operating system first; confirm watch pairing on the watch. Native operation depends on the adapter, permissions, system Bluetooth services, and device firmware. Physical hardware has not been validated for this release.

## Download and install

Find builds and release notes on [GitHub Releases](https://github.com/Artegonist/Plugbay/releases). macOS packages include `.dmg`, `.zip` and `.tar.gz` archives containing `Plugbay.app`, plus `SHA256SUMS.txt`. RC builds are prereleases. Linux archive availability depends on the release.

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

For native Bluetooth, use a running BlueZ service with access to the adapter. Wayland and X11 transports are enabled; the current Linux interface needs separate validation. Backend development needs no platform libraries: see the [handoff guide](docs/backend.md).

## Emulator Mode

Emulator Mode is off by default. Open **Настройки → Режим эмулятора** to turn it on. Plugbay saves the preference in its user configuration directory:

- Linux: `$XDG_CONFIG_HOME/plugbay/settings.toml` or `~/.config/plugbay/settings.toml`.
- macOS: `~/Library/Application Support/plugbay/settings.toml`.

It creates virtual FreeBuds 5i, CMF Buds Pro 2, CMF Watch Pro 2, Sony WH-1000XM5 and Nothing Ear (2), Ear (a), Ear (2024) with synthetic battery, ANC, equalizer, watch-finish and activity data. Commands stay inside the emulator and are never sent to physical devices. The window title and toolbar badge identify the active mode. Resetting the emulator restores its initial readings and controls.

Open a device's **Сценарии эмулятора** section to test a two-second response delay, timeout, or connection loss. The target device's controls stay disabled until the operation completes. After a timeout or disconnect, choose **Подключить** to test session recovery. These scenarios do not validate macOS Bluetooth/HID or physical hardware compatibility.

The `--mock` CLI option remains available and starts the app or command in Emulator Mode even when the saved preference is off:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

## Command line

The CLI requires `--mock` and uses a separate in-process emulator. It does not control an open GUI or physical hardware:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- --mock status --json
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc transparency
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc off --device mock-ear-a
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

CI runs formatting, Clippy and tests on macOS, Linux x86_64 and Linux ARM64 using Rust 1.88. Check the shared backend without native Bluetooth:

```bash
cargo test --locked -p plugbay-bt --no-default-features
cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter
```

See [tools/README.md](tools/README.md) for real window screenshots and frozen lid poses. These maintainer tools require the separate `capture` feature and are excluded from normal builds.

## Architecture

- `plugbay-core` — device models, capabilities, snapshots, commands, and activity events.
- `plugbay-protocols` — packet parsing and stateful drivers for supported devices.
- `plugbay-bt` — bounded command worker, completion receipts, virtual devices and a replaceable adapter. The `native` feature enables BlueZ on Linux, and IOBluetooth/CoreBluetooth on macOS.
- `plugbay-ui` — the `iced` desktop app, settings, and mock-only CLI.

The interface bundles Inter and IBM Plex Mono with their SIL Open Font License files. Palette and spacing notes are in [docs/design.md](docs/design.md); reusable UI values are in [design_tokens.rs](crates/plugbay-ui/src/design_tokens.rs). `examples/bloodsnow.toml` shows a static palette override.

Create feature branches from `dev1` and open pull requests back to `dev1`. Report whether validation used the emulator or physical hardware. For a stacked change, name its feature-branch base in the PR description.

## License

Plugbay is distributed under [GPL-3.0-only](LICENSE).
