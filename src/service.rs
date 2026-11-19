use std::{env, fs, path::PathBuf, process::Command};
const NAME: &str = "headset-desk.service";
const MARKER: &str = "# Managed by headset-desk\n";
const LEGACY_NAME: &str = "havit-fuxi-h3.service";
const LEGACY_MARKER: &str = "# Managed by havit-fuxi-h3\n";
fn paths() -> Result<(PathBuf, PathBuf), String> {
    let home = PathBuf::from(env::var_os("HOME").ok_or("HOME indisponível")?);
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    Ok((
        config.join("systemd/user").join(NAME),
        home.join(".local/lib/headset-desk/headset-desk"),
    ))
}
fn systemctl(args: &[&str]) -> Result<(), String> {
    let output = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().into())
    }
}
fn quote_path(path: &std::path::Path) -> Result<String, String> {
    let path = path
        .to_str()
        .ok_or("Caminho do serviço precisa ser UTF-8")?;
    if path.contains(['\n', '\r']) {
        return Err("Caminho do serviço inválido".into());
    }
    Ok(format!(
        "\"{}\"",
        path.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
    ))
}
pub fn install() -> Result<(), String> {
    let (unit, binary) = paths()?;
    if unit.exists()
        && !fs::read_to_string(&unit)
            .map_err(|e| e.to_string())?
            .starts_with(MARKER)
    {
        return Err(format!("Serviço existente preservado: {}", unit.display()));
    }
    // Only an explicit install-service call migrates an earlier owned service.
    let legacy = unit.with_file_name(LEGACY_NAME);
    let migrate_legacy = if legacy.exists() {
        if !fs::read_to_string(&legacy)
            .map_err(|e| e.to_string())?
            .starts_with(LEGACY_MARKER)
        {
            return Err(format!(
                "Serviço legado não reconhecido; arquivo preservado: {}",
                legacy.display()
            ));
        }
        true
    } else {
        false
    };
    let executable = quote_path(&binary)?;
    fs::create_dir_all(unit.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::create_dir_all(binary.parent().unwrap()).map_err(|e| e.to_string())?;
    let staged = binary.with_extension("new");
    fs::copy(env::current_exe().map_err(|e| e.to_string())?, &staged).map_err(|e| e.to_string())?;
    fs::rename(&staged, &binary).map_err(|e| e.to_string())?;
    let text = format!(
        "{MARKER}[Unit]\nDescription=Headset Desk — proteção de áudio para dispositivo compatível\nAfter=pipewire-pulse.service wireplumber.service\n\n[Service]\nType=simple\nExecStart={executable} daemon\nRestart=on-failure\nRestartSec=3\n\n[Install]\nWantedBy=default.target\n"
    );
    let temp = unit.with_extension("service.new");
    fs::write(&temp, text).map_err(|e| e.to_string())?;
    fs::rename(temp, &unit).map_err(|e| e.to_string())?;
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
    if !fs::read_to_string(&unit)
        .map_err(|e| e.to_string())?
        .starts_with(MARKER)
    {
        return Err("Serviço não pertence a este aplicativo; preservado".into());
    }
    systemctl(&["disable", "--now", NAME])?;
    fs::remove_file(unit).map_err(|e| e.to_string())?;
    if binary.exists() {
        fs::remove_file(binary).map_err(|e| e.to_string())?;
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
    fn unit_path_escapes_spaces_quotes_and_specifiers() {
        assert_eq!(
            quote_path(std::path::Path::new("/home/a b/100%/app\"x")).unwrap(),
            "\"/home/a b/100%%/app\\\"x\""
        );
        assert!(quote_path(std::path::Path::new("/tmp/app\nextra")).is_err());
    }
}
