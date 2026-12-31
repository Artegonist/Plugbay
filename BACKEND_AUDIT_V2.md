# Второй аудит бэкенда Plugbay · 31 декабря 2026

Проверена ветка `feat/night-freebuds-and-polish`, исходный HEAD — `72110cd`. Исходный незакоммиченный дифф сохранён и включён в доработку. Сравнение результатов первого аудита находится в [BACKEND_AUDIT.md](BACKEND_AUDIT.md); этот документ описывает итог второго прохода.

Все перечисленные ниже локальные проверки завершились успешно. На физических Bluetooth-устройствах в этом проходе ничего не запускалось. Проверка Linux означает компиляцию веток BlueZ, а не их выполнение.

## Дополнительные находки и исправления

Начатый дифф уже переводил RFCOMM-запись на `writeAsync`, заменял счётчик уведомлений дедлайном, вводил `SuspendTime`, раздельные HTTPS listeners и дополнительные проверки архива. Эти изменения сохранены. Таблица выделяет то, что пришлось дополнительно проверить или исправить при продолжении.

| Участок | Что обнаружено при допроверке | Итог и подтверждение |
|---|---|---|
| macOS: отменённый open | Завершение открытия может прийти после отмены или таймаута; успех старой попытки не должен оживить закрытое состояние | `DelegateGuard` необратимо закрывает состояние. Obj-C selectors проверены отдельно для таймаута, отмены, раннего закрытия и повторного открытия с новым делегатом |
| macOS: освобождение native owner | Связь channel → delegate сама по себе не описывает уже поставленные в очередь callbacks после закрытия. В Chromium есть обход FB13705522 | После успешного open native-пара удерживается до `rfcommChannelClosed`. Callback разрывает эту связь, сохраняя локальных владельцев на время вызова. Неуспешный/отменённый open сохраняет делегат на оборот run loop рабочего потока. Тесты проверяют настоящий отложенный selector и освобождение обоих объектов через `Weak` |
| macOS: запись | Буфер асинхронной записи нельзя освобождать при отмене ожидания; чужой refcon не завершает текущую запись | Буфер принадлежит делегату до native completion/освобождения канала. Проверены lifetime буфера, refcon, запрет повторного использования незавершённой записи и освобождение владельцев |
| Все BT-протоколы | Тест только заряда не доказывал работу ANC/EQ после большого burst. Шум некоторых моделей мог сам удовлетворять запрос | Проверены все 76 профилей: перед каждым запросом приходит 512 посторонних кадров; проверяются число прочитанных кадров и значения заряда/ANC/EQ. Для Redmi проверяется настоящий `Report::Tuned`. Декодеры ради теста не ослаблялись |
| BLE на macOS | В btleplug 0.11.8 native broadcast вмещал 16 уведомлений, а `Lagged` скрывался | Локальный patch сохраняет 2048 уведомлений и завершает поток при обнаружении потери. Plugbay постоянно читает поток, ограничивает свою очередь и при потере отвергает также ранее накопленные данные. Тесты используют настоящие broadcast/mpsc streams |
| Сон и HID | USB-сессии должны переживать сон, но ожидающий HID-запрос всё равно обязан отменяться. Вытеснение между чтениями часов могло выглядеть как сон | Проверка сна действует в общем `Budget`, включая HID; USB получает свежий бюджет каждого запроса. Тройная выборка часов отбрасывает измерение длительнее 10 мс. Проверены отмена готового/ожидающего future и однократный сброс BT-сессий без повтора команд |
| Поиск адаптеров | Неуспешный `start_scan` мог частично изменить состояние ОС; устройство может исчезнуть во время перечисления | Cleanup запускается также при ошибке старта и сохраняет исходную причину отказа. Исчезнувшее устройство пропускается отдельно. Выключение/отсутствие адаптера не маскируется под успешный пустой поиск |
| Linux / BlueZ | Отсутствующий адаптер, daemon, удалённое устройство, отказ аутентификации и permission failure требуют разных классов ошибок | Уточнены отображения ошибок Classic и вложенных ошибок BLE. Скомпилированы Linux-код и тесты для aarch64 с настоящим arm64 D-Bus sysroot |
| История: файлы | Подмена входа на FIFO между metadata/open могла заблокировать worker. Архив мог быть symlink, hard link или иметь широкие права | Открытие входа использует `O_NONBLOCK` и проверку FD. Архив проверяется через FD с `O_NOFOLLOW`, допускает только обычный файл с одной hard link; запись устанавливает `0600` через FD. SQLite также получает `SQLITE_OPEN_NOFOLLOW`. Dangling symlink теперь даёт ошибку также при чтении |
| История: атомарность | Одна SQL-транзакция без явных durability settings не объясняла поведение записи на диск | Для записи заданы `journal_mode=DELETE`, `synchronous=EXTRA` и на macOS `fullfsync=ON`. Проверяются настройки реальной SQLite, rollback повреждённого импорта и конкурентные записи |
| История: содержимое архива | Идентификатор payload мог расходиться с ключом строки; архив нуждается в своих ограничениях после первичного импорта | Проверяется совпадение ID, интервалы сна и до 1 млн измерений на источник. Установлены предел SQL-значения 64 МиБ и progress handler с бюджетом 20 с. Метаданные источника не используются как файловые пути |
| HTTPS: истечение pairing | После наблюдавшегося expiry откат wall clock не должен возвращать действительность кода | Истечение защёлкивается под mutex статуса. Проверены конкурентное pairing, rollback времени и повторный отказ истёкшего сеанса |
| HTTPS: соединения | HTTP concurrency limit не ограничивал TLS handshakes и простаивающие соединения | Общий для всех listeners лимит 32 TCP-соединения берётся до TLS и удерживается RAII permit до закрытия потока. Реальные loopback sockets проверяют передачу данных, отказ и освобождение capacity |
| HTTPS: отмена импорта | Проверка только вызова closure не доказывала фиксацию на диске | Тест отмены выполняет настоящий импорт в временную SQLite, проверяет сериализацию и revision после commit. Отдельно проверены реальная ошибка записи, отсутствие ложного успеха и повторная попытка |
| block 0.1.6 | Старое объявление `_NSConcreteStackBlock` образовывало ссылку на необитаемый Rust-тип; Cargo сообщал о будущей несовместимости | Локально исправлены объявление runtime symbol и raw address. C ABI записан явно; восстановлены upstream C fixtures и добавлен тест последнего release. В проверенном пути wgpu захватываются только owned atomic state и число |
| Workspace: паники и I/O | CLI содержал `unreachable!`; capture писал файлы на executor и использовал unwrap пользовательского состояния | CLI возвращает ошибку. Capture передаёт файловую запись в `spawn_blocking` и обрабатывает ошибку результата. Ошибка создания radio worker публикуется, а не приводит к панике |
| Настройки UI | Общий предсказуемый `.tmp` допускал конфликт двух экземпляров и запись через старую ссылку | Уникальный `NamedTempFile` в том же каталоге: write → flush → sync_all → persist/rename → sync каталога. Проверены конкурентные записи, права и старый symlink |
| Встроенные ресурсы UI | Остались два `expect` и один `unwrap` на `include_bytes!` | Они относятся к неизменяемым ресурсам бинарника. Тест распаковывает все 15 mesh, проверяет layout, размеры и каждый индекс треугольника; тем же image decoder читает dial.webp. GPU не требуется |

## RFCOMM, очереди и отмена

В `crates/plugbay-bt` больше нет вызовов `writeSync` и `openRFCOMMChannelSync`. Открытие и запись используют асинхронные API IOBluetooth. По установленному SDK, `performSDPQuery(None)` тоже асинхронен: он запускает запрос без callback target. Ожидается изменение service timestamp, с проверкой отмены и верхней границей 10 с. Ошибка SDP, не сообщённая при старте, в этом режиме определяется истечением ожидания, а не отдельным callback status.

Run loop обрабатывается короткими интервалами до 10 мс на выделенном `plugbay-radio` worker. Дополнительный `thread::sleep` из ожидания open удалён. Нативные getters и `closeChannel` остаются синхронными вызовами SDK; произвольное зависание внутри системного framework нельзя прервать Rust-дедлайном. UI их не вызывает и не ждёт на своём потоке.

Для ownership важны следующие инварианты:

1. Успешный `openRFCOMMChannelAsync` передаёт channel с +1. Raw out pointer принимается ровно одним `Retained::from_raw`; дополнительного retain при writeback нет. SDK обещает устанавливать out parameter только при успешном старте.
2. На macOS 10.6+ `setDelegate` не удерживает target. Associated object удерживает делегат вместе с native channel.
3. Успешное открытие добавляет обратное удержание channel до native close. Это управляемый цикл: `rfcommChannelClosed` закрывает Rust-состояние, забирает native owner и снимает delegate, удерживая оба объекта локально до возврата. Поздний open не может восстановить удержание после native close. Drop Rust-сессии оставляет close callback установленным.
4. При неуспешном/отменённом открытии `DelegateGuard::drop` обрабатывает ещё оборот worker run loop. Поле делегата удаляется раньше поля channel, поэтому уже поставленные в очередь callbacks получают живые объекты.
5. Буфер `writeAsync` стабилен до completion; mutex не удерживается через Obj-C вызов записи. Проверяется максимальный размер относительно MTU.

Последовательности timeout/cancel → callback, close → successful open и failed/cancelled open → retry проверены с настоящими Obj-C selectors и без радио. Отдельно проверены очередной selector Foundation и освобождение управляемого цикла. Это проверка Rust/Obj-C ownership, а не воспроизведение всех очередей IOBluetooth на устройстве. Для успешной native-пары освобождение зависит от доставки native close; сбой ОС, при котором этот callback вообще не приходит, остаётся физической проверкой.

Лимит `REPLY_WINDOW` больше не участвует в драйверах. Deprecated-константа сохранена для совместимости стороннего кода. `Replies` ограничивает время исходным дедлайном, а не числом чужих кадров. У standalone-драйвера тоже есть дедлайн, передаваемый в `read_with`. Команда не повторяется при шуме.

Память при этом ограничена: RFCOMM callback хранит до 256 КиБ байтов; BLE native broadcast и очередь Plugbay — по 2048 уведомлений, отдельное ATT value — до 512 байт. Это пределы памяти, не число допустимых уведомлений за сеанс. При реальной потере фрагмента/переполнении соединение признаётся повреждённым; склейка потока через пропуск запрещена. Проверки декодеров всех 76 профилей дополняются тестами byte-stream RFCOMM и реальных очередей BLE; это не 76 физических подключений на каждой ОС.

## SuspendTime и границы асинхронности

На macOS сравниваются `CLOCK_MONOTONIC_RAW` и `CLOCK_UPTIME_RAW`, на Linux — `CLOCK_BOOTTIME` и `CLOCK_MONOTONIC`. Рост разности от 1 с считается возобновлением после сна; откат wall clock не участвует. Измерение, прерванное долгим вытеснением, отбрасывается. При недоступных часах детектор не утверждает, что сон произошёл.

Проверки общего бюджета действуют до и после I/O для Classic, BLE и HID. Ожидающий native future перепроверяется каждые 25 мс и после готовности. HID child проверяет отмену в цикле неблокирующего чтения и при отказе завершает свою process group. После сна BT-сессии, retry state и cached platform handles удаляются. Сам сброс после сна сохраняет простаивающие USB-сессии; прерванный HID-запрос проходит обычный путь ошибки с отключением своей сессии. Старые ожидающие Connect/Request/Scan/Refresh не выполняются заново. Новое явное подключение создаёт новую сессию.

Просмотрен production-код всех шести crates, включая код с feature `capture` и handlers ниже тестового модуля `plugbay-sync`. Дополнительный запуск Clippy с `unwrap_used`, `expect_used`, `panic`, `unreachable`, `unimplemented` и `todo` нашёл только три перечисленных операции со встроенными ресурсами. `await_holding_lock` проверен как ошибка. Удержания std Mutex/RwLock guard через await не найдено.

SQLite, подготовка HTTPS listener/сертификата, разбор Companion и capture-запись выполняются в `spawn_blocking`. Синхронные Bluetooth/HID ожидания, settle и backoff принадлежат выделенному worker. Синхронная загрузка локальных настроек/темы относится к запуску UI, сохранение настроек — к синхронному обработчику UI; эти операции не помещены внутрь Tokio async future. CLI вызывает синхронные файловые API напрямую.

В зависимости btleplug остаются два `block_on`: current-thread runtime отдельного CoreBluetooth OS thread и отправка события из отдельной serial GCD queue делегата. Последний реализует backpressure bounded channel; это не ожидание на UI run loop или Tokio executor Plugbay. Его поведение при длительном голодании consumer не проверено на железе. Полная проверка soundness всех сторонних библиотек не заявляется.

## История, HTTPS и запись на диск

Архив истории — SQLite. Temp file + rename поверх живой SQLite обошёл бы блокировки других соединений, поэтому такой способ для архива не используется. Атомарность обеспечивает одна `IMMEDIATE`-транзакция с rollback journal; валидация итоговой истории выполняется до commit. `synchronous=EXTRA` включает синхронизацию журнала/БД и каталога при удалении журнала; на macOS включён `fullfsync`. Проверены rollback, конкурентный импорт, реальные commit и настройки движка. Отключение питания и поведение накопителя не испытывались. Для TOML-настроек используется обычная последовательность temp/flush/sync/rename/sync directory.

Архив создаётся с `0600`; при записи в существующий архив права исправляются через проверенный FD. Symlink, dangling symlink, hard link, FIFO и импорт исходника в самого себя отвергаются в соответствующих тестах. Входные source/app/device ID остаются параметрами SQL и содержимым записей; они не формируют пути. SQLite URI не включены. Каталог архива выбирается локальным приложением и считается пользовательским доверенным каталогом: открытие через FD и последующее открытие SQLite по имени не являются sandbox против другого процесса, способного одновременно переименовывать файлы в этом каталоге.

Границы обработки данных:

| Вход / ресурс | Предел |
|---|---|
| Pairing body | 4 КиБ |
| Companion snapshot / JSON-файл | 2 МиБ; файловый reader читает максимум предел + 1 байт |
| Одновременные HTTP handlers | 4 на все listeners |
| TCP/TLS соединения | 32 на все listeners, permit до TLS handshake |
| TLS handshake / HTTP headers / запрос | 10 с / 10 с / 20 с |
| Gadgetbridge export | Обычный файл до 512 МиБ; до 16 часов и 500 тыс. activity rows за импорт |
| Архив | До 64 источников; SQL-значение до 64 МиБ, до 1 млн измерений на источник |
| SQLite | busy timeout 5 с, progress handler 20 с SQL-работы |
| HeadsetControl stdout | 1 МиБ, дедлайн и остановка process group |

Progress handler ограничивает SQL-исполнение, а не является прерыванием любой файловой операции или Rust JSON parser. Разбор дополнительно ограничен размером входа и числом записей.

Listeners привязаны к доступным локальным private/link-local IPv4 и loopback; pairing state, сертификат, порт и бюджеты общие. Сертификат, private key, pairing code и bearer token генерируются только в памяти текущего сеанса. Файлов с ними backend не создаёт, поэтому файловых прав для этих секретов нет. Реальные пользовательские ключи, токены, Keychain и секретные конфиги в аудите не читались. Проверялось применение существующих TLS/crypto-библиотек, без криптоанализа.

Отмена HTTP не прерывает уже начатый SQLite commit. Owned import lock и публикация revision остаются в той же blocking task до её завершения. При ошибке записи успех/revision не публикуется; следующий импорт может повториться. Тест HTTPS выполняет настоящее TLS-соединение, pairing, проверку авторизации и запись временного архива. Сырые ошибки БД не возвращаются HTTP-клиенту.

## block, objc2 и локальные зависимости

Версии сохранены: `block 0.1.6`, `btleplug 0.11.8`, `metal 0.32.0`, `wgpu-hal 27.0.4`. Два первых подключены через `[patch.crates-io]`; исходники, лицензирование и точные изменения описаны в [block patch](vendor/block/PLUGBAY_PATCH.md) и [btleplug patch](vendor/btleplug/PLUGBAY_PATCH.md). Изменения btleplug сверены с registry-пакетом. Текст vendored-копии приведён к LF, удалены завершающие пробелы и лишние пустые строки в конце файлов; бинарный Gradle wrapper сохранён без изменений. Build artifacts и отдельные vendor lockfiles исключены из Git.

В legacy block исправлено объявление `_NSConcreteStackBlock` как runtime-массива 32 указателей. Берётся raw address без создания ссылки на необитаемый `Class`. Явные `extern "C"` и edition 2015 не меняют layout/ABI. Upstream C fixture восстановлен из tag 0.1.6, commit `47178790cfc9d4a8b092051d8b413b78bd31254a`; helper собирает её через cc. Прошли C invocation/copy/refcount/dispose tests и отдельный тест последнего release capture.

Plugbay напрямую legacy-блоки не создаёт. В `wgpu-hal/src/metal/mod.rs` completion closure захватывает `Arc<AtomicU64>` и числовое значение fence, копируется на heap до передачи Metal и не захватывает command buffer. Проверенный путь не образует block/command-buffer retain cycle. Это не делает все публичные API block 0.1.6 безопасными при произвольных захватах и сигнатурах.

`block2 0.5.1` и `0.6.2` уже есть в дереве objc2-зависимостей. Подменить legacy block пакетом block2 через Cargo patch нельзя: `metal 0.32.0` принимает другие Rust-типы. Pointer cast не заменяет ownership/ABI-контракт. Полная миграция требует совместимого изменения metal/wgpu и не включена в этот аудит. IOBluetooth-код использует objc2 0.6; объекты из двух версий objc2 через cast не смешиваются.

Проверка native API опиралась на установленные `IOBluetoothDevice.h` и `IOBluetoothRFCOMMChannel.h` из macOS SDK, исходники выбранных Cargo.lock версий и первичные исходники:

- Chromium, `device/bluetooth/bluetooth_rfcomm_channel_mac.mm`, lifecycle workaround FB13705522: `https://chromium.googlesource.com/chromium/src/+/main/device/bluetooth/bluetooth_rfcomm_channel_mac.mm`.
- Apple libclosure, `Block_private.h`, объявление runtime symbol: `https://github.com/apple-oss-distributions/libclosure/blob/main/Block_private.h`.
- SQLite, описание atomic commit и synchronous: `https://www.sqlite.org/atomiccommit.html` и `https://www.sqlite.org/pragma.html#pragma_synchronous`.

## Выполненные проверки

Среда: macOS arm64, Rust 1.100.0. Для XCTest использован Xcode через `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`. Суммы разных прогонов не складываются: многие тесты повторяются с другими features.

| Команда | Результат |
|---|---|
| `cargo fmt --check`; также `cargo fmt --all --check` | OK |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | OK |
| `cargo clippy --locked -p plugbay-ui --all-targets --features capture -- -D warnings` | OK |
| `cargo test --workspace --locked` | **141 прошёл, 0 ошибок, 1 ignored** |
| `cargo test --locked -p plugbay-bt --no-default-features` | **34 прошли**: 26 модульных + 8 интеграционных |
| `cargo test --workspace --locked --no-default-features` | **93 прошли**, 0 ignored |
| `cargo test --locked -p plugbay-ui --features capture` | **22 прошли** |
| `cargo run --locked -p plugbay-bt --no-default-features --example headless_adapter` | Все 76 профилей Connected после Refresh через mock adapter |
| `cargo test --manifest-path vendor/btleplug/Cargo.toml --lib --offline` | **19 прошли**, включая два теста уведомлений |
| `cargo test --manifest-path vendor/block/Cargo.toml --lib --offline` | **7 прошли**, включая C interop и освобождение capture |
| `swift test --package-path mobile/apple --scratch-path dist/swift-tests-xcode` | **XCTest 3/3** |
| `python3 -B -m unittest discover -s integrations/fmc/tests` | **FMC 3/3** |
| `git diff --check` | OK |

Единственный ignored — `hid::tests::headsetcontrol_test_device`, требующий HeadsetControl 4.x в PATH. Он не заменялся заглушкой. Преднамеренные шум, cancellation gates и mock adapter используются только там, где проверяется транспортный контракт; HTTP/TLS, SQLite, C blocks и Obj-C selectors выполняются настоящими реализациями.

Linux-проверки прошли с установленным target `aarch64-unknown-linux-gnu` и Debian arm64 D-Bus 1.14.10-1~deb12u1:

```sh
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_SYSROOT_DIR="$DBUS_SYSROOT"
export PKG_CONFIG_LIBDIR="$DBUS_SYSROOT/usr/lib/aarch64-linux-gnu/pkgconfig"
cargo check --locked -p plugbay-bt --all-targets --target aarch64-unknown-linux-gnu &&
cargo clippy --locked -p plugbay-bt --all-targets --target aarch64-unknown-linux-gnu -- -D warnings
```

`DBUS_SYSROOT` здесь означает каталог распакованных arm64 Debian-пакетов. Использовались именно arm64 headers/libraries/pkg-config metadata, а не x86 metadata из первого аудита. Линковка Linux executable, запуск Linux tests, полный Linux GUI workspace и минимальная версия Rust 1.88 в этой среде не проверялись.

## Что остаётся проверить на устройствах

| Среда | Проверка | Статус |
|---|---|---|
| FreeBuds 5i / macOS | ANC, прозрачность и все предлагаемые EQ с чтением фактического состояния | Требуется ручная проверка |
| FreeBuds 5i / macOS | Долгий автоопрос, burst после простоя, закрытие кейса во время подключения, отмена и немедленный retry | Требуется ручная проверка очередей IOBluetooth и native close callback |
| FreeBuds 5i / macOS | Сон во время поиска/open/опроса, пробуждение без повторного SET, новое явное подключение | Требуется ручная проверка реальных clocks и радио |
| BLE / macOS | CMF Watch и JBL/TOZO: длительный burst, pairing cancellation, потеря устройства, reconnect | Проверены codecs/очереди; hardware не проверен |
| BlueZ / Linux arm64 | Daemon отсутствует/перезапускается, adapter off/удалён, устройство удаляется во время scan/open, auth reject, timeout, suspend/resume | Проверены типы и общий контракт; нужны BlueZ и физическое радио |
| USB HID | Настоящий HeadsetControl 4.x, отключение USB и сон во время процесса | Process cleanup проверен локальными subprocess; hardware test ignored |
| Хранилище | Аварийное отключение питания, ошибки накопителя после fsync | Не испытывались |

Чтение физических FreeBuds 5i на канале 16 было подтверждено в предыдущей сессии и записано в BACKEND_AUDIT.md. Оно не считается аппаратной проверкой изменённого кода V2. Результат этого прохода — проверенные локальные исправления и перечисленные границы аппаратной проверки.
