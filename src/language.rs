use crate::{AppWindow, I18n, i18n};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

const FALLBACK: &str = "en";

pub fn names() -> ModelRc<SharedString> {
    let names: Vec<SharedString> = std::iter::once(String::new())
        .chain(i18n::languages().into_iter().map(|(_, label)| label))
        .map(SharedString::from)
        .collect();
    ModelRc::new(VecModel::from(names))
}

pub fn index(setting: &str) -> i32 {
    i18n::languages()
        .iter()
        .position(|(code, _)| *code == setting)
        .map_or(0, |i| i as i32 + 1)
}

pub fn code(index: i32) -> &'static str {
    usize::try_from(index - 1)
        .ok()
        .and_then(|i| i18n::languages().into_iter().nth(i))
        .map_or("", |(code, _)| code)
}

pub fn resolve(setting: &str, system: Option<&str>) -> &'static str {
    let wanted = if setting.is_empty() {
        system.unwrap_or(FALLBACK)
    } else {
        setting
    };
    let base = wanted.split(['-', '_', '.']).next().unwrap_or(FALLBACK);
    i18n::supported(base).unwrap_or(FALLBACK)
}

pub fn apply(ui: &AppWindow, setting: &str) {
    let code = resolve(setting, sys_locale::get_locale().as_deref());
    i18n::set_locale(code);
    push(ui, code);
}

fn push(ui: &AppWindow, lang: &str) {
    let strings = ui.global::<I18n>();
    strings.on_fill(|text, value| text.replace("{}", &value).into());
    macro_rules! set {
        ($($setter:ident => $key:literal,)*) => {
            $(strings.$setter(i18n::lookup(lang, $key).unwrap_or($key).into());)*
        };
    }
    set! {
        set_conflicts_title => "conflicts_title",
        set_conflict_local => "conflict_local",
        set_conflict_server => "conflict_server",
        set_conflict_removed => "conflict_removed",
        set_conflict_all_local => "conflict_all_local",
        set_conflict_all_server => "conflict_all_server",
        set_import_confirm => "import_confirm",
        set_categories => "categories",
        set_profiles_title => "profiles_title",
        set_use_profile => "use_profile",
        set_delete_profile_confirm => "delete_profile_confirm",
        set_delete_profile_forever => "delete_profile_forever",
        set_data_title => "data_title",
        set_reset_button => "reset_button",
        set_reset_confirm => "reset_confirm",
        set_add_button => "add_button",
        set_delete_named => "delete_named",
        set_edit_category => "edit_category",
        set_new_category => "new_category",
        set_name => "name",
        set_icon => "icon",
        set_color => "color",
        set_delete_category => "delete_category",
        set_cancel => "cancel",
        set_move_products_to => "move_products_to",
        set_move_and_delete_category => "move_and_delete_category",
        set_delete => "delete",
        set_delete_with_products => "delete_with_products",
        set_approve_in_browser => "approve_in_browser",
        set_sign_in => "sign_in",
        set_clear => "clear",
        set_search => "search",
        set_days => "days",
        set_months => "months",
        set_years => "years",
        set_configuration => "configuration",
        set_webdav_connection_for_sync => "webdav_connection_for_sync",
        set_webdav_folder_url => "webdav_folder_url",
        set_username => "username",
        set_password_or_app_password => "password_or_app_password",
        set_save => "save",
        set_test => "test",
        set_backup => "backup",
        set_local_backup => "local_backup",
        set_webdav_backup => "webdav_backup",
        set_data_folder => "data_folder",
        set_backups_prefix => "backups_prefix",
        set_expiry => "expiry",
        set_remove_expired_from_stock => "remove_expired_from_stock",
        set_general_tolerance_after_the_date => "general_tolerance_after_the_date",
        set_notifications => "notifications",
        set_expiry_reminder => "expiry_reminder",
        set_days_before => "days_before",
        set_time => "time",
        set_tabs => "tabs",
        set_menu => "menu",
        set_stock => "stock",
        set_shopping => "shopping",
        set_wishlist => "wishlist",
        set_manual_import_export => "manual_import_export",
        set_export_button => "export_button",
        set_import_button => "import_button",
        set_shopping_hint => "shopping_hint",
        set_to_buy => "to_buy",
        set_done => "done",
        set_left => "left",
        set_all_done => "all_done",
        set_off_stock => "off_stock",
        set_clear_checked => "clear_checked",
        set_new_extra => "new_extra",
        set_qty => "qty",
        set_expiry_date => "expiry_date",
        set_scan_button => "scan_button",
        set_dd_mm_yyyy => "dd_mm_yyyy",
        set_plus_3_days => "plus_3_days",
        set_plus_1_week => "plus_1_week",
        set_plus_1_month => "plus_1_month",
        set_date_formats => "date_formats",
        set_used_up => "used_up",
        set_delete_date => "delete_date",
        set_add => "add",
        set_close => "close",
        set_add_date => "add_date",
        set_language => "language",
        set_automatic => "automatic",
        set_config => "config",
        set_meal_breakfast => "meal_breakfast",
        set_meal_morning => "meal_morning",
        set_meal_dejeuner => "meal_dejeuner",
        set_meal_diner => "meal_diner",
        set_meal_afternoon => "meal_afternoon",
        set_meal_dinner => "meal_dinner",
        set_meal_evening => "meal_evening",
        set_today_s_meals => "today_s_meals",
        set_reference_nutrition_plan => "reference_nutrition_plan",
        set_edit => "edit",
        set_new_item => "new_item",
        set_e_g_milk => "e_g_milk",
        set_category => "category",
        set_current_qty => "current_qty",
        set_target => "target",
        set_kept_past_date => "kept_past_date",
        set_target_prefix => "target_prefix",
        set_new_target => "new_target",
        set_edit_meal => "edit_meal",
        set_new_meal => "new_meal",
        set_title => "title",
        set_e_g_breakfast => "e_g_breakfast",
        set_content => "content",
        set_delete_button => "delete_button",
        set_stock_prefix => "stock_prefix",
        set_new_quantity => "new_quantity",
        set_server_address => "server_address",
        set_folder => "folder",
        set_scan => "scan",
        set_no_date => "no_date",
        set_date_order => "date_order",
        set_my_stock => "my_stock",
        set_stock_hint => "stock_hint",
        set_items => "items",
        set_low => "low",
        set_missing_caps => "missing_caps",
        set_search_item => "search_item",
        set_no_dated_product => "no_dated_product",
        set_tap_a_row_to_edit_it => "tap_a_row_to_edit_it",
        set_new_wish => "new_wish",
        set_all => "all",
        set_by_style => "by_style",
        set_by_urgency => "by_urgency",
        set_what => "what",
        set_price => "price",
        set_total => "total",
        set_shop => "shop",
        set_style => "style",
        set_urgency => "urgency",
        set_nothing_yet => "nothing_yet",
        set_urgency_field => "urgency_field",
        set_bought_to_stock => "bought_to_stock",
        set_remove_from_the_list => "remove_from_the_list",
        set_category_prefix => "category_prefix",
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
        assert_eq!(resolve("", Some("fil_PH.UTF-8")), "tl");
        assert_eq!(resolve("", Some("pcm-NG")), "pcm");
        assert_eq!(resolve("", Some("sv-SE")), "en");
        assert_eq!(resolve("", None), "en");
    }

    #[test]
    fn every_ui_string_is_translated_and_pushed() {
        let pushed = include_str!("language.rs");
        let declared = include_str!("../ui/i18n.slint")
            .lines()
            .filter_map(|line| line.trim().strip_prefix("in property <string> "))
            .map(|name| name.trim_end_matches(';').replace('-', "_"));
        for key in declared {
            assert!(i18n::lookup("en", &key).is_some(), "{key}");
            assert!(
                pushed.contains(&format!("set_{key} => \"{key}\",")),
                "{key}"
            );
        }
    }

    #[test]
    fn dropdown_index_round_trips() {
        assert_eq!(code(index("")), "");
        for (c, _) in i18n::languages() {
            assert_eq!(code(index(c)), c);
        }
    }
}
