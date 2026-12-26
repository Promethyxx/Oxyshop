//! Caps what is read from a file or a server, far above what a profile can weigh.

use std::io::Read;
use std::path::Path;

pub const MAX_BYTES: u64 = 10 * 1024 * 1024;

pub fn read_text(source: impl Read) -> Result<String, String> {
    let mut text = String::new();
    source
        .take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_BYTES {
        return Err(too_large());
    }
    Ok(text)
}

pub fn read_file(path: &Path) -> Result<String, String> {
    read_text(std::fs::File::open(path).map_err(|e| e.to_string())?)
}

pub fn check_file(path: &Path) -> Result<(), String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(too_large());
    }
    Ok(())
}

fn too_large() -> String {
    format!("> {} MB", MAX_BYTES / (1024 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_stops_at_the_limit() {
        assert_eq!(read_text("abc".as_bytes()).as_deref(), Ok("abc"));
        assert!(read_text(std::io::repeat(b'a')).is_err());
    }
}
