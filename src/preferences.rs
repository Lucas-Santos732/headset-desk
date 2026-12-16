use crate::fs_safe;
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
};

const MAX_PREF_BYTES: u64 = 64;

pub fn directory() -> Result<PathBuf, String> {
    Ok(fs_safe::config_root()?.join("headset-desk"))
}

// Shared only for compatibility with earlier installations: prevents two silent streams.
pub fn lock_directory() -> Result<PathBuf, String> {
    Ok(fs_safe::config_root()?.join("havit-fuxi-h3"))
}

fn read_keep_awake(root: &Path) -> bool {
    match fs_safe::read_regular_bounded(&root.join("headset-desk/keep-awake"), MAX_PREF_BYTES) {
        Ok(value) => value.trim() == "enabled",
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs_safe::read_regular_bounded(&root.join("havit-fuxi-h3/keep-awake"), MAX_PREF_BYTES)
                .is_ok_and(|value| value.trim() == "enabled")
        }
        Err(_) => false,
    }
}

pub fn keep_awake() -> bool {
    fs_safe::config_root().is_ok_and(|root| read_keep_awake(&root))
}

pub fn set_keep_awake(enabled: bool) -> Result<(), String> {
    let target = directory()?.join("keep-awake");
    let payload: &[u8] = if enabled { b"enabled\n" } else { b"disabled\n" };
    fs_safe::write_atomic(&target, payload, 0o700, 0o600).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn new_preference_overrides_legacy_without_changing_it() {
        let root = fs_safe::temp_test_dir("headset-desk-preferences");
        fs::create_dir_all(root.join("havit-fuxi-h3")).unwrap();
        fs::write(root.join("havit-fuxi-h3/keep-awake"), "enabled\n").unwrap();
        assert!(read_keep_awake(&root));
        fs::create_dir_all(root.join("headset-desk")).unwrap();
        fs::write(root.join("headset-desk/keep-awake"), "disabled\n").unwrap();
        assert!(!read_keep_awake(&root));
        assert_eq!(
            fs::read_to_string(root.join("havit-fuxi-h3/keep-awake")).unwrap(),
            "enabled\n"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
