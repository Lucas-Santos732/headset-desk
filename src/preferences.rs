use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
fn config_root() -> Result<PathBuf, String> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or("Diretório de configuração indisponível".into())
}
pub fn directory() -> Result<PathBuf, String> {
    Ok(config_root()?.join("headset-desk"))
}
// Shared only for compatibility with earlier installations: prevents two silent streams.
pub fn lock_directory() -> Result<PathBuf, String> {
    Ok(config_root()?.join("havit-fuxi-h3"))
}
fn read_keep_awake(root: &Path) -> bool {
    match fs::read_to_string(root.join("headset-desk/keep-awake")) {
        Ok(value) => value.trim() == "enabled",
        Err(error) if error.kind() == ErrorKind::NotFound => {
            fs::read_to_string(root.join("havit-fuxi-h3/keep-awake"))
                .is_ok_and(|value| value.trim() == "enabled")
        }
        Err(_) => false,
    }
}
pub fn keep_awake() -> bool {
    config_root().is_ok_and(|root| read_keep_awake(&root))
}
pub fn set_keep_awake(enabled: bool) -> Result<(), String> {
    let dir = directory()?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let temp = dir.join(format!("keep-awake.{}.tmp", std::process::id()));
    fs::write(&temp, if enabled { "enabled\n" } else { "disabled\n" })
        .map_err(|e| e.to_string())?;
    fs::rename(temp, dir.join("keep-awake")).map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_preference_overrides_legacy_without_changing_it() {
        let root = env::temp_dir().join(format!("headset-desk-preferences-{}", std::process::id()));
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
