# Dota 2 Silencer — документация для разработчика / агента

Полное описание проекта: что это, как устроено, как собрать и проверять.
Читать целиком перед любыми изменениями.

---

## 1. Что делает проект

Windows-утилита с GUI (Rust + egui/eframe) в одном исполняемом файле `DotaSoundSilencer.exe`.
Отключает раздражающий контент в Dota 2:

- звуки Dota Plus, саундборда и The International;
- реплики кастеров, сообщества и фанатские наборы команд;
- реплики героев в колесе чата (безопасный и полный режимы);
- звуки насмешек героев;
- реплики сезонных событий;
- граффити (спреи) и звук напыления.

**Принцип работы:** Dota 2 подгружает языковую папку `game/dota_russian` поверх основных архивов.
Программа читает `game/dota/pak01_dir.vpk` и чанки `pak01_NNN.vpk`, разбирает скрипты колеса чата и
бинарные `soundevents/*.vsndevts_c`, находит целевые `.vsnd_c` / `.vtex_c` и упаковывает вместо них
заглушки (тишина / прозрачная текстура) в `game/dota_russian/pak02_dir.vpk` (VPK v1).
Оригинальные файлы игры не изменяются; удаление `pak02_dir.vpk` полностью откатывает мод.

**Критичное ограничение:** только русская озвучка (`AudioLanguage = russian` в настройках Dota 2).

---

## 2. Правила работы

1. **Ничего не коммитить, не пушить и не делать релизы без явной команды пользователя.**
2. Язык UI, логов и сообщений — русский. Документация — русская.
3. `oldproject/` — архив старой Python-версии. Основной проект от него **не зависит**: никаких
   вызовов Python, `vrf_cli.exe`, `vpk.exe`, PowerShell-костылей и т.п.
4. Никаких внешних бинарников в рантайме: чтение/запись VPK, парсинг KV3/VDF и выбор папки —
   всё нативно на Rust.
5. Тестовые данные из Dota 2 лежат в `testdata/` (в git не входит). Папку установки игры в тестах
   не изменять; сборку `pak02` проверять на песочнице (см. §6).
6. В игре эффект проверяет пользователь. Без его ручной проверки не считать эффект подтверждённым.

---

## 3. Стек

| Компонент | Что используется |
|---|---|
| Язык | Rust (stable, edition 2021, MSVC toolchain) |
| GUI | `eframe` / `egui` 0.38 (renderer `glow`) |
| Иконки/шрифты | `image` (PNG), встроенные Roboto + DejaVu Sans |
| JSON | `serde_json` |
| Regex | `regex` (IGNORECASE, паттерны категорий) |
| Сжатие KV3 | `lz4_flex` (LZ4 block), `ruzstd` (zstd) |
| VPK v1 | свой CRC32 (`crc32fast`) |
| Время | `chrono` (локальные метки в логах) |
| Win32 | `winreg` (реестр Steam), `windows` (IFileOpenDialog), `winresource` (иконка/версия exe) |

Сборка: `cargo build --release` → `target\release\DotaSoundSilencer.exe` (~11 МБ, один файл).

---

## 4. Структура

```text
Cargo.toml, Cargo.lock, build.rs (иконка и версия exe)
src/
  main.rs            вход: без аргументов — GUI, с аргументами — CLI
  lib.rs             модули библиотеки
  cli.rs             CLI: resolve, verify-kv3, list, build, apply, restore
  categories.rs      8 основных категорий и их подкатегории (SubDef/AutoDirs, FileFilter), эвристики «нового»
  resolver.rs        discover(): быстрый список подкатегорий; build_plan(): полный план и раскладка файлов
                     по подкатегориям; resolve_selection(): выбор пользователя + пересечения
  kv3.rs             ресурсный контейнер Source 2 + бинарный KV3 v1–v5 (LZ4/uncompressed/zstd)
  vdf.rs             парсер KeyValues (VDF) для chat_wheel и libraryfolders.vdf
  vpk/v2.rs          чтение pak01_dir.vpk (VPK v2), find_files_by_pattern (fnmatch-семантика)
  vpk/v1.rs          запись pak02_dir.vpk (VPK v1, данные внутри dir-файла)
  processor.rs       SoundProcessor: сборка pak02, output_path(), restore(), заглушки
  path_finder.rs     поиск Dota 2 (реестр, libraryfolders.vdf, дефолтные пути)
  folder_picker.rs   нативный выбор папки (IFileOpenDialog, COM, отдельный STA-поток)
  config.rs          Config: JSON, get_bool_opt; миграция старых ключей в GUI (cat_* / hero_full → sub_*)
  log.rs             Logger: файл %APPDATA%\DotaSoundSilencer\logs\app.log + подписчик (GUI/CLI)
  gui/
    mod.rs           GuiApp: состояние, события, воркер, раскладка окна
    theme.rs         палитра, шрифты, стили egui, константы геометрии
    widgets.rs       кастомные виджеты: кнопки, карточка категории (свёрнутая/раскрытая с подкатегориями), чипы, прогресс, ссылки
    dialogs.rs       модальные окна (сообщения, подтверждение, выбор пути)
assets/
  app_icon.png/.ico, silence_stub.vsnd_c, transparent_stub.vtex_c
  fonts/             Roboto Regular/Medium (Apache 2.0), DejaVuSans (DejaVu), лицензии
oldproject/          архив Python-версии (src, tools с vrf/vpk, docs, .venv) — не использовать
testdata/            локальные VPK (игнорируются git)
```

---

## 5. Ключевая логика

### Категории, подкатегории и селекторы (`categories.rs`)

Порядок `categories()` задаёт сетку 2×4. 8 основных категорий: `dota_plus`, `international`,
`community`, `team_fans` (вкл.), `hero_chat`, `taunts` (выкл.), `seasonal_events`, `sprays` (вкл.).
Внутри каждой — подкатегории (`SubGroup::Explicit` / `SubGroup::AutoDirs`); `SubDef`:
`id`, `label`, `default` (входит в рекомендуемый набор при включении категории), `selectors`,
`filter` (`None`/`WheelOnly`/`RegularOnly`/`Regex`), `warning`, `tooltip`.
`PathSelector` — fnmatch-паттерн (`**` поддержан), тип заглушки, исключения (префиксы, regex).
`ChatSelector` — скрипт, категории из `chat_wheel_categories.txt`, include/exclude regex.
`seasonal_events` использует `base_selectors` (полный старый набор) + классификацию файлов по
`FileFilter::Regex` (Crownfall, Dark Carnival, Frostivus, Diretide, Dragon's Blood, 10-летие, прочие).
`HANDLED_CHAT_CATEGORIES` / `IGNORED_CHAT_CATEGORIES` — известные 27 категорий колеса чата;
`guess_new_chat_parent` — эвристика для новых.

### Резолвер (`resolver.rs`)

1. `discover(reader)` — быстрый список подкатегорий для UI (VPK-лист + `chat_wheel_categories.txt`):
   явные `SubDef`, авто-папки (`AutoDirs`: `talentcontent/<dir>`, `teamfancontent/<dir>`), новые
   категории чата (`new_chat_<id>` = «Новое: <id>», default=false) и `soundboard_new`
   («Прочие звуки саундборда», default=true) при появлении незнакомых подпапок `soundboard/`.
2. `build_plan(reader, log)` — полный план: собирает `ChatCatalog`, читает скрипты (VDF) и
   `soundevents/*.vsndevts_c` (бинарный KV3: событие → `vsnd_files` → `compiled_file_path` → `.vsnd_c`),
   резолвит селекторы, применяет `FileFilter`. Файлы внутри категории раскладываются по
   подкатегориям **first-match** (подкатегории не пересекаются); авто-новые звуки саундборда
   (подпапки, не попавшие ни в одну подкатегорию) добавляются в `dota_plus:soundboard_new`.
   Исключения: `team_fans` минус полный набор `international` (54 файла TI2021).
3. `resolve_selection(plan, &[(cat, [sub_id])], log)` — объединяет выбранные подкатегории, логирует
   пересечения между выбранными категориями (warning + debug-список).
4. `plan_summary(plan)` — метаданные + счётчики для GUI (фоновый поток считает их при старте).
5. Результат: `Vec<(cat_id, BTreeMap<путь, тип заглушки>)>`.

### Повторное применение и откат

- `processor::build_pack` при каждом запуске удаляет старый `pak02_dir.vpk` и пишет новый только из
  текущего набора категорий → применение меньшего набора автоматически возвращает снятые категории.
- `processor::restore` удаляет `pak02_dir.vpk` целиком (кнопка «Восстановить всё»).
- `processor::mod_state(dota_path) -> Option<usize>` читает фактическое состояние архива мода
  (`vpk::v1::count_entries`): `None` — архива нет, `Some(n)` — есть, n записей. GUI показывает это в
  панели «Папка игры»: «Мод применён · N файлов» / «Мод не применён», обновляется при старте, смене
  пути, после применения и после отката.
- Если архив уже был до применения, в диалоге успеха добавляется строка о замене предыдущего набора.

### Форматы

- **VPK v2** (`pak01_dir.vpk`): сигнатура `0x55AA1234`, версия 2, заголовок 28 байт (sig, ver,
  tree_size, file_data_size, archive_md5, other_md5, sig_size), дерево расширение → папка → имя →
  запись 18 байт (crc, preload, archive, offset, length, terminator; при archive=0x7FFF —
  расширенная запись). Данные читаются лениво из `pak01_NNN.vpk` рядом с dir-файлом.
  В список попадают пути, проходящие ту же проверку, что старый regex (401 168 из 401 175; 7
  служебных записей с папкой-пробелом отбрасываются).
- **VPK v1** (`pak02_dir.vpk`): заголовок 12 байт (sig, 1, tree_size), дерево (ext → folder → name,
  запись 18 байт, archive=0x7FFF, terminator=0xFFFF), данные подряд в том же файле. Порядок в дереве:
  расширение → папка → имя (BTreeMap). CRC32 — стандартный IEEE.
- **Ресурс Source 2**: u32 размер, u16 headerVersion=12, u16 version, u32 blockOffset, u32 blockCount;
  таблица блоков по 12 байт (тип 4 символа, rel offset от позиции после типа, размер). Блок `DATA` —
  бинарный KV3.
- **KV3 v5** (актуальные `_c`): magic `KV3\x05`, GUID формата 16 байт, метод сжатия (0 нет, 1 LZ4 block,
  2 zstd), заголовок с размерами буферов/дорожек, буфер 1 (дорожки + строки), буфер 2 (длины объектов +
  дорожки + поток типов). Узлы типов 1–27 (см. `kv3.rs`). Версии 1–4 поддержаны в общем коде.
- **VDF**: кавычки, экранирование, `//` и `/* */`, BOM, unquoted-токены; повтор ключа перезаписывает.

---

## 6. Проверка на `testdata`

`testdata/pak01/` — `pak01_dir.vpk` + 35 чанков (~3,4 ГБ), необходимых для `chat_wheel*.txt` и
`soundevents/` (полный набор pak01 — 71,5 ГБ, не нужен); `testdata/dota_russian/` — `pak01_dir.vpk`
и `gameinfo.gi` языкового слоя. Тестовые данные в git не входят.

```powershell
$vpk = "testdata\pak01\pak01_dir.vpk"

# все soundevents разбираются
cargo run -- cli verify-kv3 --vpk $vpk

# сводка резолвера: по умолчанию все категории с рекомендуемыми подкатегориями (как safe)
cargo run -- cli resolve --vpk $vpk --json out_safe.json
cargo run -- cli resolve --vpk $vpk --hero-full --json out_full.json
# точечный выбор подкатегорий:
cargo run -- cli resolve --vpk $vpk --select "international:ti2021+ti10" --json out_custom.json

# сборка и откат на песочнице (game/dota — junction на testdata\pak01)
cmd /c mklink /J testdata\fake_dota\game\dota testdata\pak01
cargo run -- cli apply --dota testdata\fake_dota
cargo run -- cli restore --dota testdata\fake_dota
```

Ожидаемые значения на текущем testdata (совпадают с Python-эталоном из `oldproject`):

- `verify-kv3`: 955 файлов, 0 ошибок, 111 478 событий (111 271 с `vsnd_files`);
- safe: `dota_plus` 146, `international` 238, `community` 696, `team_fans` 1960, `hero_chat` 43,
  `taunts` 242, `seasonal_events` 101, `sprays` 1876; уникальных 5186; `pak02_dir.vpk` 8 984 176 байт;
- full (`--hero-full`): `hero_chat` 1242, уникальных 6381;
- подкатегории (файлов): dota_plus — soundboard_common 120, wheel 26; international — ti2021 54,
  ti10 17, ti11 38, ti12 34, ti13_vog 7, ti_legacy 88; community — season_11 214, season_12 221,
  season_13 243, community_broadcasts 18; team_fans — season_2..13 (200, 100, 130, 203, 92, 185,
  210, 186, 60, 48, 51, 48), ti_2021 22, ti_2022 192, ti_2023 233; hero_chat — wheel 43,
  regular 1199; taunts — voice 128, weapons 114; seasonal_events — crownfall 9, dark_carnival 19,
  frostivus 13, diretide 12, dragonblood 19, anniversary 8, other_events 21; sprays — textures 1875,
  sound 1. `soundboard_new` на текущем testdata отсутствует (все 86 файлов подпапок покрыты).
- GUI-выбор по умолчанию (6 категорий, hero_chat/taunts выкл.): 4901 уникальный файл (как у
  применённого мода v2.3); CLI default = все 8 категорий с рекомендуемыми подкатегориями = 5186.
- предупреждения: не найдено 2 + 4 события в `chat_wheel.txt` и 23 `teamfandom.ti2021.*`;
  пересечения `dota_plus`/`international` 77, `dota_plus`/`seasonal_events` 21,
  `international`/`community` 18 (в full ещё `hero_chat`/`taunts` 4).

`cargo test` — юнит-тесты `vdf` (2), `vpk::v2` (2), `categories` (3), `resolver` (2).

---

## 7. GUI

- Окно 960×868, минимум 880×720, стартует по центру; тёмная тема, вертикальный градиент фона.
- Блоки сверху вниз: шапка (иконка, название, версия-чип) → баннер про русскую озвучку →
  панель «ПАПКА ИГРЫ» (статус «Найдена», путь, «Изменить») → панель «ЧТО ОТКЛЮЧИТЬ»
  (счётчик-чип, «Выбрать все»/«Снять все», сетка 2×4 карточек) → кнопки «ПРИМЕНИТЬ МОД» /
  «Восстановить всё» → статус-строка (точка, статус, прогресс, «Журнал ▾») → сворачиваемый журнал →
  подвал со ссылками.
- Карточка категории (`widgets::category_card`): свёрнутая — обычная карточка сетки 2×4 (клик по
  ней переключает рекомендуемый набор подкатегорий / снимает все); шеврон `▾` справа раскрывает
  карточку **на всю ширину** с сеткой подкатегорий 2 колонки (одна раскрытая за раз; при нечётном
  индексе раскрытой карточки перед ней остаётся одна карточка в ряду — как в CSS grid).
  Чекбокс основной категории отражает «выбрана хотя бы одна подкатегория»; клик по нему при
  выключенной категории включает подкатегории с `default=true` (у `hero_chat` — только безопасные
  «Специальные реплики колеса»), при включённой — снимает все. Строка подкатегории: чекбокс +
  название + счётчик файлов + бейдж «новое» (авто) / `⚠` (полный режим героев, амбер).
  Счётчики приходят из фонового `build_plan` (событие `Plan`, `Event::Plan`), до этого — без цифр.
  Состояния hover/checked анимируются, checked-карточка — синяя рамка и тон фона.
- Дизайн-система: палитра и геометрия в `gui/theme.rs` (радиусы: панель 16, карточка 12, поле 10,
  кнопка 11; вертикальный шаг 12, боковые поля 24). Новые элементы делать только из палитры и
  виджетов `gui/widgets.rs`, не тащить дефолтные контролы egui.
- `style.interaction.selectable_labels = false` — текст в лейблах не выделяется мышью (иначе синие
  блоки выделения на баннере/подписях). Текстовые поля ввода (`TextEdit`) это не затрагивает.
- Тяжёлая работа — в `std::thread`, события (`Log`, `Progress`, `Finished`, `Plan`) идут через
  `mpsc`-канал; прогресс шлётся не чаще, чем раз в 16 файлов. Потоки нумеруются `plan_generation`,
  чтобы устаревший `Plan` после смены пути игнорировался.
- Иконка окна и ресурс exe — из `assets/app_icon.png/.ico`.
- Отладочные снимки: `SILENCER_SCREENSHOT=<путь.png>` (+ `SILENCER_SCREENSHOT_DELAY=<кадры>`);
  `SILENCER_EXPANDED=<category_id>` — сразу раскрыть карточку категории для проверки дизайна.
- Диалоги — `egui::Modal` (`gui/dialogs.rs`): сообщения/подтверждения, выбор пути с валидацией.
  «Обзор…» вызывает `folder_picker::pick_folder` (IFileOpenDialog в отдельном STA-потоке).

---

## 8. Конфиг и логи

| Что | Путь |
|---|---|
| `config.json` | `<папка exe>\DotaSoundSilencer\config.json`; если папка недоступна для записи — `%APPDATA%\DotaSoundSilencer\config.json` |
| `app.log` | `%APPDATA%\DotaSoundSilencer\logs\app.log` |

Ключи: `dota_path` и `sub_<категория>_<подкатегория>` (bool) для каждого раздела. Миграция в GUI
(`init_subs`): если для категории ещё нет `sub_*`-ключей, берётся старый `cat_<id>` (или
`category.default`); для `hero_chat` — `cat_hero_chat` + `hero_full` (`hero_full=true` включает
подкатегорию `regular`); `cat_wheel_sounds`/`cat_sprays` из ещё более старых версий читаются как
`cat_<id>` через `Config::get_bool_opt` при первом запуске. Если у категории уже есть `sub_*`-ключи,
новый (авто) раздел при активной категории получает свой `default`, при выключенной — false;
явно сохранённый ключ всегда приоритетнее. `hero_full` и `cat_<id>` больше не пишутся.

---

## 9. Подводные камни

1. `AudioLanguage = russian` — без русской озвучки мод не работает.
2. `pak02_dir.vpk` должен быть VPK **v1** (его читает `dota_russian`); `pak01` — VPK v2.
3. `pak01_dir.vpk` сам по себе содержит только дерево; для чтения файлов нужны соответствующие
   чанки `pak01_NNN.vpk` в той же папке (в `testdata` скопированы только необходимые 35).
4. Бинарный KV3 в игре — версия 5 с LZ4; старый VRF 19.2 не умел тип узла 26 (UINT32_ZERO/ONE),
   наш парсер умеет все типы 1–27.
5. `PathSelector` без `**`: `fnmatch`-семантика (регистр не важен, `*` матчит `/`).
6. `ChatSelector` без `categories` и `include_regex` выбирает все сообщения скрипта, прошедшие
   `exclude_regex` (так работает подкатегория `dota_plus:wheel`).
6a. Подкатегории одной категории не пересекаются (first-match). Не добавлять в ранние подкатегории
   широкие пути, которых не было в старом наборе категории (например, целые `sounds/vo/event_*`):
   это заглушит лишние файлы и сломает паритет с `oldproject`-эталоном — для событий используется
   классификация по regex внутри старого пула (`base_selectors`).
6b. «Новое»: незнакомые категории из `chat_wheel_categories.txt` → `new_chat_<id>` (default=false,
   родитель по `guess_new_chat_parent`); незнакомые подпапки `soundboard/` → `dota_plus:soundboard_new`
   (default=true); новые папки сезонов/команд и спреи подхватываются структурно. Не расширять
   авто-эвристики на произвольные пути без проверки на текущем `testdata` (иначе появятся ложные
   «новые» разделы).
7. После обновлений Dota 2 мод нужно применять заново — по дизайну.
8. Release-сборка без консоли (`windows_subsystem = "windows"`); CLI-вывод смотреть из debug или через
   перенаправление в пайп.
9. `rfd` и подобные крейты с build-script-бинарниками не добавлять: Kaspersky ругался на build-script
   `rfd`. Для диалогов используется `windows` crate напрямую.
10. Не добавлять `assert!`/панику на пользовательских данных: ошибки возвращать через `Result` и
    показывать в журнале/диалоге.

---

## 10. Чек-лист изменений

- `cargo build` без предупреждений, `cargo test` зелёный.
- Для изменений резолвера/категорий — `verify-kv3` + `resolve` (safe и full) на `testdata`, сверка
  количеств из §6; для изменений VPK-записи — `apply` на песочнице и проверка `pak02_dir.vpk`
  (список и содержимое можно проверить `oldproject\tools\vrf\vrf_cli.exe --vpk_list`).
- Для изменений GUI — снимок окна через `SILENCER_SCREENSHOT` (+ `SILENCER_EXPANDED=<cat>`) и
  визуальная проверка; для новых подкатегорий — сверка счётчиков из §6 (через `resolve --json` и
  вывод `cli`).
- Обновить этот файл/README при изменении поведения или структуры.
