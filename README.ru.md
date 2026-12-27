<div align="center">

# Plugbay

**Центр управления Bluetooth-наушниками и умными часами.**

[English](README.md) · [Русский](README.ru.md)

[Загрузить](#загрузка-и-установка) · [Возможности](#возможности) · [Разработка](#разработка)

![CI](https://img.shields.io/github/actions/workflow/status/Artegonist/Plugbay/ci.yml?branch=dev1&label=CI)
![Rust](https://img.shields.io/badge/Rust-1.88%2B-orange)
![License](https://img.shields.io/github/license/Artegonist/Plugbay)

</div>

Plugbay объединяет модель устройств на Rust, протокольные драйверы, системный Bluetooth и приложение на `iced` для macOS и Linux. Сейчас поддерживаются HUAWEI FreeBuds 5i, CMF Buds Pro 2 и CMF Watch Pro 2.

> При разработке Plugbay используются AI-инструменты. Участники проекта проверяют и редактируют код. Интеграции устройств остаются экспериментальными, пока их не проверили с настоящим оборудованием.

## Навигация

- [Снимки интерфейса](#снимки-интерфейса)
- [Возможности](#возможности)
- [Устройства](#устройства)
- [Загрузка и установка](#загрузка-и-установка)
- [Режим эмулятора](#режим-эмулятора)
- [Командная строка](#командная-строка)
- [Разработка](#разработка)
- [Архитектура](#архитектура)
- [Лицензия](#лицензия)

## Снимки интерфейса

На снимках macOS ниже включён встроенный эмулятор. Показания и ответы устройств синтетические.

| Обзор на macOS | FreeBuds 5i |
| --- | --- |
| ![Главный экран эмулятора Plugbay на macOS](docs/screenshots/overview.webp) | ![Управление FreeBuds 5i на macOS](docs/screenshots/freebuds-5i.webp) |
| CMF Watch Pro 2 | CMF Buds Pro 2 |
| ![Выбор цвета часов на macOS](docs/screenshots/cmf-watch-pro-2.webp) | ![Управление CMF Buds Pro 2 на macOS](docs/screenshots/cmf-buds-pro-2.webp) |

Снимки Linux сделаны в Snowflake 2.0 с Hyprland и Wayland:

| Обзор Linux | Настройки режима эмулятора в Linux |
| --- | --- |
| ![Plugbay в Linux](docs/screenshots/linux-overview.png) | ![Настройки режима эмулятора в Linux](docs/screenshots/linux-emulator-settings.png) |

## Возможности

- Просмотр подключения и заряда с периодическим обновлением в системном режиме.
- Переключение ANC и профилей эквалайзера на поддерживаемых наушниках.
- Синхронизация часов CMF Watch Pro 2 и отправка тестового уведомления.
- Журнал активности с датой и временем; поиск устройств по `Cmd+K` или `Ctrl+K`.
- Светлая и тёмная темы, цвета часов и возможность отключить анимацию устройств.
- Постоянный режим эмулятора в настройках. Выбор сохраняется между запусками.
- Проверка экранов и команд без Bluetooth-адаптера и системных разрешений.

## Устройства

| Устройство | Транспорт | Управление | Проверка |
| --- | --- | --- | --- |
| HUAWEI FreeBuds 5i | Bluetooth Classic RFCOMM, канал 16 | Заряд, ANC, эквалайзер | Тесты протокола и эмулятор; проверка оборудования впереди |
| CMF Buds Pro 2 | Bluetooth Classic RFCOMM, выбор UUID через SDP (семейство B172) | Заряд, ANC, эквалайзер | Тесты протокола и эмулятор; проверка оборудования впереди |
| CMF Watch Pro 2 | BLE GATT, сервис FFF0 | Заряд, время, тестовое уведомление | Тесты протокола и эмулятор; проверка оборудования впереди |
| Эмулятор | Виртуальные устройства внутри процесса | Синтетические показания, управление, цвета и события | Автоматические тесты; адаптер не нужен |

Системный поиск запускается кнопкой **Начать поиск**. Сначала выполните сопряжение наушников в настройках ОС; для часов подтвердите запрос на экране часов. Работа зависит от адаптера, разрешений, Bluetooth-служб системы и прошивки устройства. Настоящее оборудование в этом выпуске ещё не проверено.

## Загрузка и установка

Доступные сборки публикуются на странице [GitHub Releases](https://github.com/Artegonist/Plugbay/releases). В релиз добавляются приложение `.app` для Apple Silicon, архивы Linux для `x86_64` и `aarch64`, а также файл `SHA256SUMS.txt`. Черновые релизы не считаются стабильными.

### macOS · Apple Silicon

Откройте `.dmg` и скопируйте `Plugbay.app` или распакуйте `.zip`. Приложение подписано ad-hoc, без нотариального заверения Apple. Если Gatekeeper блокирует запуск, после загрузки из доверенного источника можно убрать атрибут карантина:

```bash
xattr -cr Plugbay.app
open Plugbay.app
```

В bundle есть описание запроса Bluetooth-разрешения. Для работы системного Bluetooth запускайте приложение из `Plugbay.app`: macOS может не показать тот же запрос разрешения для отдельного бинарного файла из Terminal. Поиск устройств начинается после нажатия кнопки сканирования.

### Linux · x86_64 и ARM64

Скачайте архив для своей архитектуры, распакуйте и установите приложение для текущего пользователя:

```bash
tar -xzf Plugbay-<версия>-linux-<архитектура>.tar.gz
cd Plugbay-<версия>-linux-<архитектура>
./install.sh
```

Для системной установки укажите префикс: `sudo ./install.sh --prefix /usr/local`. В архиве есть приложение, desktop-файл, масштабируемая SVG-иконка, лицензия и документация. При установке пользователя бинарный файл попадает в `~/.local/bin`; добавьте эту папку в `PATH`, если графическая сессия её не использует.

Для системного Bluetooth нужна работающая служба BlueZ и доступ к адаптеру. Plugbay поддерживает Wayland и X11; интерфейс Linux также проверяется в Hyprland. Режиму эмулятора Bluetooth и BlueZ не нужны.

## Режим эмулятора

По умолчанию режим выключен. Откройте **Настройки → Разработка и проверка → Режим эмулятора**. Выбор сохраняется в пользовательском каталоге настроек:

- Linux: `$XDG_CONFIG_HOME/plugbay/settings.toml` или `~/.config/plugbay/settings.toml`.
- macOS: `~/Library/Application Support/plugbay/settings.toml`.

Эмулятор создаёт виртуальные FreeBuds 5i, CMF Buds Pro 2 и CMF Watch Pro 2. Заряд, ANC, эквалайзер, цвет часов и события показывают синтетические данные. Команды остаются внутри эмулятора и не отправляются настоящим устройствам. Активный режим виден в заголовке окна и на панели. Кнопка **Сбросить состояние эмулятора** возвращает начальные значения.

Флаг `--mock` остаётся доступен в командной строке и включает режим при запуске, даже если сохранённая настройка выключена:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

## Командная строка

CLI требует `--mock` и использует отдельный эмулятор в своём процессе. Он не управляет окном приложения или настоящим оборудованием:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- --mock status --json
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc transparency
```

Режимы ANC: `off`, `on` и `transparency`. JSON содержит `text`, `tooltip`, признак `mock` и снимок устройств; его можно использовать, например, в Waybar. Пример пользовательской службы находится в [packaging/linux/plugbay.service](packaging/linux/plugbay.service).

## Разработка

Установите стабильный Rust 1.88 или новее через [rustup](https://rustup.rs/).

### macOS

Установите Xcode Command Line Tools командой `xcode-select --install`. Запустите эмулятор:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

Для системного Bluetooth соберите release-бинарный файл и запустите приложение через `packaging/macos/package.sh`.

### Debian и Ubuntu

Установите Rust и библиотеки для Linux GUI и Bluetooth:

```bash
sudo apt update
sudo apt install build-essential pkg-config libdbus-1-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-0 libx11-dev libx11-xcb-dev libxcursor-dev libxi-dev libxrandr-dev libxcb1-dev libxcb-shm0-dev libxcb-render0-dev libxcb-randr0-dev libxcb-xfixes0-dev bluez
```

Соберите workspace или запустите эмулятор:

```bash
cargo build --workspace --locked
cargo run --locked -p plugbay-ui -- --mock
```

### Проверки

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked -p plugbay-ui
```

CI запускает форматирование, Clippy и тесты на macOS, Linux x86_64 и Linux ARM64. Релизные сборки предназначены для Apple Silicon и двух архитектур Linux. CI использует Rust 1.88.

## Архитектура

- `plugbay-core` — модели и возможности устройств, снимки состояния, команды и события журнала.
- `plugbay-protocols` — разбор пакетов и stateful-драйверы устройств.
- `plugbay-bt` — ограниченный по очереди обработчик команд, виртуальные устройства и системный транспорт: BlueZ в Linux; IOBluetooth для RFCOMM и CoreBluetooth для BLE в macOS.
- `plugbay-ui` — приложение `iced`, настройки и CLI для эмулятора.

В приложение включены Inter и IBM Plex Mono с лицензиями SIL Open Font License. Цвета и отступы описаны в [docs/design.md](docs/design.md), общие значения интерфейса — в [design_tokens.rs](crates/plugbay-ui/src/design_tokens.rs). Пример статической палитры — `examples/bloodsnow.toml`.

Создавайте feature-ветки от `dev1` и открывайте PR в `dev1`. В описании указывайте результаты проверок и уточняйте, использовался эмулятор или настоящее устройство. Для stacked PR укажите базовую feature-ветку.

## Лицензия

Plugbay распространяется по лицензии [GPL-3.0-only](LICENSE).
