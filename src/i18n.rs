use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One entry per language: add the TOML file in `i18n/` and register it here. English comes first.
const SOURCES: [(&str, &str); 15] = [
    ("en", include_str!("../i18n/en.toml")),
    ("fr", include_str!("../i18n/fr.toml")),
    ("de", include_str!("../i18n/de.toml")),
    ("es", include_str!("../i18n/es.toml")),
    ("it", include_str!("../i18n/it.toml")),
    ("nl", include_str!("../i18n/nl.toml")),
    ("pt", include_str!("../i18n/pt.toml")),
    ("tr", include_str!("../i18n/tr.toml")),
    ("ru", include_str!("../i18n/ru.toml")),
    ("uk", include_str!("../i18n/uk.toml")),
    ("pl", include_str!("../i18n/pl.toml")),
    ("zh", include_str!("../i18n/zh.toml")),
    ("ja", include_str!("../i18n/ja.toml")),
    ("ko", include_str!("../i18n/ko.toml")),
    ("hi", include_str!("../i18n/hi.toml")),
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

type Table = HashMap<String, String>;

fn tables() -> &'static HashMap<&'static str, Table> {
    static TABLES: OnceLock<HashMap<&'static str, Table>> = OnceLock::new();
    TABLES.get_or_init(|| {
        SOURCES
            .iter()
            .map(|&(lang, text)| (lang, toml::from_str(text).unwrap_or_default()))
            .collect()
    })
}

pub fn set_locale(code: &str) {
    let index = SOURCES.iter().position(|(lang, _)| *lang == code);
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
    fn every_language_has_the_same_keys() {
        let keys = |lang: &str| -> BTreeSet<&String> {
            tables()
                .get(lang)
                .map(|t| t.keys().collect())
                .unwrap_or_default()
        };
        assert!(!keys("en").is_empty());
        for (lang, _) in SOURCES {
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
