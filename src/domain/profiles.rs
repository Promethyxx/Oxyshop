use serde::{Deserialize, Serialize};

pub const MAIN: &str = "";
pub const INDEX_FILE: &str = "oxyshop_profiles.json";
const SLUG_NAME_LEN: usize = 24;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Serialize, Deserialize)]
struct Index {
    profiles: Vec<Profile>,
}

pub fn data_file(slug: &str) -> String {
    if slug == MAIN {
        "oxyshop.json".to_string()
    } else {
        format!("oxyshop_p_{slug}.json")
    }
}

pub fn marker_file(slug: &str) -> String {
    if slug == MAIN {
        "oxyshop.sync.json".to_string()
    } else {
        format!("oxyshop_p_{slug}.sync.json")
    }
}

pub fn backup_prefix(slug: &str) -> String {
    if slug == MAIN {
        "oxyshop_".to_string()
    } else {
        format!("oxyshop_p_{slug}_")
    }
}

fn is_valid_slug(slug: &str) -> bool {
    slug.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn new_slug(name: &str, unique: u32) -> String {
    let base: String = name
        .to_ascii_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(SLUG_NAME_LEN)
        .collect();
    format!("{base}-{unique:08x}")
}

pub fn parse_index(text: &str) -> Option<Vec<Profile>> {
    let mut index: Index = serde_json::from_str(text).ok()?;
    index.profiles.retain(|p| is_valid_slug(&p.slug));
    Some(index.profiles)
}

pub fn index_json(profiles: &[Profile]) -> String {
    serde_json::to_string_pretty(&Index {
        profiles: profiles.to_vec(),
    })
    .unwrap_or_default()
}

/// The newest entry wins for each slug; `incoming` wins a tie.
pub fn merge(base: &[Profile], incoming: &[Profile]) -> Vec<Profile> {
    let mut out = base.to_vec();
    for entry in incoming {
        match out.iter_mut().find(|p| p.slug == entry.slug) {
            Some(old) if entry.updated >= old.updated => *old = entry.clone(),
            Some(_) => {}
            None => out.push(entry.clone()),
        }
    }
    out
}

pub fn same(a: &[Profile], b: &[Profile]) -> bool {
    a.len() == b.len() && a.iter().all(|p| b.contains(p))
}

/// Guarantees at least one profile that is not deleted.
pub fn normalize(profiles: &mut Vec<Profile>) {
    if profiles.iter().any(|p| !p.deleted) {
        return;
    }
    profiles.retain(|p| p.slug != MAIN);
    profiles.insert(0, Profile::default());
}

pub fn is_untouched_main(profile: &Profile) -> bool {
    *profile == Profile::default()
}

/// A new device's empty main profile is not added to a list that does not have it.
pub fn reconcile(local: &[Profile], remote: &[Profile], main_is_empty: bool) -> Vec<Profile> {
    let drop_main =
        main_is_empty && remote.iter().any(|p| !p.deleted) && remote.iter().all(|p| p.slug != MAIN);
    let mut base = local.to_vec();
    if drop_main {
        base.retain(|p| !is_untouched_main(p));
    }
    let mut merged = merge(&base, remote);
    normalize(&mut merged);
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(slug: &str, updated: u64) -> Profile {
        Profile {
            slug: slug.into(),
            name: slug.into(),
            updated,
            deleted: false,
        }
    }

    fn live(profiles: &[Profile]) -> Vec<&str> {
        profiles
            .iter()
            .filter(|p| !p.deleted)
            .map(|p| p.slug.as_str())
            .collect()
    }

    #[test]
    fn main_profile_keeps_the_historical_file_names() {
        assert_eq!(data_file(MAIN), "oxyshop.json");
        assert_eq!(marker_file(MAIN), "oxyshop.sync.json");
        assert_eq!(data_file("sync"), "oxyshop_p_sync.json");
    }

    #[test]
    fn slugs_are_safe_for_file_names() {
        assert_eq!(new_slug("Été / 2027", 1), "t2027-00000001");
        assert_eq!(new_slug("家", 255), "-000000ff");
        assert!(is_valid_slug(&new_slug("../A b", 7)));
    }

    #[test]
    fn unsafe_slugs_from_the_cloud_are_ignored() {
        let text = r#"{"profiles":[{"slug":"../x"},{"slug":"ok-1"}]}"#;
        let parsed = parse_index(text).unwrap_or_default();
        assert_eq!(live(&parsed), ["ok-1"]);
    }

    #[test]
    fn profiles_from_both_devices_are_kept_and_deletions_win_when_newer() {
        let mut gone = profile("old", 10);
        gone.deleted = true;
        let merged = reconcile(
            &[profile("a", 1), profile("old", 2)],
            &[profile("b", 1), gone],
            false,
        );
        assert_eq!(live(&merged), ["a", "b"]);
    }

    #[test]
    fn empty_main_of_a_new_device_is_dropped() {
        let remote = [profile("a", 1)];
        let fresh = [Profile::default()];
        assert_eq!(live(&reconcile(&fresh, &remote, true)), ["a"]);
        assert_eq!(live(&reconcile(&fresh, &remote, false)), ["", "a"]);
    }

    #[test]
    fn there_is_always_a_profile() {
        let mut gone = Profile {
            updated: 5,
            deleted: true,
            ..Profile::default()
        };
        let merged = reconcile(&[Profile::default()], std::slice::from_ref(&gone), false);
        assert_eq!(live(&merged), [MAIN]);
        gone.slug = "a".into();
        let mut list = vec![gone];
        normalize(&mut list);
        assert_eq!(live(&list), [MAIN]);
    }
}
