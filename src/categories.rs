//! Категории и подкатегории — data-driven описание.
//!
//! Восемь основных категорий; внутри каждой — подкатегории, которые можно включать
//! независимо. Часть подкатегорий статические (селекторы), часть — автоматические
//! (папки сезонов/команд, новые категории колеса чата из обновлений игры).

pub const MAIN_CHAT_SCRIPT: &str = "scripts/chat_wheel.txt";
pub const CHAT_CATEGORIES_SCRIPT: &str = "scripts/chat_wheel_categories.txt";
pub const HERO_CHAT_SCRIPT: &str = "scripts/chat_wheel_heroes.txt";
pub const TI2021_CHAT_SCRIPT: &str = "scripts/chat_wheels/ti2021_casters_chat_wheel.txt";

pub const TI_PATTERN: &str = r"(?:^|[_.\-/])ti_?\d+|the_?international|voice_?of_?god|voiceofgod";
pub const EVENT_PATTERN: &str = r"crownfall|dark_carnival|frostivus|diretide|fall_?2021|greevil|new_?bloom|new_?year|winter_?2021|halloween|dota_10th_anniversary|announcer_dlc_gaben|(?:^|[_.\-/])ddb_";

/// Устаревший ключ конфига (полный режим реплик героев) — используется только при миграции.
pub const HERO_FULL_CONFIG_KEY: &str = "hero_full";

/// Категории колеса чата, которые обрабатываются явными селекторами.
pub const HANDLED_CHAT_CATEGORIES: &[&str] = &[
    "dota_plus_sounds",
    "voice_of_god",
    "ti13_caster_chat_wheel_legacy",
    "ti12_caster_chat_wheel_en",
    "ti12_caster_chat_wheel_sp",
    "ti12_caster_chat_wheel_pt",
    "ti12_caster_chat_wheel_ru",
    "ti12_caster_chat_wheel_cn",
    "ti12_caster_chat_wheel_legacy",
    "crownfall_chat_wheel",
    "dark_carnival_chat_wheel",
    "frostivus_2024_sounds",
    "dota_10th_anniversary",
];

/// Категории колеса чата, которые сознательно не отключаются (обычные фразы и спреи).
pub const IGNORED_CHAT_CATEGORIES: &[&str] = &[
    "positioning",
    "status",
    "enemy",
    "lane",
    "items",
    "neutrals",
    "misc",
    "flavor",
    "dota_guild_rewards",
    "crownfall_sprays",
    "frostivus_2024_sprays",
    "frostivus_2023_sprays",
    "monster_hunter_sprays",
    "dark_carnival_sprays",
];

pub fn is_known_chat_category(id: &str) -> bool {
    HANDLED_CHAT_CATEGORIES.contains(&id) || IGNORED_CHAT_CATEGORIES.contains(&id)
}

/// Куда положить новую (неизвестную) категорию колеса чата из обновления игры.
pub fn guess_new_chat_parent(id: &str) -> &'static str {
    let l = id.to_lowercase();
    let intl = l.contains("international")
        || l.contains("caster")
        || l.contains("voice_of_god")
        || l.contains("voiceofgod")
        || l.starts_with("ti")
        || l.contains("_ti");
    if intl {
        return "international";
    }
    let event_words = [
        "crownfall",
        "frostivus",
        "diretide",
        "dark_carnival",
        "carnival",
        "newyear",
        "new_year",
        "halloween",
        "anniversary",
        "event",
        "fall20",
        "greevil",
        "frost",
        "winter",
        "spring",
        "summer",
        "autumn",
        "holiday",
        "midway",
        "madness",
    ];
    if l.contains("spray") {
        return "sprays";
    }
    if event_words.iter().any(|w| l.contains(w)) {
        return "seasonal_events";
    }
    "dota_plus"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StubKind {
    Sound,
    Texture,
}

impl StubKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            StubKind::Sound => "sound",
            StubKind::Texture => "texture",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PathSelector {
    pub pattern: String,
    pub stub: StubKind,
    pub exclude_prefixes: Vec<String>,
    pub exclude_regex: Option<String>,
}

impl PathSelector {
    pub fn new(pattern: &str, stub: StubKind) -> Self {
        PathSelector {
            pattern: pattern.to_string(),
            stub,
            exclude_prefixes: Vec::new(),
            exclude_regex: None,
        }
    }

    pub fn exclude_prefixes(mut self, prefixes: &[&str]) -> Self {
        self.exclude_prefixes = prefixes.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn exclude_regex(mut self, regex: &str) -> Self {
        self.exclude_regex = Some(regex.to_string());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChatSelector {
    pub script: String,
    pub categories: Vec<String>,
    pub category_script: String,
    pub include_regex: Option<String>,
    pub exclude_regex: Option<String>,
}

impl ChatSelector {
    pub fn new() -> Self {
        ChatSelector {
            script: MAIN_CHAT_SCRIPT.to_string(),
            categories: Vec::new(),
            category_script: CHAT_CATEGORIES_SCRIPT.to_string(),
            include_regex: None,
            exclude_regex: None,
        }
    }

    pub fn script(mut self, script: &str) -> Self {
        self.script = script.to_string();
        self
    }

    pub fn categories(mut self, categories: &[&str]) -> Self {
        self.categories = categories.iter().map(|s| s.to_string()).collect();
        self
    }

    pub fn include_regex(mut self, regex: &str) -> Self {
        self.include_regex = Some(regex.to_string());
        self
    }

    pub fn exclude_regex(mut self, regex: &str) -> Self {
        self.exclude_regex = Some(regex.to_string());
        self
    }
}

impl Default for ChatSelector {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub enum Selector {
    Path(PathSelector),
    Chat(ChatSelector),
}

/// Дополнительный фильтр файлов внутри подкатегории (после разрешения селекторов).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFilter {
    None,
    /// Только файлы `*_wheel_*` (безопасный режим реплик героев).
    WheelOnly,
    /// Всё, кроме `*_wheel_*` (обычные реплики героев).
    RegularOnly,
    /// Фильтр по регулярному выражению на путь (для классификации событий).
    Regex(&'static str),
}

#[derive(Debug, Clone)]
pub struct SubDef {
    pub id: &'static str,
    pub label: &'static str,
    pub default: bool,
    pub selectors: Vec<Selector>,
    pub filter: FileFilter,
    pub warning: &'static str,
    pub tooltip: &'static str,
}

/// Автоматические подкатегории по папкам внутри `prefix` (сезоны, команды, TI-годы).
#[derive(Debug, Clone)]
pub struct AutoDirsDef {
    pub prefix: &'static str,
    pub exclude_regex: Option<&'static str>,
    pub default: bool,
}

#[derive(Debug, Clone)]
pub enum SubGroup {
    Explicit(SubDef),
    AutoDirs(AutoDirsDef),
}

#[derive(Debug, Clone)]
pub struct Category {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default: bool,
    pub tooltip: &'static str,
    pub exclude_categories: Vec<&'static str>,
    /// Селекторы уровня категории (когда подкатегории — это классификация файлов по regex).
    pub base_selectors: Vec<Selector>,
    pub subs: Vec<SubGroup>,
}

fn ti_or_event_regex() -> String {
    format!("{TI_PATTERN}|{EVENT_PATTERN}")
}

fn path(pattern: &str, stub: StubKind) -> Selector {
    Selector::Path(PathSelector::new(pattern, stub))
}

fn chat(sel: ChatSelector) -> Selector {
    Selector::Chat(sel)
}

fn sub(
    id: &'static str,
    label: &'static str,
    default: bool,
    selectors: Vec<Selector>,
    filter: FileFilter,
    warning: &'static str,
    tooltip: &'static str,
) -> SubGroup {
    SubGroup::Explicit(SubDef {
        id,
        label,
        default,
        selectors,
        filter,
        warning,
        tooltip,
    })
}

const TI12_CATEGORIES: &[&str] = &[
    "ti12_caster_chat_wheel_en",
    "ti12_caster_chat_wheel_sp",
    "ti12_caster_chat_wheel_pt",
    "ti12_caster_chat_wheel_ru",
    "ti12_caster_chat_wheel_cn",
    "ti12_caster_chat_wheel_legacy",
];

fn seasonal_base_selectors() -> Vec<Selector> {
    vec![
        chat(
            ChatSelector::new()
                .categories(&[
                    "crownfall_chat_wheel",
                    "dark_carnival_chat_wheel",
                    "frostivus_2024_sounds",
                    "dota_10th_anniversary",
                ])
                .include_regex(EVENT_PATTERN),
        ),
        path("sounds/misc/chatwheel/**/*.vsnd_c", StubKind::Sound),
        path("sounds/misc/soundboard/fall2021*.vsnd_c", StubKind::Sound),
        path("sounds/misc/soundboard/diretide*.vsnd_c", StubKind::Sound),
        path("sounds/misc/soundboard/frostivus*.vsnd_c", StubKind::Sound),
        path("sounds/misc/soundboard/greevil*.vsnd_c", StubKind::Sound),
    ]
}

/// Категории в том же порядке, что и раньше (порядок задаёт сетку 2×4 в UI).
pub fn categories() -> Vec<Category> {
    let ti_or_event = ti_or_event_regex();
    vec![
        Category {
            id: "dota_plus",
            label: "Dota Plus и саундборд",
            description: "Классические и общие звуковые эффекты",
            default: true,
            tooltip: "Барабанная дробь, сверчки, смех, аплодисменты и другие общие эффекты колеса чата.",
            exclude_categories: Vec::new(),
            base_selectors: Vec::new(),
            subs: vec![
                sub(
                    "soundboard_common",
                    "Общие эффекты саундборда",
                    true,
                    vec![Selector::Path(
                        PathSelector::new("sounds/misc/soundboard/**/*.vsnd_c", StubKind::Sound)
                            .exclude_regex(&format!("{ti_or_event}|soundboard/[^/]+/")),
                    )],
                    FileFilter::None,
                    "",
                    "Общие звуки саундборда: смех, аплодисменты, барабанная дробь, животные и другие эффекты колеса чата.",
                ),
                sub(
                    "wheel",
                    "Реплики Dota Plus в колесе",
                    true,
                    vec![
                        chat(ChatSelector::new().categories(&["dota_plus_sounds"])),
                        chat(ChatSelector::new().exclude_regex(&ti_or_event)),
                    ],
                    FileFilter::None,
                    "",
                    "Реплики из категории Dota Plus в колесе чата и прочие общие сообщения.",
                ),
            ],
        },
        Category {
            id: "international",
            label: "The International",
            description: "Комментаторы и эффекты TI разных лет",
            default: true,
            tooltip: "TI10–TI13, старые сообщения TI, отдельный набор комментаторов TI2021 и Voice of God 2025.",
            exclude_categories: Vec::new(),
            base_selectors: Vec::new(),
            subs: vec![
                sub(
                    "ti2021",
                    "TI2021 — набор комментаторов",
                    true,
                    vec![chat(ChatSelector::new().script(TI2021_CHAT_SCRIPT))],
                    FileFilter::None,
                    "",
                    "Отдельный набор комментаторов TI2021 (teamfancontent/ti_2021).",
                ),
                sub(
                    "ti10",
                    "TI10",
                    true,
                    vec![path("sounds/misc/soundboard/ti10*.vsnd_c", StubKind::Sound)],
                    FileFilter::None,
                    "",
                    "Звуки саундборда The International 10 (ti10_truesight и награды события).",
                ),
                sub(
                    "ti11",
                    "TI11",
                    true,
                    vec![path("sounds/misc/soundboard/ti11*.vsnd_c", StubKind::Sound)],
                    FileFilter::None,
                    "",
                    "Звуки саундборда The International 11.",
                ),
                sub(
                    "ti12",
                    "TI12",
                    true,
                    vec![
                        path("sounds/misc/soundboard/ti12*.vsnd_c", StubKind::Sound),
                        chat(ChatSelector::new().categories(TI12_CATEGORIES)),
                    ],
                    FileFilter::None,
                    "",
                    "Реплики и эффекты комментаторов The International 12.",
                ),
                sub(
                    "ti13_vog",
                    "TI13 и Voice of God",
                    true,
                    vec![chat(
                        ChatSelector::new().categories(&["voice_of_god", "ti13_caster_chat_wheel_legacy"]),
                    )],
                    FileFilter::None,
                    "",
                    "Комментаторы The International 13 и Voice of God 2025.",
                ),
                sub(
                    "ti_legacy",
                    "Прочие реплики TI",
                    true,
                    vec![
                        chat(ChatSelector::new().include_regex(TI_PATTERN)),
                        path("sounds/misc/soundboard/ti*.vsnd_c", StubKind::Sound),
                    ],
                    FileFilter::None,
                    "",
                    "Старые реплики комментаторов и эффекты TI, не вошедшие в наборы по годам.",
                ),
            ],
        },
        Category {
            id: "community",
            label: "Кастеры и сообщество",
            description: "Пакеты личностей сообщества, сезоны 11–13",
            default: true,
            tooltip: "Звуковые наборы из sounds/talentcontent. Командные фанатские наборы сюда не входят.",
            exclude_categories: Vec::new(),
            base_selectors: Vec::new(),
            subs: vec![
                SubGroup::AutoDirs(AutoDirsDef {
                    prefix: "sounds/talentcontent",
                    exclude_regex: Some("community_broadcasts/"),
                    default: true,
                }),
                sub(
                    "community_broadcasts",
                    "Community Broadcasts",
                    true,
                    vec![path(
                        "sounds/talentcontent/*/community_broadcasts/*.vsnd_c",
                        StubKind::Sound,
                    )],
                    FileFilter::None,
                    "",
                    "Реплики сообщества из Community Broadcasts (входят в сезоны 12–13).",
                ),
            ],
        },
        Category {
            id: "team_fans",
            label: "Фанатские наборы команд",
            description: "Сезонные и командные наборы, кроме TI2021",
            default: true,
            tooltip: "Содержимое sounds/teamfancontent. Файлы отдельного набора комментаторов TI2021 относятся к The International.",
            exclude_categories: vec!["international"],
            base_selectors: Vec::new(),
            subs: vec![SubGroup::AutoDirs(AutoDirsDef {
                prefix: "sounds/teamfancontent",
                exclude_regex: None,
                default: true,
            })],
        },
        Category {
            id: "hero_chat",
            label: "Реплики героев в колесе",
            description: "По умолчанию только специальные реплики",
            default: false,
            tooltip: "Официальные сообщения из chat_wheel_heroes.txt. Безопасный режим выбирает только выделенные файлы *_wheel_*.",
            exclude_categories: Vec::new(),
            base_selectors: Vec::new(),
            subs: vec![
                sub(
                    "wheel",
                    "Специальные реплики колеса",
                    true,
                    vec![chat(ChatSelector::new().script(HERO_CHAT_SCRIPT))],
                    FileFilter::WheelOnly,
                    "",
                    "Безопасный режим: только специальные реплики героев для колеса чата (файлы *_wheel_*).",
                ),
                sub(
                    "regular",
                    "Остальные реплики героев",
                    false,
                    vec![chat(ChatSelector::new().script(HERO_CHAT_SCRIPT))],
                    FileFilter::RegularOnly,
                    "Заглушает часть обычных реплик героев вне колеса чата.",
                    "Полный режим: все реплики героев из chat_wheel_heroes.txt, включая обычные.",
                ),
            ],
        },
        Category {
            id: "taunts",
            label: "Насмешки героев",
            description: "Только звук, без изменения анимаций",
            default: false,
            tooltip: "Голосовые и игровые звуки обычных насмешек. Siltbreaker, модели, анимации и частицы не затрагиваются.",
            exclude_categories: Vec::new(),
            base_selectors: Vec::new(),
            subs: vec![
                sub(
                    "voice",
                    "Голосовые насмешки",
                    true,
                    vec![Selector::Path(
                        PathSelector::new("sounds/vo/**/*taunt*.vsnd_c", StubKind::Sound)
                            .exclude_prefixes(&["sounds/vo/siltbreaker/"]),
                    )],
                    FileFilter::None,
                    "",
                    "Голосовые реплики насмешек героев (sounds/vo).",
                ),
                sub(
                    "weapons",
                    "Звуки насмешек (оружие и эффекты)",
                    true,
                    vec![path("sounds/weapons/hero/**/*taunt*.vsnd_c", StubKind::Sound)],
                    FileFilter::None,
                    "",
                    "Игровые звуки насмешек из sounds/weapons/hero.",
                ),
            ],
        },
        Category {
            id: "seasonal_events",
            label: "Реплики сезонных событий",
            description: "Crownfall, Diretide, Frostivus и другие",
            default: true,
            tooltip: "Точные сообщения Crownfall, Dark Carnival, Frostivus, Dragon's Blood, Diretide, fall2021 и 10-летия Dota 2.",
            exclude_categories: Vec::new(),
            base_selectors: seasonal_base_selectors(),
            subs: vec![
                sub(
                    "crownfall",
                    "Crownfall",
                    true,
                    vec![],
                    FileFilter::Regex(r"crownfall|queen_imperia|imperia_"),
                    "",
                    "Реплики и звуки события Crownfall.",
                ),
                sub(
                    "dark_carnival",
                    "Dark Carnival",
                    true,
                    vec![],
                    FileFilter::Regex(r"dark_carnival|midway_of_madness|dc01_|dc02_"),
                    "",
                    "Реплики и звуки Dark Carnival и Midway of Madness.",
                ),
                sub(
                    "frostivus",
                    "Frostivus и Greeviling",
                    true,
                    vec![],
                    FileFilter::Regex(r"frostivus|greevil|sleighbells|champagne_celebration|tusk/penguin"),
                    "",
                    "Зимние события: Frostivus, Greeviling, праздничные эффекты.",
                ),
                sub(
                    "diretide",
                    "Diretide",
                    true,
                    vec![],
                    FileFilter::Regex(r"diretide"),
                    "",
                    "Реплики и звуки события Diretide.",
                ),
                sub(
                    "dragonblood",
                    "Dragon's Blood (ddb)",
                    true,
                    vec![],
                    FileFilter::Regex(r"chatwheel/ddb_"),
                    "",
                    "Реплики из аниме-события Dragon's Blood.",
                ),
                sub(
                    "anniversary",
                    "10-летие Dota 2",
                    true,
                    vec![],
                    FileFilter::Regex(r"announcer_dlc_gaben_killing_spree"),
                    "",
                    "Реплики из празднования 10-летия Dota 2.",
                ),
                sub(
                    "other_events",
                    "Прочие события",
                    true,
                    vec![],
                    FileFilter::None,
                    "",
                    "fall2021, Новый год, хеллоуинские насмешки и другие события.",
                ),
            ],
        },
        Category {
            id: "sprays",
            label: "Граффити и звук напыления",
            description: "Прозрачные текстуры и тишина при напылении",
            default: true,
            tooltip: "Все текстуры из materials/particle/sprays и звук spraypaint. Другие визуальные эффекты не изменяются.",
            exclude_categories: Vec::new(),
            base_selectors: Vec::new(),
            subs: vec![
                sub(
                    "textures",
                    "Текстуры граффити",
                    true,
                    vec![path("materials/particle/sprays/**/*.vtex_c", StubKind::Texture)],
                    FileFilter::None,
                    "",
                    "Все текстуры граффити из materials/particle/sprays заменяются прозрачной.",
                ),
                sub(
                    "sound",
                    "Звук напыления",
                    true,
                    vec![path("sounds/misc/spraypaint.vsnd_c", StubKind::Sound)],
                    FileFilter::None,
                    "",
                    "Звук напыления граффити заменяется тишиной.",
                ),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_chat_parent_heuristics() {
        assert_eq!(guess_new_chat_parent("ti14_caster_chat_wheel_en"), "international");
        assert_eq!(guess_new_chat_parent("voice_of_god_2027"), "international");
        assert_eq!(guess_new_chat_parent("frostivus_2026_sounds"), "seasonal_events");
        assert_eq!(guess_new_chat_parent("crownfall_part2_chat_wheel"), "seasonal_events");
        assert_eq!(guess_new_chat_parent("dota_plus_sounds_2027"), "dota_plus");
        assert_eq!(guess_new_chat_parent("newyear_sprays"), "sprays");
    }

    #[test]
    fn current_chat_categories_are_known() {
        for id in HANDLED_CHAT_CATEGORIES.iter().chain(IGNORED_CHAT_CATEGORIES.iter()) {
            assert!(is_known_chat_category(id));
        }
        assert_eq!(HANDLED_CHAT_CATEGORIES.len(), 13);
        assert_eq!(IGNORED_CHAT_CATEGORIES.len(), 14);
    }

    #[test]
    fn categories_have_subs() {
        let cats = categories();
        assert_eq!(cats.len(), 8);
        for c in &cats {
            assert!(!c.subs.is_empty(), "категория {} без подкатегорий", c.id);
        }
    }
}
