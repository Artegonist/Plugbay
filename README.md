<div align="center">

![Plugbay for macOS and Linux — CMF Watch Pro 2, CMF Buds Pro 2 and Nothing Ear](docs/screenshots/plugbay.webp)

**English** · [Русский](README.ru.md)

**[Download for Mac ↗](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.dmg)** &nbsp; · &nbsp; [Linux](#linux) &nbsp; · &nbsp; [Release notes](https://github.com/Artegonist/Plugbay/releases/tag/v0.1.0) &nbsp; · &nbsp; [Source code](https://github.com/Artegonist/Plugbay/tree/v0.1.0)

</div>

Plugbay brings headphones, earbuds and a watch into one desktop window. Check the charge of each earbud and the case, switch noise control or pick an EQ preset. The interface is in Russian.

[Install](#download-and-install) · [Device catalog](#supported-devices) · [Try the emulator](#emulator-mode) · [Build from source](#development)

| CMF Buds Pro 2 | HUAWEI FreeBuds 5i |
| :---: | :---: |
| ![CMF case and noise controls](docs/screenshots/cmf-buds-pro-2.webp) | ![Left, right and case batteries with EQ presets](docs/screenshots/freebuds-5i.webp) |

<details>
<summary>More screenshots · overview, watch, compact window and connection recovery</summary>

| Overview | CMF Watch Pro 2 |
| :---: | :---: |
| ![Overview with the device sidebar](docs/screenshots/overview.webp) | ![Watch with selectable strap finishes](docs/screenshots/cmf-watch-pro-2.webp) |

| Compact window · 640 × 520 | Reconnecting |
| :---: | :---: |
| ![CMF controls in a compact window](docs/screenshots/compact-cmf.webp) | ![Recovery after an emulated disconnect](docs/screenshots/emulator-disconnected.webp) |

</details>

*Screenshots show the macOS emulator. All readings in these images are simulated.*

## Download and install

| Plugbay 0.1.0 | Download |
| --- | --- |
| macOS · Apple Silicon | [DMG](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.dmg) · [ZIP](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.zip) · [TAR.GZ](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.tar.gz) |
| Linux | [x86_64](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-linux-x86_64.tar.gz) · [ARM64](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-linux-aarch64.tar.gz) |
| Checksums | [SHA256SUMS.txt](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/SHA256SUMS.txt) |

### macOS

Open the DMG, drag **Plugbay.app** to **Applications** and launch it from there. The app is ad-hoc signed and not notarized by Apple. If blocked, verify the download against the published checksum before choosing **Open Anyway** in **System Settings → Privacy & Security**.

### Linux

Extract your archive and run the installer from the extracted directory. For example, on x86_64:

```sh
tar -xzf Plugbay-0.1.0-linux-x86_64.tar.gz
cd Plugbay-0.1.0-linux-x86_64
./install.sh
```

The installer puts `plugbay` in `~/.local/bin`. For a system install use `sudo ./install.sh --prefix /usr/local`. Bluetooth requires BlueZ and access to the adapter. The app builds for Wayland and X11; the Linux UI still needs hardware testing.

### First connection

1. Pair the headphones in your system Bluetooth settings.
2. In Plugbay, leave **Режим эмулятора** (Emulator Mode) off and click **Начать поиск** (Start scan). Grant Bluetooth access when prompted.
3. Choose the device. For the CMF Watch Pro 2, confirm pairing on the watch.

Press `⌘ K` or `Ctrl K` to search. Drag a model to rotate it. On the FreeBuds 5i and CMF Buds Pro 2, open the case to see the earbuds lift out. The layout adapts down to 640 × 520. Settings include light and dark themes and reduced motion. Software rendering uses static previews.

In the development branch, the device list combines category and connection filters with search. Search accepts separate words and model names without punctuation, such as `sony xm5` or `WH1000XM5`. Sort by connection, name or lowest earbud/headset charge. Each earbud and case level is visible in the list, and opening a device preserves your search when you return.

| Search and filters · development branch | Compact list · 640 × 520 |
| :---: | :---: |
| ![Seven Soundcore profiles with connection filtering and name sorting](docs/screenshots/devices-filtered.webp) | ![Devices sorted by charge with individual earbud and case levels](docs/screenshots/compact-devices.webp) |

## Supported devices

> **Hardware check:** On a Mac, Plugbay read both earbuds’ battery levels, case charge, ANC mode and EQ preset from a physical pair of **HUAWEI FreeBuds 5i**. Writing settings and the other models have yet to be tested on hardware. [Repeat the read-only check](docs/backend.md#freebuds-5i).

All **75 Bluetooth profiles** in the development [catalog](crates/plugbay-core/src/devices.rs) are available in the emulator. The published **0.1.0** packages contain 73 profiles; **Soundcore Q20i and Space One** are new in source. Native integrations are experimental. Controls depend on the model and firmware; related models may share an illustration.

| Family | Profiles | Connection | Features |
| --- | ---: | --- | --- |
| HUAWEI FreeBuds, FreeClip, FreeLace and HONOR Earbuds | 26 | RFCOMM, channel 1 or 16 | Battery, model-specific ANC and EQ |
| Nothing Ear, Headphone and CMF Buds, Headphone, Neckband | 14 | RFCOMM, NT Link | Battery, model-specific ANC and EQ presets |
| CMF Watch Pro 2 | 1 | BLE GATT, FFF0 | Battery, clock sync, test notification |
| Sony WH-1000XM4/5/6, WH-CH520/720N | 5 | RFCOMM, MDR v1/v2 | Battery, ANC and EQ according to driver and device capabilities |
| Samsung Galaxy Buds | 13 | RFCOMM, two SPP variants | Battery, ANC on select models |
| Soundcore Q20i, Life Q30, Space One, Space One Pro, Space 2, Liberty 4 Pro and Liberty 5 | 7 | RFCOMM | Battery, ANC |
| OPPO Enco Air3 Pro, Redmi Buds 5, EarFun Air Pro 4 | 3 | RFCOMM | Battery, ANC |
| Bose QC35, QC45 and QuietComfort Headphones | 3 | RFCOMM, channel 8 | Battery, model-specific noise modes |
| JBL TUNE230NC TWS, Wave Buds 2 and TOZO NC9 Pro | 3 | BLE GATT | Battery, ANC. TOZO case level unavailable |

**USB HID** is separate from the Bluetooth catalog. Plugbay can read the battery of compatible USB headsets and receivers via [HeadsetControl](https://github.com/Sapd/HeadsetControl). On macOS run `brew install sapd/headsetcontrol/headsetcontrol` and scan again. On Linux make `headsetcontrol` available on `PATH` and grant HID access. Bluetooth works without it. The integration was tested with HeadsetControl 4.4.0’s virtual test device.

## Watch history through your phone · experimental

The development branch supports **Android/Gadgetbridge** and **iPhone/Apple Health**. For Android, sync **CMF Watch Pro 2** in Gadgetbridge, create an activity **Database export**, transfer the SQLite file, and open **С телефона → Импортировать .db / .json**. A full ZIP containing settings is not needed. A separate Android companion is not implemented yet.

For **iPhone**, [Plugbay Companion](mobile/ios/README.md) reads a selected Apple Health source and sends seven days of steps, heart rate and sleep over local HTTPS. Open **С телефона → Подключить телефон** on the computer, scan its QR in the phone app, select the source, and send. JSON export also supports manual file transfer. Build and sign the app in Xcode; it is not published in the App Store.

An [installer for a Plugbay tab](integrations/fmc/README.md) supports your own **FMC Companion iOS build**. The tab reads Apple Health itself; it does not add watch history synchronization to FMC. A watch app must first write the measurements to Apple Health. This is a source integration, not a feature of the published FMC app.

History stays local, keeps measurement timestamps, and repeated delivery does not double step totals. HealthKit provides neither watch battery nor commands; recorded battery readings can come from Gadgetbridge. iPhone delivery is manual while the app is open. Unsigned compilation and software checks passed; physical phone/watch compatibility is unverified. See [setup, format and limits](docs/watch-phone-bridge.md) (Russian).

| Gadgetbridge history · emulator example | Compact window · 640 × 520 |
| :---: | :---: |
| ![Experimental watch history with measurement timestamps](docs/screenshots/phone.webp) | ![Watch readings in the compact window](docs/screenshots/compact-phone.webp) |

## Emulator Mode

Emulator Mode is off by default. Open **Настройки → Режим эмулятора** to turn it on. Plugbay saves the preference in its user configuration directory:

- Linux: `$XDG_CONFIG_HOME/plugbay/settings.toml` or `~/.config/plugbay/settings.toml`.
- macOS: `~/Library/Application Support/plugbay/settings.toml`.

It creates one virtual device per Bluetooth profile with synthetic battery, ANC, equalizer, watch-finish and activity data. Commands stay inside the emulator and are never sent to physical devices. The window title and toolbar badge identify the active mode. Resetting the emulator restores its initial readings and controls.

Open a device's **Сценарии эмулятора** section to test a two-second response delay, timeout, or connection loss. The target device's controls stay disabled until the operation completes. After a timeout or disconnect, choose **Подключить** to test session recovery. These scenarios do not validate macOS Bluetooth/HID or physical hardware compatibility.

From a [source checkout](#development), `--mock` starts the app in Emulator Mode regardless of the saved preference:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

## Command line

The `status` and `anc` commands require `--mock` and use a separate in-process emulator. They do not control an open GUI or physical hardware:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- --mock status --json
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc transparency
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc off --device mock-ear-a
```

ANC modes are `off`, `on`, and `transparency`. JSON status includes `text`, `tooltip`, a `mock` marker, and the device snapshot; it can feed a status bar such as Waybar. A sample user service is in [packaging/linux/plugbay.service](packaging/linux/plugbay.service).

Experimental Gadgetbridge and Companion file inspection works without `--mock`, Bluetooth or saving history:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- gadgetbridge /path/to/Gadgetbridge.db --json
cargo run --locked -p plugbay-ui --no-default-features -- companion /path/to/Plugbay-history.json --json
```

The JSON includes `experimental: true`, measurement summaries and timestamps without watch addresses.

## Development

Install Rust 1.88 or newer with [rustup](https://rustup.rs/). To build the published version, check out its tag:

```sh
git clone --branch v0.1.0 https://github.com/Artegonist/Plugbay.git
cd Plugbay
```

[Bluetooth adapter guide](docs/backend.md) · [Interface and layout](docs/design.md) · [Rendering tools](tools/README.md)

### Build on macOS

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
- `plugbay-history` — experimental Gadgetbridge/Companion import and local watch history storage.
- `plugbay-sync` — opt-in local HTTPS receiver with QR phone pairing.
- `mobile/apple` and `mobile/ios` — shared HealthKit module and standalone Plugbay Companion; `integrations/fmc` embeds the same screen in FMC.
- `plugbay-bt` — bounded command worker, completion receipts, virtual devices and a replaceable adapter. The `native` feature enables BlueZ on Linux, and IOBluetooth/CoreBluetooth on macOS.
- `plugbay-ui` — the `iced` desktop app, settings, emulator CLI and history file inspection.

The interface bundles Inter and IBM Plex Mono with their SIL Open Font License files. Palette and spacing notes are in [docs/design.md](docs/design.md); reusable UI values are in [design_tokens.rs](crates/plugbay-ui/src/design_tokens.rs). `examples/bloodsnow.toml` shows a static palette override.

Create feature branches from `dev1` and open pull requests back to `dev1`. Report whether validation used the emulator or physical hardware. For a stacked change, name its feature-branch base in the PR description.

Plugbay is developed with help from AI tools. Contributors review and edit the code.

## License

Plugbay is distributed under [GPL-3.0-only](LICENSE).
