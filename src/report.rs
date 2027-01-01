//! Problems that are not shown in the window. Windows has no console to print them to,
//! so they are also kept in `oxyshop.log`.

use std::io::Write;

const MAX_BYTES: u64 = 256 * 1024;

macro_rules! report {
    ($($arg:tt)*) => {
        $crate::report::write(format_args!($($arg)*))
    };
}

pub fn write(message: std::fmt::Arguments) {
    eprintln!("{message}");
    let path = crate::storage::log_path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    if let Ok(mut file) = file {
        let now = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "{now} {message}");
    }
}
