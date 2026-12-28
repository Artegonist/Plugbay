# Снимки и 3D-модели Plugbay

В обычной сборке используются сжатые сетки, встроенные в бинарный файл. Анимация рассчитывается в Rust, геометрию рисует `wgpu`; видеофайлов и покадровой последовательности нет. Если активен программный рендер, приложение использует статичные WebP-превью.

## Снимки настоящего окна

Нужна графическая сессия. Все команды ниже запускают эмулятор и не меняют пользовательские настройки. Результат — RGBA-буферы из API снимков `iced`, затем PNG через Pillow:

```sh
cargo build --locked -p plugbay-ui --features capture
PLUGBAY_CAPTURE=dist/previews target/debug/plugbay --mock
python3 tools/captures.py dist/previews --max-size 1120
```

Окно последовательно показывает обзор, семь устройств, настройки, список, активность, поиск и компактный вид, затем закрывается.

Фиксированные положения крышки FreeBuds — закрытая, приоткрытая, открытая с наушниками в кейсе, открытая после подъёма и два боковых ракурса:

```sh
PLUGBAY_CAPTURE=dist/lid-poses PLUGBAY_LID_POSES=1 target/debug/plugbay --mock
python3 tools/captures.py dist/lid-poses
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

`models/headphones.py` создаёт собственные иллюстративные модели CMF, Nothing и Sony. Это стилизованные изображения устройств, а не точные производственные CAD-модели.

```sh
blender -b --factory-startup --disable-autoexec --python-exit-code 1 -P tools/models/headphones.py
```

Формат `.mesh`: zlib, `u32` числа вершин, вершины по 16 байт, затем треугольные индексы `u32`, little-endian. Вершина содержит координаты в 1/256 мм (`i16 × 3`), номер части (`i16`), нормаль (`i8 × 3`), материал (`i8`) и UV (`u16 × 2`).

После изменения сеток пересоберите инструмент съёмки, затем обновите статичные превью из пар чёрного и белого фона:

```sh
PLUGBAY_CAPTURE=dist/posters PLUGBAY_POSTERS=1 target/debug/plugbay --mock
python3 tools/models/posters.py
```

Повторно соберите приложение, чтобы включить новые WebP в бинарный файл. Релиз собирайте без `--features capture`.
