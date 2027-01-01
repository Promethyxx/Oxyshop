mod config;
mod local;
mod paths;
mod sync;

#[cfg(not(target_os = "android"))]
pub use paths::app_dir;
#[cfg(target_os = "android")]
pub use paths::{android_data_dir, set_android_data_dir};

#[cfg(test)]
pub use config::Servers;
pub use config::{
    Config, DavAccount, MAX_EXTRA, Prefs, clear_config, load_config, plain_http, save_config,
    set_aside_unreadable_config, store_token,
};
#[cfg(not(target_os = "android"))]
pub use local::default_export_path;
pub use local::{
    backup_local_fn, delete_local_data, export_json_to, first_start_of_the_day, import_json,
    load_local, save_local,
};
pub use paths::log_path;
#[cfg(test)]
pub use sync::sync_save;
pub use sync::{
    SyncConflict, backup_on_exit, cloud_fetch, dav_test, forget_references, make_client,
    prepare_folder, settle_reference, sync_load, sync_profiles, sync_read, take_failed_backup,
};
