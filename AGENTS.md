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
  categories.rs      8 категорий, PathSelector/ChatSelector, тексты UI
  resolver.rs        ChatCatalog + CategoryResolver: chat_wheel, soundevents, safe/full, пересечения
  kv3.rs             ресурсный контейнер Source 2 + бинарный KV3 v1–v5 (LZ4/uncompressed/zstd)
  vdf.rs             парсер KeyValues (VDF) для chat_wheel и libraryfolders.vdf
  vpk/v2.rs          чтение pak01_dir.vpk (VPK v2), find_files_by_pattern (fnmatch-семантика)
  vpk/v1.rs          запись pak02_dir.vpk (VPK v1, данные внутри dir-файла)
  processor.rs       SoundProcessor: сборка pak02, output_path(), restore(), заглушки
  path_finder.rs     поиск Dota 2 (реестр, libraryfolders.vdf, дефолтные пути)
  folder_picker.rs   нативный выбор папки (IFileOpenDialog, COM, отдельный STA-поток)
  config.rs          Config: JSON, миграция cat_wheel_sounds/cat_sprays, hero_full
  log.rs             Logger: файл %APPDATA%\DotaSoundSilencer\logs\app.log + подписчик (GUI/CLI)
  gui/
    mod.rs           GuiApp: состояние, события, воркер, раскладка окна
    theme.rs         палитра, шрифты, стили egui, константы геометрии
    widgets.rs       кастомные виджеты: кнопки, карточка категории, чипы, прогресс, ссылки
    dialogs.rs       модальные окна (сообщения, подтверждение, выбор пути)
assets/
  app_icon.png/.ico, silence_stub.vsnd_c, transparent_stub.vtex_c
  fonts/             Roboto Regular/Medium (Apache 2.0), DejaVuSans (DejaVu), лицензии
oldproject/          архив Python-версии (src, tools с vrf/vpk, docs, .venv) — не использовать
testdata/            локальные VPK (игнорируются git)
```

---

## 5. Ключевая логика

### Категории и селекторы (`categories.rs`)

Порядок `categories()` задаёт сетку 2×4. ID: `dota_plus`, `international`, `community`, `team_fans`
(вкл.), `hero_chat`, `taunts` (выкл.), `seasonal_events`, `sprays` (вкл.).
`PathSelector` — fnmatch-паттерн (`**` поддержан), тип заглушки (`sound`/`texture`), исключения
(префиксы, regex). `ChatSelector` — скрипт, категории из `chat_wheel_categories.txt`, include/exclude regex.

### Резолвер (`resolver.rs`)

1. Зависимости: `team_fans` исключает файлы категории `international`.
2. Скрипты `chat_wheel*.txt` читаются из VPK и парсятся VDF (корень `chat_wheel`).
3. `soundevents/*.vsndevts_c` читаются из VPK и парсятся как `kv3::parse_resource`:
   событие → `vsnd_files` (строка или массив) → `compiled_file_path` → `.vsnd_c` в индексе VPK.
4. Сообщения: `messages` + `hero_messages`; учитываются `categories`/`include_regex`/`exclude_regex`
   (поиск по `message_id\nevent\nотсортированные файлы`, без учёта регистра).
5. `hero_chat` safe mode: только basename по `*_wheel_*`; full — все.
6. Исключения категорий и логирование пересечений (warning + debug-список).
7. Результат: `Vec<(cat_id, BTreeMap<путь, тип заглушки>)>`.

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

# сводка резолвера (safe / full)
cargo run -- cli resolve --vpk $vpk --json out_safe.json
cargo run -- cli resolve --vpk $vpk --hero-full --json out_full.json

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
- предупреждения: не найдено 2 + 4 события в `chat_wheel.txt` и 23 `teamfandom.ti2021.*`;
  пересечения `dota_plus`/`international` 77, `dota_plus`/`seasonal_events` 21,
  `international`/`community` 18 (в full ещё `hero_chat`/`taunts` 4).

`cargo test` — юнит-тесты `vdf` и `vpk::v2`.

---

## 7. GUI

- Окно 960×868, минимум 880×720, стартует по центру; тёмная тема, вертикальный градиент фона.
- Блоки сверху вниз: шапка (иконка, название, версия-чип) → баннер про русскую озвучку →
  панель «ПАПКА ИГРЫ» (статус «Найдена», путь, «Изменить») → панель «ЧТО ОТКЛЮЧИТЬ»
  (счётчик-чип, «Выбрать все»/«Снять все», сетка 2×4 карточек) → кнопки «ПРИМЕНИТЬ МОД» /
  «Восстановить всё» → статус-строка (точка, статус, прогресс, «Журнал ▾») → сворачиваемый журнал →
  подвал со ссылками.
- Карточка категории (`widgets::category_card`) целиком кликабельна; у `hero_chat` есть
  под-чекбокс «Отключить всё, включая обычные реплики» (амбер, доступен при включённой категории).
  Состояния: hover/checked анимируются (`animate_bool_with_time`), checked-карточка подсвечивается
  синей рамкой и тоном фона. Тултипы — описание + предупреждение категории.
- Дизайн-система: палитра и геометрия в `gui/theme.rs` (радиусы: панель 16, карточка 12, поле 10,
  кнопка 11; вертикальный шаг 12, боковые поля 24). Новые элементы делать только из палитры и
  виджетов `gui/widgets.rs`, не тащить дефолтные контролы egui.
- `style.interaction.selectable_labels = false` — текст в лейблах не выделяется мышью (иначе синие
  блоки выделения на баннере/подписях). Текстовые поля ввода (`TextEdit`) это не затрагивает.
- Тяжёлая работа — в `std::thread`, события (`Log`, `Progress`, `Finished`) идут через `mpsc`-канал;
  прогресс шлётся не чаще, чем раз в 16 файлов.
- Иконка окна и ресурс exe — из `assets/app_icon.png/.ico`.
- Отладочный снимок: `SILENCER_SCREENSHOT=<путь.png>` (+ `SILENCER_SCREENSHOT_DELAY=<кадры>`).
- Диалоги — `egui::Modal` (`gui/dialogs.rs`): сообщения/подтверждения, выбор пути с валидацией.
  «Обзор…» вызывает `folder_picker::pick_folder` (IFileOpenDialog в отдельном STA-потоке).

---

## 8. Конфиг и логи

| Что | Путь |
|---|---|
| `config.json` | `<папка exe>\DotaSoundSilencer\config.json`; если папка недоступна для записи — `%APPDATA%\DotaSoundSilencer\config.json` |
| `app.log` | `%APPDATA%\DotaSoundSilencer\logs\app.log` |

Ключи: `dota_path`, `cat_<id>` для 8 категорий, `hero_full`. Миграция: `cat_wheel_sounds` → пять
звуковых категорий (`cat_dota_plus`, `cat_international`, `cat_community`, `cat_team_fans`,
`cat_seasonal_events`), `cat_sprays` → `cat_sprays`; `hero_full` по умолчанию false.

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
   `exclude_regex` (так работает `dota_plus`).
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
- Для изменений GUI — снимок окна через `SILENCER_SCREENSHOT` и визуальная проверка.
- Обновить этот файл/README при изменении поведения или структуры.
