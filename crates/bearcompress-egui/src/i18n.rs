use bearcompress_core::{ArchiveError, ArchiveFormat, I18nMessage, StrategyReport};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Language {
    #[default]
    Zh,
    En,
    Ja,
    Ko,
    Tr,
    Ru,
    Vi,
    Th,
    Lo,
    Fr,
    Es,
    Pt,
    Kk,
    Uz,
    Uk,
    De,
    Mn,
}

impl Language {
    pub const ALL: [Language; 17] = [
        Language::Zh,
        Language::En,
        Language::Ja,
        Language::Ko,
        Language::Tr,
        Language::Ru,
        Language::Vi,
        Language::Th,
        Language::Lo,
        Language::Fr,
        Language::Es,
        Language::Pt,
        Language::Kk,
        Language::Uz,
        Language::Uk,
        Language::De,
        Language::Mn,
    ];

    pub fn from_code(code: &str) -> Self {
        Self::ALL
            .iter()
            .copied()
            .find(|lang| lang.code().eq_ignore_ascii_case(code))
            .unwrap_or(Language::En)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Tr => "tr",
            Self::Ru => "ru",
            Self::Vi => "vi",
            Self::Th => "th",
            Self::Lo => "lo",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::Pt => "pt",
            Self::Kk => "kk",
            Self::Uz => "uz",
            Self::Uk => "uk",
            Self::De => "de",
            Self::Mn => "mn",
        }
    }

    /// Native name shown in the language picker.
    pub fn native_name(self) -> &'static str {
        match self {
            Self::Zh => "简体中文",
            Self::En => "English",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            Self::Tr => "Türkçe",
            Self::Ru => "Русский",
            Self::Vi => "Tiếng Việt",
            Self::Th => "ไทย",
            Self::Lo => "ລາວ",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::Pt => "Português",
            Self::Kk => "Қазақша",
            Self::Uz => "Oʻzbekcha",
            Self::Uk => "Українська",
            Self::De => "Deutsch",
            Self::Mn => "Монгол",
        }
    }
}

type LocaleStore = HashMap<&'static str, HashMap<String, String>>;

static LOCALES: OnceLock<LocaleStore> = OnceLock::new();

const LOCALE_FILES: &[(&str, &str)] = &[
    ("zh", include_str!("../locales/zh.json")),
    ("en", include_str!("../locales/en.json")),
    ("ja", include_str!("../locales/ja.json")),
    ("ko", include_str!("../locales/ko.json")),
    ("tr", include_str!("../locales/tr.json")),
    ("ru", include_str!("../locales/ru.json")),
    ("vi", include_str!("../locales/vi.json")),
    ("th", include_str!("../locales/th.json")),
    ("lo", include_str!("../locales/lo.json")),
    ("fr", include_str!("../locales/fr.json")),
    ("es", include_str!("../locales/es.json")),
    ("pt", include_str!("../locales/pt.json")),
    ("kk", include_str!("../locales/kk.json")),
    ("uz", include_str!("../locales/uz.json")),
    ("uk", include_str!("../locales/uk.json")),
    ("de", include_str!("../locales/de.json")),
    ("mn", include_str!("../locales/mn.json")),
];

fn locales() -> &'static LocaleStore {
    LOCALES.get_or_init(|| {
        let mut store = LocaleStore::new();
        for (code, json) in LOCALE_FILES {
            let dict: HashMap<String, String> =
                serde_json::from_str(json).unwrap_or_else(|e| panic!("locale {code}: {e}"));
            store.insert(code, dict);
        }
        store
    })
}

pub fn t(lang: Language, key: &str, params: &[&str]) -> String {
    let template = lookup(lang, key);
    interpolate(template, params)
}

fn lookup(lang: Language, key: &str) -> String {
    let store = locales();
    store
        .get(lang.code())
        .and_then(|dict| dict.get(key))
        .or_else(|| store.get("en").and_then(|dict| dict.get(key)))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

fn interpolate(mut text: String, params: &[&str]) -> String {
    for (i, param) in params.iter().enumerate().rev() {
        text = text.replace(&format!("{{{}}}", i), param);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolate_high_index_does_not_corrupt_lower_placeholder() {
        let out = interpolate("item {10} then {1}".into(), &[
            "0", "ONE", "2", "3", "4", "5", "6", "7", "8", "9", "TEN",
        ]);
        assert_eq!(out, "item TEN then ONE");
    }

    #[test]
    fn mongolian_locale_loads() {
        assert_eq!(
            t(Language::Mn, "btn.compress", &[]),
            "Ухаалаг шахах"
        );
    }

    #[test]
    fn all_locales_have_same_keys_as_english() {
        let store = locales();
        let en_keys: std::collections::HashSet<_> = store
            .get("en")
            .expect("en locale")
            .keys()
            .cloned()
            .collect();
        for lang in Language::ALL {
            let code = lang.code();
            let dict = store.get(code).unwrap_or_else(|| panic!("missing locale {code}"));
            let keys: std::collections::HashSet<_> = dict.keys().cloned().collect();
            assert_eq!(keys, en_keys, "locale {code} key set mismatch");
        }
    }

    #[test]
    fn from_code_parses_mongolian() {
        assert_eq!(Language::from_code("mn"), Language::Mn);
        assert_eq!(Language::from_code("MN"), Language::Mn);
    }
}

pub fn format_label(lang: Language, format: ArchiveFormat) -> String {
    let key = match format {
        ArchiveFormat::Zstd => "format.zstd",
        ArchiveFormat::SevenZ => "format.seven_z",
        ArchiveFormat::Zip => "format.zip",
        ArchiveFormat::TarGz => "format.tar_gz",
        ArchiveFormat::TarXz => "format.tar_xz",
        ArchiveFormat::Tar => "format.tar",
        ArchiveFormat::Bzip2 => "format.bzip2",
    };
    t(lang, key, &[])
}

/// Shorter label for compact menus (e.g. ZSTD shows recommended tag only there).
pub fn format_label_short(lang: Language, format: ArchiveFormat) -> String {
    if format == ArchiveFormat::Zstd {
        t(lang, "format.zstd_short", &[])
    } else {
        format_label(lang, format)
    }
}

pub fn format_message(lang: Language, msg: &I18nMessage) -> String {
    let params: Vec<&str> = msg.params.iter().map(String::as_str).collect();
    t(lang, msg.key, &params)
}

pub fn format_error(lang: Language, err: &ArchiveError) -> String {
    format_message(lang, &err.i18n_message())
}

pub fn strategy_text(lang: Language, report: &StrategyReport) -> String {
    if report.action_key == "strategy.decompress" {
        let threads = report.action_params.first().map(String::as_str).unwrap_or("?");
        let base = t(lang, "strategy.decompress", &[threads]);
        if let Some(desc_key) = report.action_params.get(1) {
            if desc_key.starts_with("strategy.") {
                return format!("{} — {}", base, t(lang, desc_key, &[]));
            }
        }
        base
    } else {
        let tier = t(lang, &report.tier_key, &[]);
        let threads = report.action_params.get(1).map(String::as_str).unwrap_or("?");
        let level = report.action_params.get(2).map(String::as_str).unwrap_or("?");
        t(lang, "strategy.compress", &[&tier, threads, level])
    }
}
