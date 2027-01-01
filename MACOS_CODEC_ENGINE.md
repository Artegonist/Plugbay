# macOS Menu Bar и HD-кодеки

Ветка: `feat/macos-menubar-codec-engine`. Требуются macOS 14.2+, Apple Silicon, полный Xcode, Rust ≥ 1.88.
Нативные исходники полностью изолированы в `platform/macos`. Новых зависимостей Cargo нет.
Linux/Windows и CLI без `gui` не запускают SwiftPM и не линкуют CoreAudio/IOBluetooth.

## Сборка и запуск

```sh
cd /Users/ila/Dev/Plugbay
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
cargo build --release --locked -p plugbay-ui --target aarch64-apple-darwin
BINARY=target/aarch64-apple-darwin/release/plugbay packaging/macos/package.sh
open dist/Plugbay.app
```

`build.rs` собирает SwiftUI Menu Bar и энкодеры из исходников; runtime-загрузок движка нет.
`cargo run -p plugbay-ui -- --mock` запускает меню в эмуляторе, без физического HD-подключения.
Основное окно и Menu Bar используют один Rust Controller через ограниченные stdin/stdout-очереди.
Swift не создаёт второй менеджер заряда/ANC. Свежий snapshot заменяет ожидающий старый.

Артефакты: `dist/Plugbay.app`, ZIP, DMG, TAR.GZ. Помощник находится в
`Contents/Helpers/PlugbayMenuBar.app`. Сборка подписана ad-hoc, не нотарифицирована.
Для распространения с устойчивыми TCC-разрешениями нужен Developer ID.

## HAL-аудиодрайвер

HD использует включённый в приложение `PlugbayAudio.driver`: Core Audio HAL AudioServerPlugIn,
не kernel extension. Он создаёт выход **Plugbay Audio** с собственными bundle ID, UID и factory UUID.
Установленный BlueBloom не заменяется. Драйвер публикует выход только при heartbeat движка;
при потере heartbeat устройство исчезает.

Явная установка с правами администратора:

```sh
sudo sh dist/Plugbay.app/Contents/Resources/install-audio-driver.sh "$PWD/dist/Plugbay.app"
```

После установки перезагрузите Mac для загрузки HAL. Установщик не перезапускает `coreaudiod`,
не отключает SIP, не меняет соседние службы/сеть и отказывается перезаписывать существующий драйвер.
Для обновления сначала сохраните старый `PlugbayAudio.driver` вне каталога HAL, затем установите новый
и перезагрузитесь. Для удаления закройте Plugbay, удалите только
`/Library/Audio/Plug-Ins/HAL/PlugbayAudio.driver` и перезагрузитесь.
Локальная сборка и CI сами драйвер не устанавливают.

## Права и платформенные ограничения

- Разрешите Bluetooth для Plugbay и Plugbay Menu Bar в настройках конфиденциальности macOS.
  Оба bundle содержат usage description. После смены ad-hoc подписи запрос может появиться снова.
- Рабочий путь: HAL-кольцевой буфер → float/PCM24 → преобразование частоты → энкодер → RTP/A2DP → L2CAP.
  Этот путь не читает микрофон. Приложение звонков само запрашивает доступ к микрофону у macOS.
- В bluebloom есть CoreAudio process tap (14.2+), но Plugbay явно выбирает HAL-источник.
  Process tap потребовал бы разрешения на системное аудио; скрытого переключения на него нет.
- IOBluetooth предоставляет устройство; каналы движок получает через **private classic XPC bluetoothd**.
  Интерфейс зависит от macOS и может измениться после обновления системы; это не путь для Mac App Store.
  Ошибка видна в меню, подключение имеет тайм-аут с возвратом системного профиля.
- Не включены AWDL helper, Accessibility media keys, отключение AirDrop/AirPlay, login item или правки сети.
  Администратор нужен только для явной установки HAL-плагина.

## Использование

1. Подключите управление наушниками в Plugbay.
2. Откройте иконку наушников в строке меню → «Проверить A2DP-кодеки…». Это явная read-only
   проверка DISCOVER/GET_CAPABILITIES: наушники ненадолго переподключаются, звук не захватывается
   и энкодер не запускается. Затем наушники возвращаются macOS.
3. Выберите подтверждённый HD-кодек: только этот выбор запускает HAL-захват и стриминг.
   После каждого запуска выбран **macOS**; HD не сохраняется и не включается автоматически.
4. Выберите частоту и битрейт. Строка состояния показывает согласованный активный кодек,
   частоту и текущий битрейт. Запрошенный кодек не считается активным до согласования.
   Тихий fallback на другой кодек запрещён.

Модель только сужает реально полученные AVDTP-возможности:

| Модель | Допустимые кодеки после live-проверки |
| --- | --- |
| HUAWEI FreeBuds 5i | LDAC / AAC / SBC |
| realme Buds Air 8 Pro | LHDC V5 / AAC / SBC |
| Другие | Только распознанные и объявленные endpoint кодеки |

AAC/SBC показаны как возможности системного профиля; выбор между ними выполняет macOS.
Публичного API для надёжного чтения текущего системного Bluetooth-кодека/битрейта нет:
меню показывает «macOS», без вымышленных чисел. aptX HD встроен и появляется только у
реально поддерживающего его endpoint, не у двух моделей из таблицы.

LDAC: 330/660/990 кбит/с для семейства 48 кГц, 303/606/909 для семейства 44,1 кГц.
LHDC V5: 400/600/900/1000 кбит/с с учётом min/max из P7 capability, частоты и глубины.
HAL работает до 96 кГц; C99-энкодер тестируется также на 192 кГц, но HAL-путь этого режима не предлагает.
600 кбит/с — явное расширение C API поверх поддерживающего произвольный битрейт ядра,
а не переименование индекса 6 (480/500 кбит/с). Используется `-ffp-contract=off`.
Пакеты: RTP 12 байт + LHDC 2 байта (`frames << 2`, 8-bit sequence) + целые фреймы.
Фреймы не разрезаются между пакетами, размер ограничен MTU.

## Звонки и завершение

«Вернуть macOS для звонка» завершает AVDTP-поток и отдаёт наушники системному стеку.
Возвращаются предыдущие выход и вход, если доступны и пользователь не выбрал другие во время HD-сеанса.
macOS согласует A2DP/HFP; в Discord/FaceTime при необходимости выберите микрофон наушников.
Монитор CoreAudio замечает запись физического микрофона другим процессом и возвращает системный
профиль; сам он звук не читает. После звонка снова выберите HD вручную.

Перед takeover закрывается только RFCOMM-сеанс выбранных наушников в Rust. После проверки/начала HD
управление подключается снова. ANC/игровой режим отображаются по подтверждённому readback.
Игровой режим отключён, если протокол не заявил поддержку. Старый заряд отмечен «сохранён».
Смена устройства/эмулятора, закрытие Menu Bar, EOF родителя и тайм-аут останавливают движок.
Закрытие Menu Bar сохраняет основное окно. Параллельный BlueBloom выключайте вручную:
два источника не могут владеть одним A2DP endpoint.

## Проверки

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --features plugbay-ui/capture --locked
cargo check --workspace --no-default-features --locked
cargo test --workspace --no-default-features --locked
swift test --package-path platform/macos --scratch-path target/macos-native-tests
swift test --package-path mobile/apple --scratch-path target/apple-contract-tests
python3 -m unittest discover -s integrations/fmc/tests
python3 packaging/macos/smoke-bundle.py # После упаковки: shutdown и EOF, без Bluetooth
```

XCTest проверяет vendor ID `0x0000053a`, codec ID `0x4c35`, version/frame bits, частоты,
глубину/битрейт LHDC, фильтрацию моделей, реальный C99 encode и целые media-фреймы,
возврат от промежуточного битрейта к индексному, корреляцию команд. PCM только синтетический.
GPU-тест Rust сохранён в `capture` и выполняется на настоящем адаптере.
Локально на arm64 пройдены 172 Rust-теста (один существующий ignored), 9 macOS XCTest,
3 XCTest Apple Companion и 3 Python FMC-теста; `fmt`/`clippy` и проверки без default features прошли.
Сборка release и подписи вложенных arm64-компонентов проверены. `actionlint` не установлен;
все workflow разобраны YAML-парсером, запуск на GitHub ещё не выполнялся.

Автотесты не подтверждают качество радио/звука конкретной пары, реальные TCC-диалоги и звонок Discord.
Приёмка на устройстве: оба списка кодеков, несколько минут HD, смена битрейта, звонок, завершение
приложения; после выхода проверить системный аудиовыход и микрофон.

## GitHub Actions

Существующие CI/release сохранены. Только для новой ветки push/PR запускают Ubuntu/Windows
с `cargo check/test --workspace --no-default-features --locked` и форматированием. Существующие
дорогие macOS/companion jobs для неё пропускаются; остальные ветки работают как раньше.

`macos-codec.yml`: только `workflow_dispatch`, `macos-15`, явная проверка `uname -m = arm64`,
Rust/GPU/XCTest, сборка arm64, ZIP/DMG/TAR с приложением, HAL и исходниками. Артефакт хранится 14 дней.
Job разрешён только в `Artegonist/Plugbay` на этой ветке, использует `contents: read`,
не публикует релизы, не пишет в другие ветки и не устанавливает HAL на runner.
После добавления определения workflow в default branch через обычное ревью: Actions →
«macOS Menu Bar and HD codecs (manual)» → выбрать эту ветку → Run workflow. GitHub требует
наличие определения `workflow_dispatch` в default branch; одного локального коммита или push
нового файла только в feature-ветку для появления ручной кнопки недостаточно. Default branch
этой задачей не меняется. Автоматический дорогой запуск не добавлен.

## Источники и лицензии

Точные ревизии и изменения: `platform/macos/UPSTREAM.md`. Прочитаны официальные GitHub
`bluebloom-app/bluebloom`, `WillyBilly06/LHDC-V5-Encoder`, `SeiyaFunaokaJP/BlueCaster`.
BlueCaster использован для сверки capabilities/media header, его код не скопирован.
Профиль realme уже был в рабочем дереве, сохранён отдельным коммитом перед интеграцией.
GPL-3.0 Plugbay, MIT bluebloom, Apache-2.0, LGPL-2.1+ и KISS FFT notices сохранены. Полный нативный модуль
включён в `.app/Contents/Resources/CodecEngineSources.tar.gz`. Лицензия исходников сама
по себе не предоставляет сертификат LHDC/LDAC или права на их товарные знаки.
