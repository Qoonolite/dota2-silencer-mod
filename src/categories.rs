//! Категории и селекторы — порт `src/core/categories.py` один-в-один.

pub const MAIN_CHAT_SCRIPT: &str = "scripts/chat_wheel.txt";
pub const CHAT_CATEGORIES_SCRIPT: &str = "scripts/chat_wheel_categories.txt";
pub const HERO_CHAT_SCRIPT: &str = "scripts/chat_wheel_heroes.txt";
pub const TI2021_CHAT_SCRIPT: &str = "scripts/chat_wheels/ti2021_casters_chat_wheel.txt";

pub const TI_PATTERN: &str = r"(?:^|[_.\-/])ti_?\d+|the_?international|voice_?of_?god|voiceofgod";
pub const EVENT_PATTERN: &str = r"crownfall|dark_carnival|frostivus|diretide|fall_?2021|greevil|new_?bloom|new_?year|winter_?2021|halloween|dota_10th_anniversary|announcer_dlc_gaben|(?:^|[_.\-/])ddb_";

pub const HERO_FULL_CONFIG_KEY: &str = "hero_full";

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

#[derive(Debug, Clone)]
pub struct Category {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default: bool,
    pub selectors: Vec<Selector>,
    pub tooltip: &'static str,
    pub warning: &'static str,
    pub safe_file_pattern: Option<&'static str>,
    pub exclude_categories: Vec<&'static str>,
}

fn ti_or_event_regex() -> String {
    format!("{TI_PATTERN}|{EVENT_PATTERN}")
}

/// Категории в том же порядке, что и в Python-версии (порядок задаёт сетку 2×4 в UI).
pub fn categories() -> Vec<Category> {
    vec![
        Category {
            id: "dota_plus",
            label: "Dota Plus и саундборд",
            description: "Классические и общие звуковые эффекты",
            default: true,
            selectors: vec![
                Selector::Path(
                    PathSelector::new("sounds/misc/soundboard/**/*.vsnd_c", StubKind::Sound)
                        .exclude_regex(&ti_or_event_regex()),
                ),
                Selector::Chat(ChatSelector::new().categories(&["dota_plus_sounds"])),
                Selector::Chat(ChatSelector::new().exclude_regex(&ti_or_event_regex())),
            ],
            tooltip: "Барабанная дробь, сверчки, смех, аплодисменты и другие общие эффекты колеса чата.",
            warning: "",
            safe_file_pattern: None,
            exclude_categories: Vec::new(),
        },
        Category {
            id: "international",
            label: "The International",
            description: "Комментаторы и эффекты TI разных лет",
            default: true,
            selectors: vec![
                Selector::Path(PathSelector::new("sounds/misc/soundboard/ti*.vsnd_c", StubKind::Sound)),
                Selector::Chat(
                    ChatSelector::new()
                        .categories(&[
                            "voice_of_god",
                            "ti13_caster_chat_wheel_legacy",
                            "ti12_caster_chat_wheel_en",
                            "ti12_caster_chat_wheel_sp",
                            "ti12_caster_chat_wheel_pt",
                            "ti12_caster_chat_wheel_ru",
                            "ti12_caster_chat_wheel_cn",
                            "ti12_caster_chat_wheel_legacy",
                        ])
                        .include_regex(TI_PATTERN),
                ),
                Selector::Chat(ChatSelector::new().script(TI2021_CHAT_SCRIPT)),
            ],
            tooltip: "TI10–TI13, старые сообщения TI, отдельный набор комментаторов TI2021 и Voice of God 2025.",
            warning: "",
            safe_file_pattern: None,
            exclude_categories: Vec::new(),
        },
        Category {
            id: "community",
            label: "Кастеры и сообщество",
            description: "Пакеты личностей сообщества, сезоны 11–13",
            default: true,
            selectors: vec![Selector::Path(PathSelector::new(
                "sounds/talentcontent/**/*.vsnd_c",
                StubKind::Sound,
            ))],
            tooltip: "Звуковые наборы из sounds/talentcontent. Командные фанатские наборы сюда не входят.",
            warning: "",
            safe_file_pattern: None,
            exclude_categories: Vec::new(),
        },
        Category {
            id: "team_fans",
            label: "Фанатские наборы команд",
            description: "Сезонные и командные наборы, кроме TI2021",
            default: true,
            selectors: vec![Selector::Path(PathSelector::new(
                "sounds/teamfancontent/**/*.vsnd_c",
                StubKind::Sound,
            ))],
            tooltip: "Содержимое sounds/teamfancontent. Файлы отдельного набора комментаторов TI2021 относятся к The International.",
            warning: "",
            safe_file_pattern: None,
            exclude_categories: vec!["international"],
        },
        Category {
            id: "hero_chat",
            label: "Реплики героев в колесе",
            description: "По умолчанию только специальные реплики",
            default: false,
            selectors: vec![Selector::Chat(ChatSelector::new().script(HERO_CHAT_SCRIPT))],
            tooltip: "Официальные сообщения из chat_wheel_heroes.txt. Безопасный режим выбирает только выделенные файлы *_wheel_*.",
            warning: "Полный режим также заглушает часть обычных реплик героев вне колеса чата.",
            safe_file_pattern: Some("*_wheel_*"),
            exclude_categories: Vec::new(),
        },
        Category {
            id: "taunts",
            label: "Насмешки героев",
            description: "Только звук, без изменения анимаций",
            default: false,
            selectors: vec![
                Selector::Path(
                    PathSelector::new("sounds/vo/**/*taunt*.vsnd_c", StubKind::Sound)
                        .exclude_prefixes(&["sounds/vo/siltbreaker/"]),
                ),
                Selector::Path(PathSelector::new(
                    "sounds/weapons/hero/**/*taunt*.vsnd_c",
                    StubKind::Sound,
                )),
            ],
            tooltip: "Голосовые и игровые звуки обычных насмешек. Siltbreaker, модели, анимации и частицы не затрагиваются.",
            warning: "",
            safe_file_pattern: None,
            exclude_categories: Vec::new(),
        },
        Category {
            id: "seasonal_events",
            label: "Реплики сезонных событий",
            description: "Crownfall, Diretide, Frostivus и другие",
            default: true,
            selectors: vec![
                Selector::Chat(
                    ChatSelector::new()
                        .categories(&[
                            "crownfall_chat_wheel",
                            "dark_carnival_chat_wheel",
                            "frostivus_2024_sounds",
                            "dota_10th_anniversary",
                        ])
                        .include_regex(EVENT_PATTERN),
                ),
                Selector::Path(PathSelector::new("sounds/misc/chatwheel/**/*.vsnd_c", StubKind::Sound)),
                Selector::Path(PathSelector::new("sounds/misc/soundboard/fall2021*.vsnd_c", StubKind::Sound)),
                Selector::Path(PathSelector::new("sounds/misc/soundboard/diretide*.vsnd_c", StubKind::Sound)),
                Selector::Path(PathSelector::new("sounds/misc/soundboard/frostivus*.vsnd_c", StubKind::Sound)),
                Selector::Path(PathSelector::new("sounds/misc/soundboard/greevil*.vsnd_c", StubKind::Sound)),
            ],
            tooltip: "Точные сообщения Crownfall, Dark Carnival, Frostivus, Dragon's Blood, Diretide, fall2021 и 10-летия Dota 2.",
            warning: "",
            safe_file_pattern: None,
            exclude_categories: Vec::new(),
        },
        Category {
            id: "sprays",
            label: "Граффити и звук напыления",
            description: "Прозрачные текстуры и тишина при напылении",
            default: true,
            selectors: vec![
                Selector::Path(PathSelector::new(
                    "materials/particle/sprays/**/*.vtex_c",
                    StubKind::Texture,
                )),
                Selector::Path(PathSelector::new("sounds/misc/spraypaint.vsnd_c", StubKind::Sound)),
            ],
            tooltip: "Все текстуры из materials/particle/sprays и звук spraypaint. Другие визуальные эффекты не изменяются.",
            warning: "",
            safe_file_pattern: None,
            exclude_categories: Vec::new(),
        },
    ]
}

pub fn category_by_id<'a>(cats: &'a [Category], id: &str) -> Option<&'a Category> {
    cats.iter().find(|c| c.id == id)
}
