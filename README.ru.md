<div align="center">

![Plugbay для macOS и Linux · CMF Watch Pro 2, REDMI Buds 8 Pro и наушники Sony](docs/screenshots/plugbay.webp)

[English](README.md) &nbsp; / &nbsp; **Русский** &nbsp; · &nbsp; [Что нового в 0.2.0](https://github.com/Artegonist/Plugbay/releases/tag/v0.2.0) &nbsp; · &nbsp; [Каталог устройств](#каталог-устройств) &nbsp; · &nbsp; [Сборка](#разработка)

### Наушники, гарнитуры и часы в одном окне

Проверьте заряд наушников и кейса, настройте шумоподавление или эквалайзер.<br>Plugbay работает на macOS и Linux. Интерфейс на русском языке.

<a href="https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.dmg"><img width="30%" src="docs/screenshots/macos.png" alt="Скачать для macOS · Apple Silicon · DMG"></a>&nbsp;&nbsp;<a href="https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-x86_64.tar.gz"><img width="30%" src="docs/screenshots/linux-x86_64.png" alt="Скачать для Linux · x86_64 · TAR.GZ"></a>&nbsp;&nbsp;<a href="https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-aarch64.tar.gz"><img width="30%" src="docs/screenshots/linux-arm64.png" alt="Скачать для Linux · ARM64 · TAR.GZ"></a>

[Установка](#установка) &nbsp; · &nbsp; [Все файлы](https://github.com/Artegonist/Plugbay/releases/tag/v0.2.0) &nbsp; · &nbsp; [SHA-256](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/SHA256SUMS.txt) &nbsp; · &nbsp; [Попробовать без устройств](#режим-эмулятора)

![Настройка шумоподавления REDMI в светлой теме и часы CMF в тёмной теме](docs/screenshots/desktop.webp)

<sub>Два компактных окна 640 × 520 на macOS. На всех снимках показаны данные эмулятора.</sub>

</div>

## Что нового в 0.2.0

У **REDMI Buds 8 Pro** появился собственный профиль. Выберите один из 20 уровней шумоподавления или нажмите **«Авто»**, чтобы наушники сами подстроились под окружающий шум. У прозрачности три режима: **«Обычный»**, **«Голоса»** и **«Окружение»**. Доступные настройки зависят от прошивки.

Нажмите <kbd>⌘ K</kbd> или <kbd>Ctrl K</kbd>, введите `redmi 8` и нажмите <kbd>Enter</kbd>, чтобы открыть первый результат. В боковой панели теперь видны миниатюры устройств, а по отдельным шкалам заряда сразу понятно, какой наушник пора положить в кейс.

[![Обзор Plugbay: открытый кейс REDMI, три шкалы заряда, ползунок шумоподавления и список подключённых устройств](docs/screenshots/overview.webp)](docs/screenshots/overview.webp)

<details>
<summary><b>Галерея</b> · Эквалайзер, поиск, компактное окно и другие устройства</summary>

| HUAWEI FreeBuds 5i · эквалайзер | Sony WH-1000XM5 · шумоподавление |
| :---: | :---: |
| ![Пресеты FreeBuds](docs/screenshots/freebuds-5i.webp) | ![Управление шумом Sony](docs/screenshots/sony-xm5.webp) |
| **Soundcore · поиск и фильтры** | **Компактный список · по заряду** |
| ![Семь результатов поиска](docs/screenshots/devices-filtered.webp) | ![Сортировка по заряду](docs/screenshots/compact-devices.webp) |
| **CMF Buds Pro 2 · светлая тема** | **CMF Watch Pro 2 · тёмная тема** |
| ![Кейс CMF и эквалайзер](docs/screenshots/cmf-buds-pro-2.webp) | ![Выбор ремешка часов](docs/screenshots/cmf-watch-pro-2.webp) |

Потяните мышью за 3D-модель, чтобы повернуть её. При открытии кейса REDMI Buds 8 Pro, FreeBuds 5i и CMF Buds Pro 2 наушники поднимаются из гнёзд. В **«Настройках»** можно сменить тему и отключить анимацию. При программном рендеринге вместо 3D отображаются статичные изображения.

[Все снимки →](docs/screenshots)

</details>

## Установка

**macOS · Apple Silicon** — откройте [DMG](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.dmg), перенесите **Plugbay.app** в **«Программы»** и запустите оттуда. У приложения локальная подпись ad hoc, без нотариального заверения Apple. Если macOS блокирует запуск, сверьте [контрольную сумму](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/SHA256SUMS.txt) и разрешите открытие в **«Системные настройки → Конфиденциальность и безопасность»**. Другие форматы: [ZIP](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.zip) · [TAR.GZ](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-macos-aarch64.tar.gz).

**Linux · Wayland или X11** — скачайте архив для [x86_64](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-x86_64.tar.gz) или [ARM64](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-0.2.0-linux-aarch64.tar.gz). В папке с архивом выполните:

```sh
tar -xzf "Plugbay-0.2.0-linux-$(uname -m).tar.gz"
cd "Plugbay-0.2.0-linux-$(uname -m)"
./install.sh
```

Запустите Plugbay из меню приложений или командой `~/.local/bin/plugbay`. Для установки в систему используйте `sudo ./install.sh --prefix /usr/local`. Для Bluetooth нужны BlueZ и доступ к адаптеру, для выбора файлов — XDG Desktop Portal с модулем GTK, GNOME или KDE.

### Первое подключение

1. Выполните сопряжение в системных настройках Bluetooth. Для REDMI Buds 8 Pro откройте кейс и подключите наушники к компьютеру.
2. Оставьте **«Режим эмулятора»** выключенным. Нажмите **«Начать поиск»** и разрешите доступ к Bluetooth, если система об этом попросит.
3. Выберите устройство и нажмите **«Подключить»**. Для CMF Watch Pro 2 подтвердите сопряжение на часах.

## Каталог устройств

В эмуляторе доступны **77 профилей Bluetooth**. Подключение реальных устройств пока экспериментальное. Набор команд зависит от модели и прошивки. У родственных моделей может быть общая иллюстрация.

> **Проверено на устройстве:** на Mac с HUAWEI FreeBuds 5i удалось прочитать заряд обоих наушников и кейса, режим шумоподавления и пресет эквалайзера. Запись настроек, другие модели и интерфейс Linux ещё нужно проверить на оборудовании. [Как повторить проверку →](docs/backend.md#freebuds-5i)

<details>
<summary><b>Все 77 профилей</b> · Модели, протоколы и доступные функции</summary>

| Семейство | Профили | Подключение | Функции |
| --- | ---: | --- | --- |
| HUAWEI FreeBuds, FreeClip, FreeLace · HONOR Earbuds | 26 | RFCOMM 1 или 16 | Заряд, ANC и эквалайзер по модели |
| Nothing Ear, Headphone · CMF Buds, Headphone, Neckband | 14 | RFCOMM · NT Link | Заряд, ANC и эквалайзер по модели |
| Samsung Galaxy Buds | 13 | RFCOMM · SPP | Заряд, на части моделей ANC |
| Soundcore Q20i, Life Q30, Space One, Space One Pro, Space 2, Liberty 4 Pro и Liberty 5 | 7 | RFCOMM | Заряд и ANC |
| Sony WH-1000XM4/5/6, WH-CH520/720N | 5 | RFCOMM · MDR v1/v2 | Заряд, ANC и эквалайзер по модели |
| Bose QC35, QC45 и QuietComfort Headphones | 3 | RFCOMM 8 | Заряд и режимы шума по модели |
| JBL TUNE230NC TWS, Wave Buds 2 · TOZO NC9 Pro | 3 | BLE GATT | Заряд и ANC, без заряда кейса TOZO |
| Redmi Buds 5 и REDMI Buds 8 Pro | 2 | RFCOMM · RCSP | Заряд и ANC, тонкая настройка только у 8 Pro |
| OPPO Enco Air3 Pro · EarFun Air Pro 4 | 2 | RFCOMM | Заряд и ANC |
| realme Buds Air 8 Pro | 1 | RFCOMM · realme Link / TL | Заряд L/R/кейса, ANC, игровой режим, выбор SBC/AAC/LHDC V5 и двойные/тройные тапы в окне и Menu Bar; [аппаратная проверка и API](docs/realme.md) |
| CMF Watch Pro 2 | 1 | BLE GATT · FFF0 | Заряд, сверка времени, тестовое уведомление |

[Полный список моделей и их идентификаторы](crates/plugbay-core/src/devices.rs) · [Драйверы](crates/plugbay-protocols/src)

</details>

<details>
<summary><b>USB-гарнитуры и приёмники</b> · Чтение заряда через HeadsetControl</summary>

USB HID работает отдельно от каталога Bluetooth. Установите [HeadsetControl](https://github.com/Sapd/HeadsetControl) и повторите поиск. Для macOS: `brew install sapd/headsetcontrol/headsetcontrol`. В Linux добавьте `headsetcontrol` в `PATH` и разрешите доступ к HID. Интеграция проверена на виртуальном устройстве HeadsetControl 4.4.0.

</details>

## Режим эмулятора

На пустом экране обзора нажмите **«Попробовать эмулятор»** или включите **«Настройки → Режим эмулятора»**. Plugbay запомнит выбор. Эмулятор использует вымышленные показания и не отправляет команды реальным устройствам Bluetooth и USB.

- Введите `sony xm5` или `WH1000XM5`, выберите категорию и состояние подключения. Список можно отсортировать по имени, подключению или минимальному заряду.
- В карточке устройства откройте **«Сценарии эмулятора»**. Попробуйте двухсекундную задержку, тайм-аут или разрыв связи. Для повторного подключения нажмите **«Подключить»**.
- Верните исходные значения через **«Настройки → Сбросить показания»**. Для поиска реальных устройств и импорта истории часов выключите эмулятор.

## История часов с телефона

**Экспериментальная функция.** В разделе **«С телефона»** измерения хранятся на компьютере вместе с датами. Повторная отправка одного снимка не удваивает шаги. Передачу с настоящих телефонов и часов пока не проверяли.

| Источник | Как перенести историю |
| --- | --- |
| **Android · Gadgetbridge** | Синхронизируйте CMF Watch Pro 2, сделайте **Database export** и скопируйте файл SQLite на компьютер. Выберите **«Импортировать .db / .json»**. Полный ZIP с настройками не нужен. Отдельного приложения для Android пока нет. |
| **iPhone · Apple Health** | Соберите и подпишите [Plugbay Companion для iOS 17+](mobile/ios/README.md) в Xcode. Подключите устройства к одной локальной сети. Нажмите **«Подключить телефон»**, отсканируйте QR-код, выберите источник в «Здоровье» и отправьте шаги, пульс и сон за семь дней. Доступен и экспорт JSON. |

На iPhone передача идёт по кнопке через локальное HTTPS-соединение при открытом приложении. Сначала приложение часов должно записать измерения в «Здоровье». HealthKit не передаёт заряд и команды часов. Историю заряда можно получить из Gadgetbridge. Для собственной сборки FMC есть [вкладка Plugbay](integrations/fmc/README.md), которая читает данные из «Здоровья».

[Исходники Companion в ZIP](https://github.com/Artegonist/Plugbay/releases/download/v0.2.0/Plugbay-Companion-0.2.0-source.zip) · [Настройка и ограничения](docs/watch-phone-bridge.md) · [Экран истории](docs/screenshots/phone.webp)

## Разработка

Установите [Rust 1.88+](https://rustup.rs/) и зависимости для вашей системы из списка ниже. Запуск эмулятора из исходников релиза:

```sh
git clone --branch v0.2.0 https://github.com/Artegonist/Plugbay.git
cd Plugbay
cargo run --locked -p plugbay-ui -- --mock
```

<details>
<summary><b>Зависимости и сборка пакетов</b> · macOS, Debian и Ubuntu</summary>

**Apple Silicon** · Установите Xcode Command Line Tools: `xcode-select --install`. Для работы с Bluetooth запустите готовое приложение из `dist/`.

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
<summary><b>Командная строка</b> · Статус в JSON, управление шумом и файлы истории</summary>

Команды `status` и `anc` требуют `--mock` и используют отдельный эмулятор в своём процессе. Они не управляют окном приложения или настоящим оборудованием:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- --mock status --json
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc transparency
cargo run --locked -p plugbay-ui --no-default-features -- --mock anc off --device mock-ear-a
```

Режимы ANC: `off`, `on` и `transparency`. JSON содержит `text`, `tooltip`, признак `mock` и снимок устройств; его можно использовать, например, в Waybar. Пример пользовательской службы находится в [packaging/linux/plugbay.service](packaging/linux/plugbay.service).

Экспериментальная проверка файлов Gadgetbridge и Companion работает без `--mock`, Bluetooth и сохранения истории:

```bash
cargo run --locked -p plugbay-ui --no-default-features -- gadgetbridge /path/to/Gadgetbridge.db --json
cargo run --locked -p plugbay-ui --no-default-features -- companion /path/to/Plugbay-history.json --json
```

JSON содержит `experimental: true`, сводки измерений и их даты без адресов часов.

Путь к настройкам интерфейса: `~/Library/Application Support/plugbay/settings.toml` (macOS), `$XDG_CONFIG_HOME/plugbay/settings.toml` или `~/.config/plugbay/settings.toml` (Linux).

</details>

<details>
<summary><b>Проверки</b> · Тесты Rust и адаптер без Bluetooth</summary>

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --locked -p plugbay-bt --no-default-features
cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter
```

CI запускает проверки с Rust 1.88 на macOS, Linux x86_64 и Linux ARM64. Функция `capture` нужна для съёмки окна и не входит в обычные релизные сборки.

</details>

<details>
<summary><b>Архитектура и участие в разработке</b></summary>

- `plugbay-core` — модели и возможности устройств, снимки состояния, команды и события журнала.
- `plugbay-protocols` — разбор пакетов и драйверы с сохранением состояния.
- `plugbay-history` — экспериментальный импорт Gadgetbridge/Companion и локальное хранение истории часов.
- `plugbay-sync` — включаемый локальный HTTPS-приёмник с QR-подключением телефона.
- `mobile/apple` и `mobile/ios` — общий модуль HealthKit и самостоятельный Plugbay Companion; `integrations/fmc` встраивает тот же экран в FMC.
- `plugbay-bt` — обработчик команд с ограниченной очередью, подтверждение завершения, виртуальные устройства и заменяемый адаптер. Функция `native` подключает BlueZ в Linux, IOBluetooth для RFCOMM и CoreBluetooth для BLE в macOS.
- `plugbay-ui` — приложение `iced`, настройки, CLI эмулятора и проверки файлов истории.

В приложение включены Inter и IBM Plex Mono с лицензиями SIL Open Font License. Цвета и отступы описаны в [docs/design.md](docs/design.md), общие значения интерфейса — в [design_tokens.rs](crates/plugbay-ui/src/design_tokens.rs). Пример статической палитры — `examples/bloodsnow.toml`.

Создавайте feature-ветки от `dev1` и открывайте PR в `dev1`. В описании указывайте результаты проверок и уточняйте, использовался эмулятор или настоящее устройство. Для stacked PR укажите базовую feature-ветку.

В разработке Plugbay используются инструменты ИИ. Участники проекта проверяют и редактируют код.

</details>

---

<div align="center">

[Bluetooth](docs/backend.md) &nbsp; · &nbsp; [Дизайн](docs/design.md) &nbsp; · &nbsp; [3D и снимки](tools/README.md) &nbsp; · &nbsp; [GPL-3.0-only](LICENSE)

</div>
