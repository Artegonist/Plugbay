# Plugbay
> [!IMPORTANT]
> This project is built with the help of AI. We carefully review and edit the code by hand and do our best to make sure the app works reliably.

> [!NOTE]
> This project is going to be done by 2 people - me, and https://github.com/BuSd777 - shoutout to him

> [!WARNING]
> Plugbay is in early development. Nothing is ready to install yet.

## What is it?
Plugbay is the universal app that will work both on Linux and MacOs. Goal of Plugbay is to make "The device hub" that will let anybody to add and controll almost any periferal devices (headphones, earbuds, smart watches, keyboards, LED, etc) from supported list. Also the plan is to make it easy to add your own specific device to supported list.

## What is planned first for native support?
The first devices to be supported will be:
1. CMF buds pro 2
2. Freebuds 5i
3. CMF watch pro 2

## Разработка

Центр управления Bluetooth-устройствами для macOS и Linux. Сейчас готов первый этап: каркас Cargo, палитры из Figma и работающий предпросмотр на демонстрационных данных.

```bash
cargo run -- --mock
```

Откройте карточку FreeBuds, выберите режим ANC и вернитесь через «Обзор». Логотип и стрелка внизу сворачивают боковую панель. Кнопка «Сменить тему» внизу обзора переключает оформление до закрытия окна. Дата, события и устройства взяты из макета. Строки «Активность», «Настройки», «Добавить» и быстрые действия пока служат для просмотра. Детали устройства показаны упрощённо.

Радиосвязь и кодеки ещё не подключены. Без `--mock` приложение сообщает об этом и завершается с ошибкой. Каждый процесс создаёт свой набор данных в памяти. Команда из терминала не управляет другим процессом, наушниками или часами.

## Структура

- `crates/plugbay-core` — идентификаторы, модели, события и хранилище снимков на `tokio::sync::watch`.
- `crates/plugbay-protocols` — отдельные модули Huawei FreeBuds 5i, CMF Buds 2 Pro (B172), CMF Watch 2 Pro. Пока определены только префиксы и константы из задания. Зависимостей от ОС нет.
- `crates/plugbay-bt` — отдельные контракты `BleTransport` и `RfcommTransport`, локальный `MockTransport` на уровне устройства. План: BLE через btleplug (BlueZ/CoreBluetooth), Classic RFCOMM через bluer на Linux и IOBluetooth на macOS; канал 16 для FreeBuds, SDP для CMF Buds.
- `crates/plugbay-ui` — один бинарный файл `plugbay`, CLI и опциональное окно iced 0.14. Графика использует tiny-skia на CPU с поддержкой Wayland и X11. Vulkan не требуется. В виртуальной машине нужны рабочий графический сеанс и библиотека соответствующего оконного протокола. Для самого Hyprland может потребоваться ускорение 3D.

[Отчёт по Figma и Snowflake-dots](docs/design.md) · [Токены](crates/plugbay-ui/src/design_tokens.rs) · [Лицензия](LICENSE)

## Debian 13 Trixie

Используйте актуальную стабильную версию Rust через rustup (для iced 0.14 требуется Rust 1.88 или новее). Пакет rustc из базового выпуска Trixie старше. После установки rustup выберите `rustup default stable`. Для компиляции, шрифта и запуска окна в минимальной графической системе:

```bash
sudo apt update
sudo apt install --no-install-recommends build-essential ca-certificates curl pkg-config libwayland-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-client0 libwayland-cursor0 libx11-6 libx11-xcb1 libxcursor1 libxi6 libxrandr2 libxcb1 libxcb-shm0 libxcb-render0 libxcb-randr0 libxcb-xfixes0 fonts-inter
cargo build --workspace --locked
cargo run --locked -- --mock
```

Для системного Bluetooth и подготовки к сборке реального транспорта:

```bash
sudo apt install bluez libbluetooth-dev libdbus-1-dev libdbus-1-3 pkg-config
systemctl status bluetooth.service
getent group bluetooth
id -nG
```

Права доступа к BlueZ определяют системная шина D-Bus и локальная политика. Если доступ разрешён через группу `bluetooth` и пользователя в ней нет, после проверки существования группы выполните `sudo usermod -aG bluetooth "$USER"` и заново войдите в сеанс. Членство в группе не заменяет работающий адаптер и службу BlueZ. Для демонстрации права Bluetooth не нужны. Запускайте Plugbay от обычного пользователя.

### CLI, Waybar и привязки Hyprland

Вариант без GUI не требует графического сеанса. Для компиляции на минимальном образе достаточно Rust, `build-essential` и `ca-certificates` с доступом к зависимостям Cargo.

```bash
cargo run --locked --no-default-features -- --mock status --json
cargo run --locked --no-default-features -- --mock anc transparency
```

После установки бинарного файла в PATH команды `plugbay --mock status --json` и `plugbay --mock anc off` выводят по одному JSON-объекту. Режимы: `off`, `on`, `transparency`. Поля `text` и `tooltip` предназначены для Waybar, `mock` явно отмечает симуляцию, `null` означает отсутствие данных о заряде. Для Polybar можно вывести `plugbay --mock status --json | jq -r .text` (пакет `jq`).

Добавьте `custom/plugbay` в `modules-right` рядом с `bluetooth` и опишите модуль в `~/.config/waybar/config.jsonc`:

```json
{
  "custom/plugbay": {
    "exec": "plugbay --mock status --json",
    "return-type": "json",
    "interval": 30,
    "on-click": "plugbay --mock"
  }
}
```

Пример для `~/.config/hypr/hyprland.conf` с синтаксисом Snowflake-dots:

```ini
bind = $mainMod SHIFT, B, exec, plugbay --mock
```

### Пакет и systemd пользователя

Метаданные cargo-deb находятся в [манифесте UI](crates/plugbay-ui/Cargo.toml). Собирайте пакет на Debian из корня репозитория:

```bash
sudo apt install dpkg-dev binutils
cargo install cargo-deb --locked
cargo deb -p plugbay-ui
```

Установите полученный пакет из `target/debian/`. [Пример юнита](packaging/linux/plugbay.service) открывает демонстрационное окно при входе в графический сеанс, поддерживающий `graphical-session.target` (например, Hyprland под UWSM). Менеджеру пользователя должны быть доступны `WAYLAND_DISPLAY` или `DISPLAY`. Пакет кладёт пример в `/usr/share/doc/plugbay/examples/`. Автозапуск включается вручную после установки `/usr/bin/plugbay`:

```bash
install -Dm644 packaging/linux/plugbay.service "$HOME/.config/systemd/user/plugbay.service"
systemctl --user daemon-reload
systemctl --user enable --now plugbay.service
```

Для отключения: `systemctl --user disable --now plugbay.service`.

## macOS

Установите Command Line Tools (`xcode-select --install`), стабильный Rust через rustup и шрифт [Inter](https://rsms.me/inter/) с начертаниями Regular, Medium, Semi Bold и Bold. Без Inter внешний вид зависит от системных шрифтов. Для обычного предпросмотра достаточно `cargo run -- --mock`. Чтобы собрать локальный пакет приложения:

```bash
cargo build --release --locked -p plugbay-ui
app="target/Plugbay.app/Contents"
mkdir -p "$app/MacOS"
install -m755 target/release/plugbay "$app/MacOS/plugbay"
install -m644 packaging/macos/Info.plist "$app/Info.plist"
plutil -lint "$app/Info.plist"
codesign --force --sign - target/Plugbay.app
open -n target/Plugbay.app --args --mock
```

В [Info.plist](packaging/macos/Info.plist) задан `NSBluetoothAlwaysUsageDescription` для будущего доступа к Bluetooth. При запуске через Cargo отдельный plist автоматически не подключается. В демонстрации запроса разрешений нет. Подпись локальная, пакет не проходил нотариальное заверение Apple.

## Оформление

Linux: `$XDG_CONFIG_HOME/plugbay/theme.toml`, по умолчанию `~/.config/plugbay/theme.toml`. Относительный XDG_CONFIG_HOME игнорируется. macOS: `~/Library/Application Support/plugbay/theme.toml`. Файл читается при старте окна. При отсутствии файла применяется тёмная тема из Figma, при ошибке выдаётся предупреждение и загружаются встроенные значения.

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

Поддерживаются `mode = "light"` или `"dark"` и частичные таблицы `[dark]`, `[light]`. Имена цветов соответствуют блоку `palettes!` в исходнике токенов. Формат — `#RRGGBB`. В макете `primary` отвечает за фон «Добавить», `highlight` за заполнение батареи, `accent` за обводки иконок поиска. Цвета меняются независимо. Для палитры Snowflake скопируйте [bloodsnow.toml](examples/bloodsnow.toml) по пути темы. Если файл уже существует, сначала сохраните его копию.

## Проверка

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
cargo test --locked -p plugbay-ui --no-default-features
cargo clippy --workspace --all-targets --locked -- -D warnings
```
