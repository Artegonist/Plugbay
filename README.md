<div align="center">

![Plugbay for macOS and Linux · CMF Watch Pro 2, REDMI Buds 8 Pro and Sony headphones](docs/screenshots/plugbay.webp)

**English** &nbsp; / &nbsp; [Русский](README.ru.md) &nbsp; · &nbsp; [What’s new in 0.2.0](https://github.com/Artegonist/Plugbay/releases/tag/v0.2.0) &nbsp; · &nbsp; [Device catalog](#device-catalog) &nbsp; · &nbsp; [Build](#development)

### Headphones, earbuds and a watch in one window

Check each earbud and the case, switch noise control or pick an EQ preset.<br>The macOS and Linux apps have a Russian interface.

<a href="https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.dmg"><img width="30%" src="docs/screenshots/macos.png" alt="Download macOS · Apple Silicon · DMG"></a>&nbsp;&nbsp;<a href="https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-x86_64.tar.gz"><img width="30%" src="docs/screenshots/linux-x86_64.png" alt="Download Linux · x86_64 · TAR.GZ"></a>&nbsp;&nbsp;<a href="https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-aarch64.tar.gz"><img width="30%" src="docs/screenshots/linux-arm64.png" alt="Download Linux · ARM64 · TAR.GZ"></a>

[Install](#install) &nbsp; · &nbsp; [All downloads](https://github.com/Artegonist/Plugbay/releases/tag/v0.2.0) &nbsp; · &nbsp; [SHA-256](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/SHA256SUMS.txt) &nbsp; · &nbsp; [Try without hardware](#emulator-mode)

![Compact Plugbay windows showing the REDMI noise control slider in light mode and the CMF watch in dark mode](docs/screenshots/desktop.webp)

<sub>Two 640 × 520 windows on macOS. All screenshots use simulated readings.</sub>

</div>

## New in 0.2.0

The new **REDMI Buds 8 Pro** profile gives you finer control over noise cancellation. Drag the slider through 20 levels, let the earbuds choose with **Авто**, or switch to transparency for **Normal**, **Voices** or **Surroundings**. The available settings depend on what the firmware reports.

Press <kbd>⌘ K</kbd> or <kbd>Ctrl K</kbd>, type `redmi 8` and press <kbd>Enter</kbd> to open the first match. The sidebar shows device thumbnails, and separate battery bars make it easy to spot which earbud needs charging.

[![Plugbay overview with the open REDMI case, individual battery readings, ANC slider and connected devices](docs/screenshots/overview.webp)](docs/screenshots/overview.webp)

<details>
<summary><b>Gallery</b> · Equalizer, device search, compact windows and more</summary>

| HUAWEI FreeBuds 5i · EQ | Sony WH-1000XM5 · noise control |
| :---: | :---: |
| ![FreeBuds presets](docs/screenshots/freebuds-5i.webp) | ![Sony noise settings](docs/screenshots/sony-xm5.webp) |
| **Soundcore · search and filters** | **Compact list · lowest charge first** |
| ![Seven matching devices](docs/screenshots/devices-filtered.webp) | ![Battery sorting](docs/screenshots/compact-devices.webp) |
| **CMF Buds Pro 2 · light** | **CMF Watch Pro 2 · dark** |
| ![CMF case and EQ](docs/screenshots/cmf-buds-pro-2.webp) | ![Watch strap finishes](docs/screenshots/cmf-watch-pro-2.webp) |

Drag a 3D model to rotate it. Open the case on REDMI Buds 8 Pro, FreeBuds 5i or CMF Buds Pro 2 to see the earbuds lift out. Choose a light or dark theme and turn animation off in **Настройки**. Software rendering uses static previews.

[Browse all screenshots →](docs/screenshots)

</details>

## Install

**macOS · Apple Silicon** — Open the [DMG](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.dmg), drag **Plugbay.app** to **Applications** and launch it there. The app is ad hoc signed and isn’t notarized by Apple. If macOS blocks it, check the [SHA-256 digest](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/SHA256SUMS.txt) before selecting **System Settings → Privacy & Security → Open Anyway**. Also available: [ZIP](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.zip) · [TAR.GZ](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.tar.gz).

**Linux · Wayland or X11** — Download the archive for [x86_64](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-x86_64.tar.gz) or [ARM64](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-aarch64.tar.gz). In the download directory, run:

```sh
tar -xzf "Plugbay-0.2.0-linux-$(uname -m).tar.gz"
cd "Plugbay-0.2.0-linux-$(uname -m)"
./install.sh
```

Start Plugbay from your application menu or `~/.local/bin/plugbay`. For a system install, use `sudo ./install.sh --prefix /usr/local` instead. Bluetooth requires BlueZ and adapter access. The file picker needs an XDG Desktop Portal backend such as GTK, GNOME or KDE.

### First connection

1. Pair your headphones in the system Bluetooth settings. For REDMI Buds 8 Pro, open the case and connect the earbuds to the computer.
2. Leave **Режим эмулятора** (Emulator Mode) off. Select **Начать поиск** (Start scan) and grant Bluetooth access if prompted.
3. Choose your device and click **Подключить** (Connect). For CMF Watch Pro 2, confirm pairing on the watch.

## Device catalog

All **76 Bluetooth profiles** are available in the emulator. Native Bluetooth support is experimental. Controls vary by model and firmware, and related devices may share a 3D model.

> **Tested on hardware:** On a Mac with HUAWEI FreeBuds 5i, Plugbay read both earbuds’ battery levels, case charge, ANC mode and EQ preset. Writing settings, other models and the Linux GUI still need hardware testing. [Repeat the read-only check →](docs/backend.md#freebuds-5i)

<details>
<summary><b>Browse 76 profiles</b> · Models, protocols and controls</summary>

| Family | Profiles | Connection | Controls and readings |
| --- | ---: | --- | --- |
| HUAWEI FreeBuds, FreeClip, FreeLace · HONOR Earbuds | 26 | RFCOMM 1 or 16 | Battery, ANC and EQ by model |
| Nothing Ear, Headphone · CMF Buds, Headphone, Neckband | 14 | RFCOMM · NT Link | Battery, ANC and EQ by model |
| Samsung Galaxy Buds | 13 | RFCOMM · SPP | Battery, ANC on select models |
| Soundcore Q20i, Life Q30, Space One, Space One Pro, Space 2, Liberty 4 Pro and Liberty 5 | 7 | RFCOMM | Battery and ANC |
| Sony WH-1000XM4/5/6, WH-CH520/720N | 5 | RFCOMM · MDR v1/v2 | Battery, ANC and EQ by model |
| Bose QC35, QC45 and QuietComfort Headphones | 3 | RFCOMM 8 | Battery and noise modes by model |
| JBL TUNE230NC TWS, Wave Buds 2 · TOZO NC9 Pro | 3 | BLE GATT | Battery and ANC; no TOZO case level |
| Redmi Buds 5 and REDMI Buds 8 Pro | 2 | RFCOMM · RCSP | Battery and ANC; fine tuning on 8 Pro only |
| OPPO Enco Air3 Pro · EarFun Air Pro 4 | 2 | RFCOMM | Battery and ANC |
| CMF Watch Pro 2 | 1 | BLE GATT · FFF0 | Battery, clock sync and test notification |

[Every model and emulator ID](crates/plugbay-core/src/devices.rs) · [Protocol drivers](crates/plugbay-protocols/src)

</details>

<details>
<summary><b>USB headsets and receivers</b> · Battery readings via HeadsetControl</summary>

USB HID is separate from the Bluetooth catalog. Install [HeadsetControl](https://github.com/Sapd/HeadsetControl) and scan again. On macOS, use `brew install sapd/headsetcontrol/headsetcontrol`. On Linux, put `headsetcontrol` on `PATH` and grant HID access. The integration has been tested with the virtual device in HeadsetControl 4.4.0.

</details>

## Emulator Mode

Select **Попробовать эмулятор** (Try emulator) on the empty overview or turn on **Настройки → Режим эмулятора**. Plugbay remembers the choice. The emulator uses synthetic readings and keeps commands away from real Bluetooth and USB devices.

- Search `sony xm5` or `WH1000XM5`, combine connection and category filters, then sort by name, connection or lowest charge.
- Open **Сценарии эмулятора** on a device to try a two-second delay, a timeout or a dropped connection. Click **Подключить** to reconnect.
- Choose **Настройки → Сбросить показания** to restore the initial readings. Turn the emulator off to scan for real devices or import watch history.

## Watch history from your phone

**Experimental.** The **С телефона** screen keeps measurements and timestamps on your computer. Sending the same snapshot again won’t double your step count. Physical phone and watch compatibility is unverified.

| Source | What to do |
| --- | --- |
| **Android · Gadgetbridge** | Sync CMF Watch Pro 2, make a **Database export** and copy the SQLite file to your computer. Choose **Импортировать .db / .json**. The full settings ZIP isn’t needed. There’s no separate Android app. |
| **iPhone · Apple Health** | Build and sign [Plugbay Companion for iOS 17+](mobile/ios/README.md) in Xcode. On the same local network, select **Подключить телефон**, scan the QR code, choose a Health source and send the last seven days of steps, heart rate and sleep. You can also export JSON. |

The iPhone app sends data manually over local HTTPS while open. The watch app must first write measurements to Apple Health. HealthKit doesn’t provide watch battery or controls; Gadgetbridge can include recorded charge. The optional [FMC tab](integrations/fmc/README.md) reads Apple Health in your own FMC build.

[Companion source ZIP](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-Companion-0.2.0-source.zip) · [Setup and limits](docs/watch-phone-bridge.md) · [History screenshot](docs/screenshots/phone.webp)

## Development

Install [Rust 1.88+](https://rustup.rs/) and the platform dependencies below. Run the emulator from the release tag:

```sh
git clone --branch v0.2.0 https://github.com/Artegonist/Plugbay.git
cd Plugbay
cargo run --locked -p plugbay-ui -- --mock
```

<details>
<summary><b>Dependencies and packaging</b> · macOS, Debian and Ubuntu</summary>

**Apple Silicon** · Install Xcode Command Line Tools with `xcode-select --install`. For native Bluetooth, run the app bundle from `dist/`.

```sh
cargo build --release --locked -p plugbay-ui
packaging/macos/package.sh
```

**Debian / Ubuntu**

```sh
sudo apt update
sudo apt install build-essential pkg-config libdbus-1-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0 libx11-dev libx11-xcb-dev libxcursor-dev libxi-dev libxrandr-dev libxcb1-dev libxcb-shm0-dev libxcb-render0-dev libxcb-randr0-dev libxcb-xfixes0-dev bluez
cargo build --release --locked -p plugbay-ui
packaging/linux/package.sh
```

</details>

<details>
<summary><b>Command line</b> · JSON status, noise modes and history files</summary>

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

The GUI saves settings in `~/Library/Application Support/plugbay/settings.toml` (macOS), `$XDG_CONFIG_HOME/plugbay/settings.toml` or `~/.config/plugbay/settings.toml` (Linux).

</details>

<details>
<summary><b>Checks</b> · Rust workspace and headless adapter</summary>

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --locked -p plugbay-bt --no-default-features
cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter
```

CI targets macOS, Linux x86_64 and Linux ARM64 with Rust 1.88. The `capture` feature is for screenshots and is excluded from release builds.

</details>

<details>
<summary><b>Architecture and contributing</b></summary>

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

</details>

---

<div align="center">

[Bluetooth](docs/backend.md) &nbsp; · &nbsp; [Design](docs/design.md) &nbsp; · &nbsp; [3D and screenshots](tools/README.md) &nbsp; · &nbsp; [GPL-3.0-only](LICENSE)

</div>
