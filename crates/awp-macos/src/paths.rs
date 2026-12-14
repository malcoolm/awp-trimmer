//! Umístění souborů aplikace.

use std::path::PathBuf;

use crate::MacError;

/// Úložiště aplikace: `$HOME/Library/Application Support/awp-trimmer`.
pub fn app_support_dir() -> Result<PathBuf, MacError> {
    let home =
        std::env::var_os("HOME").ok_or_else(|| MacError::Api("chybí proměnná HOME".into()))?;
    Ok(PathBuf::from(home).join("Library/Application Support/awp-trimmer"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_support_dir_ends_with_app_name() {
        let dir = app_support_dir().expect("HOME je nastavené");
        assert!(dir.is_absolute());
        assert!(dir.ends_with(std::path::Path::new(
            "Library/Application Support/awp-trimmer"
        )));
    }
}
