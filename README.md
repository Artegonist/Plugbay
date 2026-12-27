# Plugbay

Plugbay is a desktop control hub for selected Bluetooth audio devices and a smartwatch. It brings a Rust device model, protocol drivers, native Bluetooth transports, and an `iced` interface together in one application for macOS and Linux.

> Plugbay is developed with help from AI tools. Project contributors review and edit the code, and the device integrations remain experimental until they have been checked with physical hardware.

## Preview

| Overview | HUAWEI FreeBuds 5i |
| --- | --- |
| ![Plugbay overview with three simulated devices](docs/screenshots/overview.webp) | ![FreeBuds 5i battery, ANC, and equalizer controls](docs/screenshots/freebuds-5i.webp) |

| CMF Watch Pro 2 | CMF Buds Pro 2 |
| --- | --- |
| ![CMF Watch Pro 2 with finish selector](docs/screenshots/cmf-watch-pro-2.webp) | ![CMF Buds Pro 2 battery, ANC, and equalizer controls](docs/screenshots/cmf-buds-pro-2.webp) |

Screenshots use the built-in emulator. Device readings and responses are synthetic.

## Features

- View device connection and battery status, with periodic battery refresh for native sessions.
- Change ANC and equalizer presets on supported earbuds.
- Pair the CMF Watch Pro 2, sync its clock, and send a test notification.
- Browse a timestamped, bounded activity log and find devices with `Cmd+K` or `Ctrl+K`.
- Switch between light and dark themes, choose watch finishes, and turn off device animations.
- Explore the same screens and command flows in a self-contained emulator with no Bluetooth permissions.

## Device coverage

| Device | Transport | Implemented controls | Validation |
| --- | --- | --- | --- |
| HUAWEI FreeBuds 5i | Bluetooth Classic RFCOMM, channel 16 | Battery, ANC, equalizer | Protocol and emulator tests; physical-device validation remains |
| CMF Buds Pro 2 | Bluetooth Classic RFCOMM, SDP UUID selection (B172 family) | Battery, ANC, equalizer | Protocol and emulator tests; physical-device validation remains |
| CMF Watch Pro 2 | BLE GATT, service FFF0 | Battery, clock sync, test notification | Protocol and emulator tests; physical-device validation remains |
| Mock emulator | In-process virtual transports | Simulated device discovery, connections, readings, and controls | Covered by automated tests; no adapter required |

Native discovery starts when you choose **Start scan**. Pair earbuds in the operating system first; confirm watch pairing on the watch. Native behavior depends on the Bluetooth adapter, OS permissions and services, and device firmware. Real hardware has not yet been validated for this release.

## Workspace

- `plugbay-core` — device models and capabilities, snapshots, commands, and activity events.
- `plugbay-protocols` — packet codecs, input validation, and stateful drivers for supported devices.
- `plugbay-bt` — bounded command worker, emulator, and platform transports: BlueZ on Linux, CoreBluetooth for BLE on macOS, and IOBluetooth for RFCOMM on macOS.
- `plugbay-ui` — the `plugbay` binary, command-line interface, and native `iced` desktop app.

The interface bundles Inter and IBM Plex Mono with their SIL Open Font License files. Design measurements and palette notes are in [docs/design.md](docs/design.md); reusable UI colors and sizes are in [design_tokens.rs](crates/plugbay-ui/src/design_tokens.rs).

## Quick start

Install stable Rust 1.88 or newer through [rustup](https://rustup.rs/). Start the emulator with:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

The regular GUI starts in native mode. Discovery is started from the interface:

```bash
cargo run --locked -p plugbay-ui
```

### macOS

Install Xcode Command Line Tools with `xcode-select --install`. For the emulator, run the quick-start command above. To create a local app bundle for native Bluetooth access:

```bash
cargo build --release --locked -p plugbay-ui
app="target/Plugbay.app/Contents"
mkdir -p "$app/MacOS"
install -m755 target/release/plugbay "$app/MacOS/plugbay"
install -m644 packaging/macos/Info.plist "$app/Info.plist"
plutil -lint "$app/Info.plist"
codesign --force --sign - target/Plugbay.app
open -n target/Plugbay.app
```

The bundle includes the Bluetooth usage description from `packaging/macos/Info.plist`. The local signature is ad hoc; Apple notarization is not configured.

### Debian and Ubuntu

Install the Rust toolchain and native build and window-system dependencies:

```bash
sudo apt update
sudo apt install build-essential pkg-config libdbus-1-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-client0 libwayland-cursor0 libx11-6 libx11-xcb1 libxcursor1 libxi6 libxrandr2 libxcb1 libxcb-shm0 libxcb-render0 libxcb-randr0 libxcb-xfixes0 bluez
cargo build --workspace --locked
cargo run --locked -p plugbay-ui -- --mock
```

Native Bluetooth requires a running BlueZ service and access to the adapter. Mock mode needs neither BlueZ nor Bluetooth permissions.

## CLI

The CLI uses an isolated emulator in the current process; it does not control another running Plugbay window or physical hardware. Build it without the GUI feature and pass `--mock`:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- --mock status --json
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc transparency
```

ANC modes are `off`, `on`, and `transparency`. The JSON status output includes `text`, `tooltip`, a `mock` marker, and the device snapshot; this can feed a status bar such as Waybar. A sample user service for starting the emulator in a graphical session is in [packaging/linux/plugbay.service](packaging/linux/plugbay.service).

## Themes

At launch, Plugbay reads `theme.toml` from `$XDG_CONFIG_HOME/plugbay/` on Linux (default `~/.config/plugbay/`) or `~/Library/Application Support/plugbay/` on macOS. If the file is absent, the built-in dark palette is used. Overrides can set `mode` to `light` or `dark` and any palette role to a `#RRGGBB` value:

```toml
mode = "dark"

[dark]
accent = "#B7F04C"
primary = "#C2F04F"
highlight = "#C2F04F"

[light]
primary = "#C9EB8C"
highlight = "#578714"
```

The [bloodsnow.toml example](examples/bloodsnow.toml) shows another palette. Theme files are read at application startup.

## Checks

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked -p plugbay-ui
```

## Contributing

Create feature branches from `dev1` and open pull requests back to `dev1`. Include relevant check results and state clearly whether validation used the emulator or physical hardware.

## License

Plugbay is distributed under [GPL-3.0-only](LICENSE).
