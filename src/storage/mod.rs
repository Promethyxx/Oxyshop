mod config;
mod local;
mod paths;
mod sync;

#[cfg(not(target_os = "android"))]
pub use paths::app_dir;
#[cfg(target_os = "android")]
pub use paths::{android_data_dir, set_android_data_dir};

pub use config::{
    DavAccount, DavConfig, MAX_EXTRA, clear_config, load_config, plain_http, save_config,
    set_aside_unreadable_config, store_token,
};
#[cfg(not(target_os = "android"))]
pub use local::default_export_path;
#[cfg(target_os = "android")]
pub use local::export_json;
pub use local::{
    backup_local_fn, delete_local_data, export_json_to, first_start_of_the_day, import_json,
    load_local, save_local,
};
#[cfg(test)]
pub use sync::sync_save;
pub use sync::{
    SyncConflict, backup_on_exit, dav_test, dropbox_fetch, google_fetch, make_client,
    onedrive_fetch, prepare_folder, settle_reference, sync_load, sync_profiles, sync_read,
    take_failed_backup,
};
