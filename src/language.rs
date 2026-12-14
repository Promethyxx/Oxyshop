use slint::{ModelRc, SharedString, VecModel};

const LANGUAGES: [(&str, &str); 15] = [
    ("fr", "Français"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pt", "Português"),
    ("tr", "Türkçe"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("pl", "Polski"),
    ("zh", "中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("hi", "हिन्दी"),
];
const FALLBACK: &str = "en";

pub fn names() -> ModelRc<SharedString> {
    let names: Vec<SharedString> = std::iter::once("")
        .chain(LANGUAGES.iter().map(|(_, name)| *name))
        .map(SharedString::from)
        .collect();
    ModelRc::new(VecModel::from(names))
}

pub fn index(setting: &str) -> i32 {
    LANGUAGES
        .iter()
        .position(|(code, _)| *code == setting)
        .map_or(0, |i| i as i32 + 1)
}

pub fn code(index: i32) -> &'static str {
    usize::try_from(index - 1)
        .ok()
        .and_then(|i| LANGUAGES.get(i))
        .map_or("", |(code, _)| code)
}

pub fn resolve(setting: &str, system: Option<&str>) -> &'static str {
    let wanted = if setting.is_empty() {
        system.unwrap_or(FALLBACK)
    } else {
        setting
    };
    let base = wanted.split(['-', '_', '.']).next().unwrap_or(FALLBACK);
    LANGUAGES
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(base))
        .map_or(FALLBACK, |(code, _)| code)
}

pub fn apply(setting: &str) {
    let code = resolve(setting, sys_locale::get_locale().as_deref());
    rust_i18n::set_locale(code);
    if let Err(e) = slint::select_bundled_translation(code) {
        eprintln!("translation {code}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_wins_over_system_and_unknown_falls_back() {
        assert_eq!(resolve("", Some("fr-CH")), "fr");
        assert_eq!(resolve("", Some("pt_BR.UTF-8")), "pt");
        assert_eq!(resolve("de", Some("fr-CH")), "de");
        assert_eq!(resolve("", Some("zh-Hans-CN")), "zh");
        assert_eq!(resolve("", Some("sv-SE")), "en");
        assert_eq!(resolve("", None), "en");
    }

    #[test]
    fn dropdown_index_round_trips() {
        assert_eq!(code(index("")), "");
        for (c, _) in LANGUAGES {
            assert_eq!(code(index(c)), c);
        }
    }
}
