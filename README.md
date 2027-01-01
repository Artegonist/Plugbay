<img align="right" width="72" height="72" src="packaging/linux/plugbay.svg" alt="">

# Plugbay

Plugbay is a native macOS and Linux client for Bluetooth headphones, USB headsets and the CMF Watch Pro 2. Its Rust backend reads battery levels, switches noise control modes and applies EQ presets where the device supports them.

[Русский](README.ru.md) · [Releases](https://github.com/Artegonist/Plugbay/releases) · [Device catalog](#device-catalog) · [Build from source](#building-from-source) · [Verification](#verification)

[![FreeBuds 5i battery readings and EQ presets in the Plugbay emulator](docs/screenshots/freebuds-5i.webp)](docs/screenshots/freebuds-5i.webp)

*FreeBuds 5i with simulated readings. The desktop interface is in Russian.* [More screenshots](docs/screenshots/)

## Architecture

The `iced` UI and the device drivers run in one Rust process. A worker owns the device sessions and accepts up to 16 pending commands. A full queue returns `WouldBlock` to the caller. The worker publishes the final device snapshot before it signals completion, including on failure.

| Crate | Responsibility |
| --- | --- |
| [plugbay-ui](crates/plugbay-ui) | Desktop window, CLI, settings, activity log and phone pairing screen. The default `gui` feature enables native transports. |
| [plugbay-core](crates/plugbay-core) | Device IDs, model catalog, capabilities, commands and a snapshot store backed by a Tokio `watch` channel. |
| [plugbay-bt](crates/plugbay-bt) | Discovery, connection lifetime, RFCOMM streams, BLE notifications, USB battery queries and the in-memory transport. |
| [plugbay-protocols](crates/plugbay-protocols) | Frame codecs and model-specific `DeviceDriver` implementations. A driver exchanges bytes through the same `Transport` interface on hardware and in the emulator. |
| [plugbay-history](crates/plugbay-history) | Validates Gadgetbridge SQLite exports and Companion JSON, merges measurements by source and commits the local SQLite archive. |
| [plugbay-sync](crates/plugbay-sync) | Optional local HTTPS receiver. Pairs one phone using a QR code and publishes a new revision after an import commits. |

The desktop polls connected devices every 30 seconds by default. Closing the controller cancels pending work and stops a refresh between transport operations. An OS call already in progress can run until its timeout. After a disconnect, reconnect manually; Plugbay does not replay writes.

### Watch history

The watch's BLE connection handles battery, time and test notifications. Activity history comes from a phone through **С телефона**:

- **Android:** import a Gadgetbridge **Database export** (`.db`) for the CMF Watch Pro 2. The importer reads the export without modifying it.
- **iOS 17+:** the separate [SwiftUI Companion](mobile/ios/README.md) reads seven days of steps, heart rate and sleep from a selected Apple Health source. Send a snapshot over local HTTPS or export JSON. The watch app must first write measurements to Apple Health.

The phone integration is experimental. HealthKit supplies neither watch controls nor battery status. See [snapshot format, pairing and import limits](docs/watch-phone-bridge.md).

## Device and platform support

| Desktop target | Native Bluetooth backend | Verification |
| --- | --- | --- |
| macOS, Apple Silicon | IOBluetooth for Classic RFCOMM; CoreBluetooth via `btleplug` for BLE | [Physical FreeBuds 5i](docs/backend.md#freebuds-5i): read left, right, case and overall charge, ANC mode and EQ preset on RFCOMM channel 16. Writes and other models need hardware testing. |
| Linux, x86_64 and ARM64 | BlueZ via `bluer` and `btleplug`; Wayland or X11 for the desktop | Both architectures are [CI targets](.github/workflows/ci.yml). The [backend audit](BACKEND_AUDIT.md) includes an ARM64 type check. The GUI and radio paths still need a live Linux test. |

### Device catalog

The [catalog](crates/plugbay-core/src/devices.rs) defines 77 Bluetooth profiles. All 77 completed discovery, connection and refresh with `MockTransport`. Native Bluetooth support is experimental. The table lists driver capabilities; available controls depend on the model and firmware.

| Devices | Profiles | Transport and protocol | Implemented operations |
| --- | ---: | --- | --- |
| HUAWEI FreeBuds, FreeClip, FreeLace; HONOR Earbuds | 26 | RFCOMM 1 or 16, Huawei | Battery; ANC and EQ by model |
| Nothing Ear and Headphone; CMF Buds, Headphone and Neckband | 14 | RFCOMM, NT Link | Battery; ANC and EQ by model |
| Samsung Galaxy Buds | 13 | RFCOMM, Galaxy Standard / New | Battery; ANC on selected models |
| Soundcore Life Q30, Q20i, Space One, Space One Pro, Space 2, Liberty 4 Pro, Liberty 5 | 7 | RFCOMM, Soundcore | Battery and ANC |
| Sony WH-1000XM4, WH-1000XM5, WH-1000XM6, WH-CH520, WH-CH720N | 5 | RFCOMM, MDR v1 / v2 | Battery; ANC and EQ by model and firmware. No ANC on WH-CH520. |
| Bose QC35, QC45, QuietComfort Headphones | 3 | RFCOMM 8, BMAP | Battery and model-specific noise modes |
| Redmi Buds 5, REDMI Buds 8 Pro | 2 | RFCOMM, RCSP | Battery and ANC. Only 8 Pro supports 20 manual ANC levels, adaptive ANC and three transparency presets. |
| OPPO Enco Air3 Pro | 1 | RFCOMM, HeyMelody | Battery and ANC |
| realme Buds Air 8 Pro | 1 | RFCOMM, realme Link / TL | L/R/case battery, ANC, game mode, SBC/AAC/LHDC V5 codec preference and double/triple tap bindings in the window and Menu Bar. [Hardware validation, protocol/API and limits](docs/realme.md). |
| EarFun Air Pro 4 | 1 | RFCOMM, EarFun | Battery and ANC |
| JBL TUNE230NC TWS, Wave Buds 2 | 2 | BLE GATT, JBL | Battery and ANC |
| TOZO NC9 Pro | 1 | BLE GATT, TOZO | Earbud battery and ANC; no case reading |
| CMF Watch Pro 2 | 1 | BLE GATT, service FFF0 | Battery, clock sync and test notification |

**USB HID** is separate from the Bluetooth catalog. Install `headsetcontrol` on `PATH` and grant access to the HID device. Plugbay reads battery status only. The [USB integration](docs/backend.md#usb-hid) was tested with the virtual device in HeadsetControl 4.4.0.

## Building from source

Run commands from the repository root. The [workspace](Cargo.toml) requires Rust 1.88 or later and uses edition 2024. The default `plugbay-ui` build includes the desktop window and native drivers. Xcode's iOS target builds only the optional phone app.

### macOS

Install Xcode Command Line Tools (`xcode-select --install`) and the Apple Silicon Rust toolchain. For Bluetooth testing, launch the app bundle so macOS can read the Bluetooth usage description in [Info.plist](packaging/macos/Info.plist).

```sh
cargo build --locked -p plugbay-ui
BINARY="$PWD/target/debug/plugbay" OUTPUT_DIR="$PWD/dist/debug" packaging/macos/package.sh
open dist/debug/Plugbay.app
```

The [packaging script](packaging/macos/package.sh) replaces `Plugbay.app` in the specified output directory, signs it ad hoc and creates ZIP, DMG and tar archives. The [release workflow](.github/workflows/release.yml) builds for `aarch64-apple-darwin`.

### Linux

Install the build dependencies and BlueZ on Debian or Ubuntu. The file picker uses an XDG Desktop Portal backend for the current desktop.

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config bluez libdbus-1-dev \
  libwayland-dev libxkbcommon-dev libxkbcommon-x11-0 libx11-dev libx11-xcb-dev \
  libxcursor-dev libxi-dev libxrandr-dev libxcb1-dev libxcb-shm0-dev \
  libxcb-render0-dev libxcb-randr0-dev libxcb-xfixes0-dev
cargo run --locked -p plugbay-ui
```

For a Linux distribution archive, run `cargo build --release --locked -p plugbay-ui` followed by [`packaging/linux/package.sh`](packaging/linux/package.sh). The archive includes a user-local `install.sh`.

### First connection

Pair Bluetooth Classic headphones in the operating system and connect them to the computer. In Plugbay, turn off **Настройки → Режим эмулятора** if previously enabled. Select **Начать поиск**, grant Bluetooth access if prompted, then select the device and click **Подключить**. For the CMF Watch Pro 2, confirm pairing on the watch.

To run the same desktop UI with simulated devices, use `cargo run --locked -p plugbay-ui -- --mock`. The emulator can simulate a delayed response, a timeout or a dropped link.

### Headless CLI

The `status` and `anc` commands operate on a new emulator instance in each process. They cannot control physical devices or a running window. The file commands inspect an export without saving it to the archive.

```sh
cargo build --locked -p plugbay-ui --no-default-features
./target/debug/plugbay --mock status --json
./target/debug/plugbay --mock anc transparency --device mock-freebuds
./target/debug/plugbay gadgetbridge /path/to/Gadgetbridge.db --json
./target/debug/plugbay companion /path/to/Plugbay-history.json --json
```

## Verification

`cargo test` defaults to the UI package. Use `--workspace` to include the drivers, storage and receiver. The last two commands below exercise the backend without native Bluetooth libraries.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --locked -p plugbay-bt --no-default-features
cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter
```

For a read-only hardware check, connect one pair of FreeBuds 5i and close any open Plugbay session for that pair. The [example](crates/plugbay-bt/examples/freebuds_5i.rs) prints battery, ANC and EQ readings and closes the control channel.

```sh
cargo run --locked -p plugbay-bt --example freebuds_5i
```

[BACKEND_AUDIT.md](BACKEND_AUDIT.md) records the test counts, the skipped HeadsetControl test, the limits of the Linux check and the cancellation tests for device polling and HTTP imports.

### Companion and FMC

The [Swift package](mobile/apple/Package.swift) uses Swift tools 5.9 and targets macOS 14 and iOS 17. The shared XCTest suite requires full Xcode. The unsigned iOS build also requires the iOS Simulator SDK. Adjust `DEVELOPER_DIR` if Xcode is installed elsewhere.

```sh
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
swift test --package-path mobile/apple --scratch-path dist/swift-tests-xcode
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
xcodebuild -project mobile/ios/PlugbayCompanion.xcodeproj \
  -scheme PlugbayCompanion -configuration Debug -sdk iphonesimulator \
  -destination 'generic/platform=iOS Simulator' -derivedDataPath dist/ios-build \
  CODE_SIGNING_ALLOWED=NO build
```

The [FMC installer tests](integrations/fmc/tests) run separately with Python 3:

```sh
python3 -B -m unittest discover -s integrations/fmc/tests
```

## Project layout

| Path | Contents |
| --- | --- |
| [crates/](crates/) | Six Rust crates described in [Architecture](#architecture), with integration tests and [backend examples](crates/plugbay-bt/examples/). |
| [mobile/apple/](mobile/apple/) and [mobile/ios/](mobile/ios/) | Shared `PlugbayBridgeCore` and `PlugbayBridgeKit` targets, fixtures and the standalone `PlugbayCompanion` Xcode project. |
| [integrations/fmc/](integrations/fmc/) | Installer for embedding the Companion screen in an FMC iOS build. |
| [packaging/](packaging/) and [.github/workflows/](.github/workflows/) | Platform bundles, CI and release packaging. |
| [docs/](docs/) and [tools/](tools/README.md) | Backend notes, UI design, screenshots and asset generation scripts. |

## License

Plugbay is licensed under [GNU GPL version 3 only](LICENSE) (`GPL-3.0-only`). The bundled [Inter](crates/plugbay-ui/assets/fonts/OFL-Inter.txt) and [IBM Plex Mono](crates/plugbay-ui/assets/fonts/OFL-Plex.txt) fonts have separate SIL Open Font Licenses.
