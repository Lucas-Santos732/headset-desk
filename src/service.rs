use crate::fs_safe;
use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const NAME: &str = "headset-desk.service";
const MARKER: &str = "# Managed by headset-desk\n";
const LEGACY_NAME: &str = "havit-fuxi-h3.service";
const LEGACY_MARKER: &str = "# Managed by havit-fuxi-h3\n";
const MAX_UNIT_BYTES: u64 = 8192;

fn paths() -> Result<(PathBuf, PathBuf), String> {
    let home = fs_safe::user_home()?;
    let config = fs_safe::config_root()?;
    Ok((
        config.join("systemd/user").join(NAME),
        home.join(".local/lib/headset-desk/headset-desk"),
    ))
}

fn systemctl(args: &[&str]) -> Result<(), String> {
    let mut full = Vec::with_capacity(args.len() + 1);
    full.push("--user");
    full.extend_from_slice(args);
    crate::audio::run_command("systemctl", &full).map(|_| ())
}

fn quote_path(path: &Path) -> Result<String, String> {
    if !path.is_absolute() {
        return Err("Caminho do serviço precisa ser absoluto".into());
    }
    let path = path
        .to_str()
        .ok_or("Caminho do serviço precisa ser UTF-8")?;
    if path.chars().any(char::is_control) {
        return Err("Caminho do serviço inválido".into());
    }
    Ok(format!(
        "\"{}\"",
        path.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
            .replace('$', "$$")
    ))
}

fn verify_marker_if_present(path: &Path, marker: &str, label: &str) -> Result<bool, String> {
    match fs_safe::read_regular_bounded(path, MAX_UNIT_BYTES) {
        Ok(content) if content.starts_with(marker) => Ok(true),
        Ok(_) => Err(format!("{label}: {}", path.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("{label} ({error}): {}", path.display())),
    }
}

pub fn install() -> Result<(), String> {
    let (unit, binary) = paths()?;
    verify_marker_if_present(&unit, MARKER, "Serviço existente preservado")?;
    // Only an explicit install-service call migrates an earlier owned service.
    let legacy = unit.with_file_name(LEGACY_NAME);
    let migrate_legacy = verify_marker_if_present(
        &legacy,
        LEGACY_MARKER,
        "Serviço legado não reconhecido; arquivo preservado",
    )?;
    let executable = quote_path(&binary)?;
    let current = env::current_exe().map_err(|e| e.to_string())?;
    fs_safe::copy_executable_atomic(&current, &binary).map_err(|e| e.to_string())?;
    let text = format!(
        "{MARKER}[Unit]\nDescription=Headset Desk — proteção de áudio para dispositivo compatível\nAfter=pipewire-pulse.service wireplumber.service\n\n[Service]\nType=simple\nExecStart={executable} daemon\nNoNewPrivileges=yes\nUMask=0077\nRestart=on-failure\nRestartSec=3\n\n[Install]\nWantedBy=default.target\n"
    );
    fs_safe::write_atomic(&unit, text.as_bytes(), 0o700, 0o600).map_err(|e| e.to_string())?;
    systemctl(&["daemon-reload"])?;
    if migrate_legacy {
        systemctl(&["disable", "--now", LEGACY_NAME])?;
        println!("Serviço da instalação anterior desativado; arquivo legado preservado.");
    }
    systemctl(&["enable", NAME])?;
    systemctl(&["restart", NAME])?;
    systemctl(&["is-active", "--quiet", NAME])?;
    println!("Proteção em segundo plano instalada e ativa. Inicia automaticamente no login.");
    Ok(())
}

pub fn remove() -> Result<(), String> {
    let (unit, binary) = paths()?;
    if !fs_safe::read_regular_bounded(&unit, MAX_UNIT_BYTES)
        .map_err(|e| e.to_string())?
        .starts_with(MARKER)
    {
        return Err("Serviço não pertence a este aplicativo; preservado".into());
    }
    fs_safe::reject_non_regular_existing(&binary).map_err(|e| e.to_string())?;
    systemctl(&["disable", "--now", NAME])?;
    fs::remove_file(unit).map_err(|e| e.to_string())?;
    match fs::remove_file(binary) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    systemctl(&["daemon-reload"])?;
    println!("Serviço removido. Regra de mixer por software preservada.");
    Ok(())
}

pub fn restart() -> Result<(), String> {
    systemctl(&["restart", NAME])
}

pub fn active() -> bool {
    systemctl(&["is-active", "--quiet", NAME]).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_path_escapes_spaces_quotes_specifiers_and_env_vars() {
        assert_eq!(
            quote_path(Path::new("/home/a b/100%/$HOME/app\"x")).unwrap(),
            "\"/home/a b/100%%/$$HOME/app\\\"x\""
        );
        assert!(quote_path(Path::new("relative/app")).is_err());
        assert!(quote_path(Path::new("/tmp/app\nextra")).is_err());
        assert!(quote_path(Path::new("/tmp/app\x1bextra")).is_err());
    }
}
