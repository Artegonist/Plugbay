# Бэкенд: передача разработчику Linux

Срез `0.1.0`. Общий код и контракт адаптера можно собирать и проверять без macOS, GUI, BlueZ и Bluetooth-оборудования. Системные интеграции остаются экспериментальными: эмулятор проверяет программный обмен, но не подтверждает совместимость с прошивками настоящих устройств. Доработка Linux-интерфейса ведётся отдельно.

## Граница платформы

| Слой | Ответственность | Зависимость от ОС |
| --- | --- | --- |
| `plugbay-core` | Устройства, команды, возможности, снимки и события | Нет |
| `plugbay-protocols` | Кодеки и драйверы Bluetooth-профилей | Нет |
| `plugbay-bt` без `native` | Сессии, очередь, публикация состояния, эмулятор и контракт адаптера | Нет |
| `plugbay-bt` с `native` | RFCOMM и GATT через BlueZ в Linux и IOBluetooth/CoreBluetooth в macOS; USB HID через HeadsetControl | Да |
| `plugbay-ui` | Окно `iced`, 3D, настройки, CLI эмулятора | Отдельный клиент бэкенда |

Функция `native` включена по умолчанию в `plugbay-bt`, но отключена в общей зависимости workspace. GUI включает её явно. Для автономной проверки указывайте `-p plugbay-bt --no-default-features`.

Публичная точка подключения платформы — [`RadioAdapter`](../crates/plugbay-bt/src/adapter.rs):

```rust
pub trait RadioAdapter {
    fn scan(&mut self) -> Scan;
    fn usb(&mut self) -> std::io::Result<Vec<(DeviceId, String)>> {
        Ok(Vec::new())
    }
    fn open(&mut self, id: &DeviceId, model: DeviceModel)
        -> std::io::Result<Box<dyn Transport>>;
}
```

`Scan` содержит отдельные `Result<Vec<(DeviceId, DeviceModel)>>` для `classic` и `ble`. Частичный успех сохраняет найденные устройства и сообщает, какой транспорт отказал. При отказе обоих Bluetooth-транспортов сохраняются обе причины. Дополнительный вызов `usb()` возвращает идентификатор и отображаемое имя каждой USB-гарнитуры. Результаты USB доступны и при выключенном Bluetooth. Сбой USB не скрывает найденные Bluetooth-устройства. Идентификатор должен оставаться одинаковым между поиском и подключением.

Создавайте адаптер через `Controller::spawn_with(|| YourAdapter::new())`: фабрика исполняется на рабочем потоке внутри Tokio runtime. Фабрика должна быть `Send`, но сам адаптер и его платформенные дескрипторы этого не требуют. `DeviceManager::with_adapter` предназначен для синхронного использования на уже подготовленном потоке.

`Transport::write` принимает полный протокольный пакет. `Transport::read` должен вернуть один полный пакет, а не произвольный фрагмент сокета. Публичный `adapter::Frames` собирает фрагменты и разделяет склеенные сообщения, ограничивая накопленный буфер. Драйверы проверяют содержимое, контрольные суммы и соответствие ответа запросу.

Встроенный адаптер Linux уже находится в [`radio/linux.rs`](../crates/plugbay-bt/src/radio/linux.rs), общий GATT — в [`radio/mod.rs`](../crates/plugbay-bt/src/radio/mod.rs). Для работы над Linux не нужно менять драйверы устройств или macOS-транспорт.

## Команды и завершение

`Controller::send(Action)` не блокирует интерфейс и возвращает `io::Result<Completion>`. Очередь ограничена 16 ожидающими командами. `WouldBlock` означает заполненную очередь; `BrokenPipe` — остановившийся рабочий поток.

`Completion` — одноразовый Tokio receiver. Внешний результат ожидания сообщает об остановке потока, внутренний `plugbay_bt::Result<()>` — об успехе или ошибке команды. Финальный `Snapshot`, включая ошибку, публикуется **до** завершения `Completion`. Это позволяет разблокировать конкретный элемент управления после реального ответа. Синхронный клиент может вызвать `blocking_recv()`, асинхронный должен использовать `.await`.

Основные действия: `Scan`, `Connect(id)`, `Disconnect(id)`, `Request(id, Command)`, `Refresh`. `Level(id, cell, percent)` меняет заряд только у встроенного виртуального устройства; настоящий транспорт его отклоняет. `Simulate(id, MockScenario)` также доступен только для встроенной виртуальной сессии.

`store.snapshot()` возвращает снимок. `store.subscribe()` уведомляет об изменении версии; после уведомления нужно прочитать новый снимок. Не рассчитывайте, что медленный подписчик получит каждое промежуточное состояние: журнал событий входит в сам снимок.

Таймаут или разрыв во время команды закрывает соответствующую сессию и публикует `Disconnected`; после этого можно подключиться снова. Ошибка подключения восстанавливает предыдущее состояние устройства. `Connection::Connecting` относится к устройству, `snapshot.scanning` — только к поиску.

## Профили устройств

[`DeviceModel::CATALOG`](../crates/plugbay-core/src/devices.rs) объединяет 73 Bluetooth-профиля. Каждая строка задаёт стабильный идентификатор эмулятора, имя, форму и протокол. `UsbHeadset` определяется при поиске отдельно. `BatteryService` и `AppleContinuity` зарезервированы.

`adapter::identify` принимает полное имя модели или известный псевдоним. Для Classic сначала проверьте `DeviceModel::rfcomm_channel()`: HUAWEI и HONOR используют канал 1 или 16, Bose — 8. В остальных случаях `adapter::serial_service` задаёт UUID для SDP, в том числе разные сервисы для Sony MDR v1/v2 и двух поколений Galaxy Buds. Не выбирайте произвольный SPP, если сервис не найден.

У BLE-профилей разные сервисы и правила чтения. CMF Watch Pro 2 использует FFF0 и сборку фрагментов в `Frames`. JBL и TOZO получают отдельные уведомления GATT, параметры в [`gatt.rs`](../crates/plugbay-protocols/src/gatt.rs). Кейс TOZO NC9 Pro требует отдельного подключения и в интерфейсе не отображается.

Доступные команды определяют `DeviceCapabilities::supports` и `DeviceModel::presets`. Например, для WH-CH520 отключено ANC, а у Bose QC35 и QC45 разные доступные режимы. Неизвестный пресет нельзя заменять стандартным.

Справочные реализации и примеры пакетов: [OpenFreebuds](https://github.com/melianmiko/OpenFreebuds), [earctl](https://github.com/DaanHessen/earctl), [SonyHeadphonesClient](https://github.com/mos9527/SonyHeadphonesClient), [GalaxyBudsClient](https://github.com/timschneeb/GalaxyBudsClient), [OpenSCQ30](https://github.com/Oppzippy/OpenSCQ30) и [описания протоколов omarchy-headphones](https://github.com/ncr/omarchy-headphones/blob/10585b45a9073b540e6a923e6d0ff9430fd16642/PROTOCOL.md). В [`headphone_captures.rs`](../crates/plugbay-protocols/tests/headphone_captures.rs) ответы заданы независимо от эмулятора.

### FreeBuds 5i

На macOS Apple Silicon проверено чтение через IOBluetooth и RFCOMM, канал 16. На физической паре получены заряд левого и правого наушников, кейса и общий уровень, режим ANC и пресет EQ. Запись настроек не проверялась. Для повторения подключите одну пару FreeBuds 5i к Mac, разрешите Bluetooth для запускающего приложения и выполните:

```sh
cargo run --locked -p plugbay-bt --example freebuds_5i
```

[Пример](../crates/plugbay-bt/examples/freebuds_5i.rs) открывает сессию только при однозначном выборе FreeBuds 5i, выводит показания без адресов устройств и закрывает канал управления.

### USB HID

В сборке `native` модуль [`hid.rs`](../crates/plugbay-bt/src/hid.rs) ищет [HeadsetControl](https://github.com/Sapd/HeadsetControl) в `PATH`, `/opt/homebrew/bin`, `/usr/local/bin` и `/usr/bin`. Без утилиты поиск USB возвращает пустой список. При установке через Homebrew: `brew install sapd/headsetcontrol/headsetcontrol`.

Plugbay запрашивает `headsetcontrol -b -o json`, отбирает `CAP_BATTERY_STATUS` и при чтении конкретного устройства добавляет `-d VID:PID`. Таймаут каждого запуска — 5 секунд. Устройства с одинаковой парой VID/PID не различаются. Неизвестный заряд отличается от 0 %. Поддерживается только чтение, проверенное на виртуальном устройстве HeadsetControl 4.4.0. При наличии утилиты в `PATH` этот тест запускается отдельно:

```sh
cargo test --locked -p plugbay-bt headsetcontrol_test_device -- --ignored
```

## Воспроизводимая проверка без Mac

```sh
cargo test --locked -p plugbay-core -p plugbay-protocols
cargo test --locked -p plugbay-bt --no-default-features
cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter
cargo run --locked -p plugbay-ui --no-default-features -- --mock status --json
```

[`headless_adapter.rs`](../crates/plugbay-bt/examples/headless_adapter.rs) показывает всю цепочку: фабрика адаптера → поиск → подключение всех профилей каталога → драйверы → публикация снимка → завершение команды. В примере используется `MockTransport`; его можно заменить настоящим каналом ОС, сохранив остальной клиентский код.

## Граница эмулятора и HID

Режим `--mock` подставляет `MockTransport` внутри процесса Plugbay. Он позволяет проверять UI, очередь, команды и обработку ответов драйверами, но не создаёт Bluetooth-устройство, HCI-контроллер или HID-периферию, видимую настройкам macOS. Синтетические уровни заряда и ответы могут выглядеть правдоподобно; интерфейс явно помечает их как данные эмулятора. Успешный сценарий в этом режиме не доказывает сопряжение, системные разрешения или совместимость с аппаратной прошивкой.

В деталях виртуального устройства есть «Сценарии эмулятора»: `MockScenario::SlowResponse` задерживает одно чтение на рабочем потоке на две секунды; `Timeout` и `Disconnect` немедленно возвращают синтетическую ошибку из `Transport::read`. `Action::Simulate` запускает обычный запрос заряда через драйвер. Таймаут и разрыв закрывают только выбранную сессию тем же путём, что ошибка настоящего канала; кнопка подключения остаётся доступной после завершения. Порядок публикации снимка и `Completion` сохраняется. Сессии, открытые через `RadioAdapter`, отклоняют это действие с `Unsupported`, даже если тестовый адаптер внутри использует `MockTransport`.

Для отдельного исследования виртуального Bluetooth в экосистеме есть [Bumble](https://google.github.io/bumble/) с виртуальными контроллерами и HCI-транспортами, а у BlueZ — Linux-тестовый [`btvirt`](https://github.com/bluez/bluez/blob/master/emulator/btvirt.c). Эти проекты полезны для изучения границы HCI и тестовых сценариев, но не подключены к Plugbay и не предоставляют macOS-эмуляцию Bluetooth/HID. Не следует добавлять их как замену реальному тесту с устройством. Практический порядок проверки: unit/contract-тесты драйвера на фиксированных пакетах → `--mock` для сценариев GUI → адаптер конкретной ОС → проверка сопряжения и команд на физическом устройстве.

[`adapter_contract.rs`](../crates/plugbay-bt/tests/adapter_contract.rs) проверяет публичный API, лимит очереди, восстановление после таймаута и разрыва для всех профилей каталога, порядок публикации ошибки и завершения, задержанный ответ и независимость сессий. Тесты протоколов содержат фиксированные пакеты и проверки повреждённых ответов.

Для настоящего Linux-транспорта включите `native` и установите зависимости из README. До проверки на физическом оборудовании остаются открыты: разрешения BlueZ, сопряжение, SDP/GATT на конкретном адаптере, чтение заряда и обратное чтение ANC/EQ после изменения. Автоматические тесты не заменяют эти проверки.
