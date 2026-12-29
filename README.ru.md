<div align="center">

![Plugbay для macOS и Linux — CMF Watch Pro 2, CMF Buds Pro 2 и Nothing Ear](docs/screenshots/plugbay.webp)

[English](README.md) · **Русский**

**[Скачать для Mac ↗](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.dmg)** &nbsp; · &nbsp; [Linux](#linux) &nbsp; · &nbsp; [Что нового](https://github.com/Artegonist/Plugbay/releases/tag/v0.1.0) &nbsp; · &nbsp; [Исходный код](https://github.com/Artegonist/Plugbay/tree/v0.1.0)

</div>

Plugbay объединяет наушники, гарнитуры и часы в одном окне. Посмотрите заряд каждого наушника и кейса, переключите режим шумоподавления или выберите пресет эквалайзера. Интерфейс на русском языке.

[Установка](#загрузка-и-установка) · [Каталог устройств](#устройства) · [Эмулятор](#режим-эмулятора) · [Сборка из исходников](#разработка)

| CMF Buds Pro 2 | HUAWEI FreeBuds 5i |
| :---: | :---: |
| ![Кейс CMF и управление шумоподавлением](docs/screenshots/cmf-buds-pro-2.webp) | ![Заряд левого и правого наушников, кейса и пресеты эквалайзера](docs/screenshots/freebuds-5i.webp) |

<details>
<summary>Ещё четыре снимка: обзор, часы, компактное окно и восстановление связи</summary>

| Обзор | CMF Watch Pro 2 |
| :---: | :---: |
| ![Обзор и список устройств](docs/screenshots/overview.webp) | ![Выбор цвета ремешка часов](docs/screenshots/cmf-watch-pro-2.webp) |

| Компактное окно · 640 × 520 | Повторное подключение |
| :---: | :---: |
| ![Управление CMF в узком окне](docs/screenshots/compact-cmf.webp) | ![Восстановление после разрыва связи в эмуляторе](docs/screenshots/emulator-disconnected.webp) |

</details>

*Снимки сделаны на macOS в режиме эмулятора. Показания на экранах виртуальные.*

## Загрузка и установка

| Plugbay 0.1.0 | Скачать |
| --- | --- |
| macOS · Apple Silicon | [DMG](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.dmg) · [ZIP](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.zip) · [TAR.GZ](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-macos-aarch64.tar.gz) |
| Linux | [x86_64](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-linux-x86_64.tar.gz) · [ARM64](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/Plugbay-0.1.0-linux-aarch64.tar.gz) |
| Контрольные суммы | [SHA256SUMS.txt](https://github.com/Artegonist/Plugbay/releases/download/v0.1.0/SHA256SUMS.txt) |

### macOS

Откройте DMG, перенесите **Plugbay.app** в **Программы** и запустите оттуда. У приложения локальная подпись ad-hoc, без нотариального заверения Apple. Если macOS заблокирует запуск, сверьте контрольную сумму файла и разрешите открытие в разделе **Системные настройки → Конфиденциальность и безопасность**.

### Linux

Распакуйте архив для своей архитектуры и запустите установщик. Например, для x86_64:

```sh
tar -xzf Plugbay-0.1.0-linux-x86_64.tar.gz
cd Plugbay-0.1.0-linux-x86_64
./install.sh
```

Установщик помещает `plugbay` в `~/.local/bin`. Для системной установки выполните `sudo ./install.sh --prefix /usr/local`. Для Bluetooth нужны BlueZ и доступ к адаптеру. Приложение собирается для Wayland и X11. Интерфейс Linux ещё нужно проверить на реальном оборудовании.

### Первое подключение

1. Подключите наушники в системных настройках Bluetooth.
2. В Plugbay оставьте **Режим эмулятора** выключенным и нажмите **Начать поиск**. Разрешите доступ к Bluetooth, если система его запросит.
3. Выберите устройство. Если подключаете CMF Watch Pro 2, подтвердите сопряжение на часах.

Для поиска нажмите `⌘ K` или `Ctrl K`. Модель можно вращать мышью, а у FreeBuds 5i и CMF Buds Pro 2 — открыть кейс и увидеть, как поднимаются наушники. Интерфейс подстраивается под размер окна вплоть до 640 × 520. В настройках можно сменить тему и уменьшить движение. При программном рендеринге вместо 3D отображаются статичные изображения.

В ветке разработки поиск работает вместе с фильтрами категории и подключения. Можно вводить слова в любом порядке и опускать знаки в названии: `sony xm5`, `WH1000XM5`. Список сортируется по подключению, имени или минимальному заряду наушников. Заряд каждого наушника и кейса виден сразу в списке; после просмотра устройства поиск сохраняется при возвращении.

| Поиск и фильтры · ветка разработки | Компактный список · 640 × 520 |
| :---: | :---: |
| ![Семь профилей Soundcore, фильтр подключения и сортировка по имени](docs/screenshots/devices-filtered.webp) | ![Устройства с сортировкой по заряду и показаниями наушников и кейса](docs/screenshots/compact-devices.webp) |

## Устройства

> **Проверка на реальных наушниках.** На Mac с **HUAWEI FreeBuds 5i** удалось прочитать заряд обоих наушников и кейса, режим ANC и пресет эквалайзера. Изменение настроек и другие модели на оборудовании пока не проверяли. [Как повторить проверку](docs/backend.md#freebuds-5i).

В эмуляторе ветки разработки доступны все **75 Bluetooth-профилей** из [каталога](crates/plugbay-core/src/devices.rs). Опубликованные сборки **0.1.0** содержат 73 профиля; **Soundcore Q20i и Space One** пока добавлены только в исходники. Драйверы экспериментальные. Доступные команды зависят от модели и прошивки. У родственных устройств может быть общая 3D-модель.

| Семейство | Профилей | Подключение | Возможности |
| --- | ---: | --- | --- |
| HUAWEI FreeBuds, FreeClip, FreeLace и HONOR Earbuds | 26 | RFCOMM, канал 1 или 16 | Заряд, ANC и эквалайзер в зависимости от модели |
| Nothing Ear, Headphone и CMF Buds, Headphone, Neckband | 14 | RFCOMM, NT Link | Заряд, ANC и пресеты в зависимости от модели |
| CMF Watch Pro 2 | 1 | BLE GATT, FFF0 | Заряд, синхронизация времени, тестовое уведомление |
| Sony WH-1000XM4/5/6, WH-CH520/720N | 5 | RFCOMM, MDR v1/v2 | Заряд, ANC и эквалайзер по возможностям драйвера и устройства |
| Samsung Galaxy Buds | 13 | RFCOMM, два варианта SPP | Заряд, у части моделей — ANC |
| Soundcore Q20i, Life Q30, Space One, Space One Pro, Space 2, Liberty 4 Pro и Liberty 5 | 7 | RFCOMM | Заряд, ANC |
| OPPO Enco Air3 Pro, Redmi Buds 5, EarFun Air Pro 4 | 3 | RFCOMM | Заряд, ANC |
| Bose QC35, QC45 и QuietComfort Headphones | 3 | RFCOMM, канал 8 | Заряд, режимы шумоподавления конкретной модели |
| JBL TUNE230NC TWS, Wave Buds 2 и TOZO NC9 Pro | 3 | BLE GATT | Заряд, ANC. Заряд кейса TOZO недоступен |

**USB HID** работает отдельно от каталога Bluetooth. Plugbay показывает только заряд совместимых USB-гарнитур и приёмников через [HeadsetControl](https://github.com/Sapd/HeadsetControl). В macOS установите `brew install sapd/headsetcontrol/headsetcontrol` и повторите поиск. В Linux нужен `headsetcontrol` в `PATH` и доступ к HID. Без утилиты Bluetooth работает как обычно. Интеграцию проверяли на тестовом устройстве HeadsetControl 4.4.0.

## Часы через телефон · экспериментально

В ветке разработки доступны два способа передачи истории. На **Android** синхронизируйте **CMF Watch Pro 2 в Gadgetbridge**, сделайте **Database export** базы активности, перенесите SQLite-файл и откройте **С телефона → Импортировать .db / .json**. Полный ZIP с настройками не нужен. Отдельного Android-компаньона пока нет.

Для **iPhone** добавлен [Plugbay Companion](mobile/ios/README.md): выбранный источник Apple Health, шаги, пульс и сон за семь дней, QR-подключение и отправка в Plugbay по локальному HTTPS. На компьютере: **С телефона → Подключить телефон**, на телефоне — сканировать QR, выбрать источник и отправить историю. Можно сохранить JSON и перенести его вручную. Приложение нужно собрать и подписать в Xcode; в App Store оно не опубликовано.

Для собственной iOS-сборки **FMC Companion** есть [установщик вкладки Plugbay](integrations/fmc/README.md). Вкладка читает Apple Health самостоятельно: она не добавляет FMC загрузку измерений с часов. Историю сначала должно записать в Apple Health приложение часов. Это дополнение к исходникам, а не функция опубликованного FMC.

История хранится локально с датами измерений, повторная отправка не удваивает шаги. Через HealthKit заряд и команды недоступны; записанный заряд можно получить из Gadgetbridge. Отправка с iPhone пока только по кнопке при открытом приложении. Сборка без подписи и программные тесты прошли, реальные телефон и часы ещё не проверены. [Подключение, формат и ограничения](docs/watch-phone-bridge.md).

| История Gadgetbridge · пример в эмуляторе | Компактное окно · 640 × 520 |
| :---: | :---: |
| ![Экспериментальная история часов с датами измерений](docs/screenshots/phone.webp) | ![Показания часов в компактном окне](docs/screenshots/compact-phone.webp) |

## Режим эмулятора

По умолчанию режим выключен. Откройте **Настройки → Режим эмулятора**. Выбор сохраняется в пользовательском каталоге настроек:

- Linux: `$XDG_CONFIG_HOME/plugbay/settings.toml` или `~/.config/plugbay/settings.toml`.
- macOS: `~/Library/Application Support/plugbay/settings.toml`.

Эмулятор создаёт виртуальное устройство для каждого Bluetooth-профиля из каталога. Заряд, ANC, эквалайзер, цвет часов и события показывают синтетические данные. Команды остаются внутри эмулятора и не отправляются настоящим устройствам. Активный режим виден в заголовке окна и на панели. Сброс эмулятора возвращает начальные значения.

В деталях устройства доступны **Сценарии эмулятора**: задержка ответа на две секунды, таймаут и разрыв связи. Во время проверки управление этим устройством заблокировано до завершения ответа. После таймаута или разрыва нажмите **Подключить**, чтобы проверить восстановление сессии. Эти сценарии не проверяют Bluetooth/HID macOS и совместимость с физическим оборудованием.

При [запуске из исходников](#разработка) флаг `--mock` включает эмулятор независимо от сохранённой настройки:

```bash
cargo run --locked -p plugbay-ui -- --mock
```

## Командная строка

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

## Разработка

Установите Rust 1.88 или новее через [rustup](https://rustup.rs/). Для сборки опубликованной версии скачайте исходники по тегу:

```sh
git clone --branch v0.1.0 https://github.com/Artegonist/Plugbay.git
cd Plugbay
```

[Адаптер Bluetooth](docs/backend.md) · [Интерфейс](docs/design.md) · [Инструменты для 3D и снимков](tools/README.md)

### Сборка на macOS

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

CI запускает форматирование, Clippy и тесты на macOS, Linux x86_64 и Linux ARM64. CI использует Rust 1.88. Проверка общего бэкенда без нативного Bluetooth:

```bash
cargo test --locked -p plugbay-bt --no-default-features
cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter
```

Для снимков настоящего окна и проверки крышки по фазам — [tools/README.md](tools/README.md). Эти инструменты включаются отдельной функцией `capture`; обычная сборка их не содержит.

## Архитектура

- `plugbay-core` — модели и возможности устройств, снимки состояния, команды и события журнала.
- `plugbay-protocols` — разбор пакетов и stateful-драйверы устройств.
- `plugbay-history` — экспериментальный импорт Gadgetbridge/Companion и локальное хранение истории часов.
- `plugbay-sync` — включаемый локальный HTTPS-приёмник с QR-подключением телефона.
- `mobile/apple` и `mobile/ios` — общий модуль HealthKit и самостоятельный Plugbay Companion; `integrations/fmc` встраивает тот же экран в FMC.
- `plugbay-bt` — ограниченный по очереди обработчик команд, подтверждение завершения, виртуальные устройства и заменяемый адаптер. Функция `native` подключает BlueZ в Linux, IOBluetooth для RFCOMM и CoreBluetooth для BLE в macOS.
- `plugbay-ui` — приложение `iced`, настройки, CLI эмулятора и проверки файлов истории.

В приложение включены Inter и IBM Plex Mono с лицензиями SIL Open Font License. Цвета и отступы описаны в [docs/design.md](docs/design.md), общие значения интерфейса — в [design_tokens.rs](crates/plugbay-ui/src/design_tokens.rs). Пример статической палитры — `examples/bloodsnow.toml`.

Создавайте feature-ветки от `dev1` и открывайте PR в `dev1`. В описании указывайте результаты проверок и уточняйте, использовался эмулятор или настоящее устройство. Для stacked PR укажите базовую feature-ветку.

В разработке Plugbay используются инструменты ИИ. Участники проекта проверяют и редактируют код.

## Лицензия

Plugbay распространяется по лицензии [GPL-3.0-only](LICENSE).
