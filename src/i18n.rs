use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One entry per language: add the TOML file in `i18n/` and register it here with its English name. English comes first.
const SOURCES: [(&str, &str, &str); 28] = [
    ("en", "English", include_str!("../i18n/en.toml")),
    ("am", "Amharic", include_str!("../i18n/am.toml")),
    ("bn", "Bengali", include_str!("../i18n/bn.toml")),
    ("zh", "Chinese, Simplified", include_str!("../i18n/zh.toml")),
    ("nl", "Dutch", include_str!("../i18n/nl.toml")),
    ("fr", "French", include_str!("../i18n/fr.toml")),
    ("de", "German", include_str!("../i18n/de.toml")),
    ("ha", "Hausa", include_str!("../i18n/ha.toml")),
    ("hi", "Hindi", include_str!("../i18n/hi.toml")),
    ("id", "Indonesian", include_str!("../i18n/id.toml")),
    ("it", "Italian", include_str!("../i18n/it.toml")),
    ("ja", "Japanese", include_str!("../i18n/ja.toml")),
    ("ko", "Korean", include_str!("../i18n/ko.toml")),
    ("mr", "Marathi", include_str!("../i18n/mr.toml")),
    ("pcm", "Nigerian Pidgin", include_str!("../i18n/pcm.toml")),
    ("pl", "Polish", include_str!("../i18n/pl.toml")),
    ("pt", "Portuguese, Brazil", include_str!("../i18n/pt.toml")),
    ("ru", "Russian", include_str!("../i18n/ru.toml")),
    ("sl", "Slovenian", include_str!("../i18n/sl.toml")),
    ("es", "Spanish", include_str!("../i18n/es.toml")),
    ("sw", "Swahili", include_str!("../i18n/sw.toml")),
    ("tl", "Tagalog", include_str!("../i18n/tl.toml")),
    ("ta", "Tamil", include_str!("../i18n/ta.toml")),
    ("te", "Telugu", include_str!("../i18n/te.toml")),
    ("th", "Thai", include_str!("../i18n/th.toml")),
    ("tr", "Turkish", include_str!("../i18n/tr.toml")),
    ("uk", "Ukrainian", include_str!("../i18n/uk.toml")),
    ("vi", "Vietnamese", include_str!("../i18n/vi.toml")),
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

type Table = HashMap<String, String>;

fn tables() -> &'static HashMap<&'static str, Table> {
    static TABLES: OnceLock<HashMap<&'static str, Table>> = OnceLock::new();
    TABLES.get_or_init(|| {
        SOURCES
            .iter()
            .map(|&(lang, _, text)| (lang, toml::from_str(text).unwrap_or_default()))
            .collect()
    })
}

/// The closest language to a locale code such as `fr`, if there is one.
pub fn supported(code: &str) -> Option<&'static str> {
    let code = code.to_ascii_lowercase();
    let wanted = match code.as_str() {
        "fil" => "tl",
        "in" => "id",
        other => other,
    };
    SOURCES
        .iter()
        .find(|(lang, _, _)| *lang == wanted)
        .map(|&(lang, _, _)| lang)
}

/// The English name, followed by the native one when they differ.
fn label(native: &str, english: &str) -> String {
    if native == english {
        native.to_string()
    } else {
        format!("{english} ({native})")
    }
}

/// Every language as `(code, label)`, sorted by English name.
pub fn languages() -> Vec<(&'static str, String)> {
    let mut sources = SOURCES.to_vec();
    sources.sort_by_key(|&(_, english, _)| english);
    sources
        .into_iter()
        .map(|(code, english, _)| {
            let native = lookup(code, "lang_name").unwrap_or(english);
            (code, label(native, english))
        })
        .collect()
}

pub fn set_locale(code: &str) {
    let index = SOURCES.iter().position(|(lang, _, _)| *lang == code);
    CURRENT.store(index.unwrap_or(0), Ordering::Relaxed);
}

pub fn locale() -> &'static str {
    SOURCES[CURRENT.load(Ordering::Relaxed)].0
}

/// The string of a language, English filling the gaps.
pub fn lookup(lang: &str, key: &str) -> Option<&'static str> {
    let find = |lang: &str| tables().get(lang).and_then(|t| t.get(key));
    find(lang).or_else(|| find("en")).map(String::as_str)
}

pub fn translate(
    lang: impl AsRef<str>,
    key: &'static str,
    args: &[(&str, String)],
) -> Cow<'static, str> {
    let text = lookup(lang.as_ref(), key).unwrap_or(key);
    args.iter()
        .fold(Cow::Borrowed(text), |text, (name, value)| {
            Cow::Owned(text.replace(&format!("%{{{name}}}"), value))
        })
}

macro_rules! t {
    ($key:literal, locale = $lang:expr $(, $name:ident = $value:expr)*) => {
        $crate::i18n::translate(&$lang, $key, &[$((stringify!($name), $value.to_string())),*])
    };
    ($key:literal $(, $name:ident = $value:expr)*) => {
        $crate::i18n::translate(
            $crate::i18n::locale(),
            $key,
            &[$((stringify!($name), $value.to_string())),*],
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn languages_are_sorted_by_english_name() {
        let codes: Vec<_> = languages().into_iter().map(|(code, _)| code).collect();
        assert_eq!(codes.len(), SOURCES.len());
        assert_eq!(codes.first(), Some(&"am"));
        assert_eq!(codes.last(), Some(&"vi"));
    }

    #[test]
    fn labels_add_the_english_name_only_when_it_differs() {
        assert_eq!(label("日本語", "Japanese"), "Japanese (日本語)");
        assert_eq!(label("Hausa", "Hausa"), "Hausa");
    }

    #[test]
    fn a_locale_maps_to_a_language() {
        assert_eq!(supported("FR"), Some("fr"));
        assert_eq!(supported("fil"), Some("tl"));
        assert_eq!(supported("in"), Some("id"));
        assert_eq!(supported("xx"), None);
    }

    #[test]
    fn every_language_names_itself() {
        for (lang, _, _) in SOURCES {
            assert!(lookup(lang, "lang_name").is_some(), "{lang}");
        }
    }

    #[test]
    fn every_language_has_the_same_keys() {
        let keys = |lang: &str| -> BTreeSet<&String> {
            tables()
                .get(lang)
                .map(|t| t.keys().collect())
                .unwrap_or_default()
        };
        assert!(!keys("en").is_empty());
        for (lang, _, _) in SOURCES {
            assert_eq!(keys(lang), keys("en"), "{lang}");
        }
    }

    #[test]
    fn placeholders_are_filled_and_unknown_keys_show_themselves() {
        assert_eq!(t!("in_days", locale = "en", count = 3), "in 3d");
        assert_eq!(t!("in_days", locale = "xx", count = 3), "in 3d");
        assert_eq!(t!("no_such_key"), "no_such_key");
    }
}
