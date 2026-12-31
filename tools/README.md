# Снимки и 3D-модели Plugbay

В обычной сборке используются сжатые сетки, встроенные в бинарный файл. Анимация рассчитывается в Rust, геометрию рисует `wgpu`; видеофайлов и покадровой последовательности нет. Если активен программный рендер, приложение использует статичные WebP-превью.
При частичной доступности TWS программный рендер показывает подписи доступных частей; GPU скрывает левый, правый наушник и кейс независимо.

## Снимки настоящего окна

Нужна графическая сессия. Все команды ниже запускают эмулятор и не меняют пользовательские настройки. Результат — RGBA-буферы из API снимков `iced`, затем PNG через Pillow:

```sh
cargo build --locked -p plugbay-ui --features capture
PLUGBAY_CAPTURE=dist/previews target/debug/plugbay --mock
python3 tools/captures.py dist/previews --max-size 1120
```

Окно последовательно снимает 36 экранов: обзор, десять примеров из каталога (включая REDMI Buds 8 Pro, Soundcore Q20i и Space One), настройки, список, активность и добавление устройства; при 640×520 — четыре устройства, добавление, обзор и список с сортировкой по заряду; при 835×520 — CMF Buds Pro 2, при 960×520 — часы с раскрытой панелью. Отдельный снимок `devices-filtered` проверяет поиск Soundcore вместе с категорией наушников, подключённым состоянием и сортировкой по имени. В серию также входят пустая выдача поиска в двух размерах, сценарии эмулятора, ожидание ответа, разрыв связи и переподключение. Сценарии проходят через рабочий поток и драйвер; снимки ожидания показывают заблокированные элементы, снимок восстановления — вновь доступное управление. Пять состояний `phone`, `phone-dark`, `compact-phone`, `phone-empty` и `phone-error` проверяют экспериментальную историю Gadgetbridge и настройку iPhone-компаньона на синтетических данных, включая светлую и тёмную темы, компактное окно, пустую историю и ошибку файла. Реальный архив часов при съёмке не читается, сетевой приёмник не включается, реквизиты подключения не создаются. Приложение закрывается само.

Чтобы снять только выбранные состояния, укажите их имена через запятую:

```sh
PLUGBAY_CAPTURE=dist/companion-previews PLUGBAY_CAPTURE_SCREENS=phone,phone-dark,compact-phone,phone-empty,phone-error target/debug/plugbay --mock
python3 tools/captures.py dist/companion-previews --max-size 1120
```

Фиксированные положения крышки FreeBuds — закрытая, приоткрытая, открытая с наушниками в кейсе, открытая после подъёма и два боковых ракурса:

```sh
PLUGBAY_CAPTURE=dist/lid-poses PLUGBAY_LID_POSES=1 target/debug/plugbay --mock
python3 tools/captures.py dist/lid-poses
```

Шесть положений CMF Buds Pro 2: закрытый кейс, открытая крышка, подъём наушников, закрытие крышки, конечный вид и ракурс сбоку:

```sh
PLUGBAY_CAPTURE=dist/cmf-poses PLUGBAY_LID_POSES=cmf target/debug/plugbay --mock
python3 tools/captures.py dist/cmf-poses
```

Те же шесть положений для REDMI Buds 8 Pro:

```sh
PLUGBAY_CAPTURE=dist/redmi-poses PLUGBAY_LID_POSES=redmi target/debug/plugbay --mock
python3 tools/captures.py dist/redmi-poses
```

Для проверки программного рендера:

```sh
ICED_BACKEND=tiny-skia PLUGBAY_CAPTURE=dist/software target/debug/plugbay --mock
python3 tools/captures.py dist/software --max-size 1120
```

## Экспорт геометрии

`models/export.py` читает оригинальную сцену Blender в фоновом режиме. Исходный `.blend` не перезаписывается. Сцены FreeBuds и Watch распознаются по имени; пути к пользовательским исходникам не зашиты в скрипт.

```sh
blender -b --factory-startup --disable-autoexec source.blend --python-exit-code 1 -P tools/models/export.py
```

Крышка FreeBuds сохраняет исходную геометрию: уменьшение числа полигонов разрушало края выемок и нормали внутреннего вкладыша. Корпус упрощается отдельно. Части хранятся в локальных координатах; шарнир и траектории задаёт `gui/visuals.rs`.

`models/headphones.py` создаёт иллюстрации CMF, Nothing, Sony и общие формы для родственных устройств. Соответствие моделей сеткам и статичным превью задаёт `gui/model.rs`. Это стилизованные изображения устройств, а не точные производственные CAD-модели.

```sh
blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/models/headphones.py
blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/models/redmi.py
```

Формат `.mesh`: zlib, `u32` числа вершин, вершины по 16 байт, затем треугольные индексы `u32`, little-endian. Вершина содержит координаты в 1/256 мм (`i16 × 3`), номер части (`i16`), нормаль (`i8 × 3`), материал (`i8`) и UV (`u16 × 2`).

После изменения сеток пересоберите инструмент съёмки, затем обновите статичные превью из пар чёрного и белого фона:

```sh
PLUGBAY_CAPTURE=dist/posters PLUGBAY_POSTERS=1 target/debug/plugbay --mock
python3 tools/models/posters.py
```

Повторно соберите приложение, чтобы включить новые WebP в бинарный файл. Релиз собирайте без `--features capture`.
