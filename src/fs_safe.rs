//! Symlink-safe, bounded, and atomic filesystem helpers for user configuration and state.
use std::{
    env,
    ffi::OsString,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "m68k",
    target_arch = "powerpc",
    target_arch = "powerpc64"
))]
const O_NOFOLLOW: i32 = 0o100000;
#[cfg(not(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "m68k",
    target_arch = "powerpc",
    target_arch = "powerpc64"
)))]
const O_NOFOLLOW: i32 = 0o400000;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn sanitize_text(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

pub fn clean_absolute_path(raw: OsString) -> Option<PathBuf> {
    let path = PathBuf::from(raw);
    if path.as_os_str().is_empty() || !path.is_absolute() {
        return None;
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return None;
    }
    Some(path)
}

pub fn user_home() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .and_then(clean_absolute_path)
        .ok_or_else(|| "HOME indisponível ou inválido".into())
}

pub fn config_root() -> Result<PathBuf, String> {
    env::var_os("XDG_CONFIG_HOME")
        .and_then(clean_absolute_path)
        .or_else(|| user_home().ok().map(|home| home.join(".config")))
        .ok_or_else(|| "Diretório de configuração indisponível".into())
}

pub fn ensure_dir(path: &Path, mode: u32) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(mode).create(path)?;
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_dir() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Diretório de destino inválido ou link simbólico",
        ));
    }
    Ok(())
}

pub fn reject_non_regular_existing(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_file() => Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Caminho existente não é um arquivo regular",
        )),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

pub fn read_regular_bounded(path: &Path, max_bytes: u64) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Links simbólicos e arquivos especiais não são aceitos",
        ));
    }
    if meta.len() > max_bytes {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Arquivo excede o tamanho máximo esperado",
        ));
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW)
        .open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Arquivo aberto não é regular",
        ));
    }
    let mut buffer = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut buffer)?;
    if buffer.len() as u64 > max_bytes {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Arquivo excede o tamanho máximo esperado",
        ));
    }
    String::from_utf8(buffer).map_err(|e| io::Error::new(ErrorKind::InvalidData, e))
}

fn open_temp_exclusive(parent: &Path, label: &str, mode: u32) -> io::Result<(PathBuf, File)> {
    let pid = std::process::id();
    for _ in 0..16 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let candidate = parent.join(format!(".{label}.{pid}.{nanos}.{seq}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .custom_flags(O_NOFOLLOW)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        ErrorKind::AlreadyExists,
        "Não foi possível criar arquivo temporário exclusivo",
    ))
}

pub fn write_atomic(path: &Path, content: &[u8], dir_mode: u32, file_mode: u32) -> io::Result<()> {
    reject_non_regular_existing(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "Caminho sem diretório pai"))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("state");
    ensure_dir(parent, dir_mode)?;
    let (temp, mut file) = open_temp_exclusive(parent, name, file_mode)?;
    let write_result = (|| -> io::Result<()> {
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        reject_non_regular_existing(path)?;
        fs::rename(&temp, path)
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    write_result
}

pub fn write_new_no_overwrite(
    path: &Path,
    content: &[u8],
    dir_mode: u32,
    file_mode: u32,
) -> io::Result<bool> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "Caminho sem diretório pai"))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("rule");
    ensure_dir(parent, dir_mode)?;
    let (temp, mut file) = open_temp_exclusive(parent, name, file_mode)?;
    let result = (|| -> io::Result<bool> {
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        match fs::hard_link(&temp, path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(error),
        }
    })();
    let _ = fs::remove_file(&temp);
    result
}

pub fn copy_executable_atomic(source: &Path, destination: &Path) -> io::Result<()> {
    reject_non_regular_existing(destination)?;
    let parent = destination
        .parent()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "Caminho sem diretório pai"))?;
    let name = destination
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("bin");
    ensure_dir(parent, 0o755)?;
    let mut src = File::open(source)?;
    if !src.metadata()?.file_type().is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Executável de origem inválido",
        ));
    }
    let (temp, mut dst) = open_temp_exclusive(parent, name, 0o755)?;
    let copy_result = (|| -> io::Result<()> {
        io::copy(&mut src, &mut dst)?;
        dst.sync_all()?;
        drop(dst);
        reject_non_regular_existing(destination)?;
        fs::rename(&temp, destination)
    })();
    if copy_result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    copy_result
}

pub fn open_lock_file(path: &Path) -> io::Result<File> {
    reject_non_regular_existing(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "Caminho sem diretório pai"))?;
    ensure_dir(parent, 0o700)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Arquivo de trava inválido",
        ));
    }
    Ok(file)
}

#[cfg(test)]
pub fn temp_test_dir(prefix: &str) -> PathBuf {
    let base = env::temp_dir();
    let pid = std::process::id();
    for _ in 0..64 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let candidate = base.join(format!("{prefix}-{pid}-{nanos}-{seq}"));
        match DirBuilder::new().mode(0o700).create(&candidate) {
            Ok(()) => return candidate,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("Falha ao criar diretório temporário seguro: {error}"),
        }
    }
    panic!("Não foi possível alocar diretório temporário exclusivo");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn rejects_relative_and_traversal_paths() {
        assert!(clean_absolute_path("relative/path".into()).is_none());
        assert!(clean_absolute_path("".into()).is_none());
        assert!(clean_absolute_path("/home/user/../etc".into()).is_none());
        assert!(clean_absolute_path("/home/user/.config".into()).is_some());
    }

    #[test]
    fn sanitizes_terminal_control_sequences() {
        assert_eq!(
            sanitize_text("Havit\x1b]52;c;evil\x07 Fuxi\nH3\r\0"),
            "Havit]52;c;evil FuxiH3"
        );
    }

    #[test]
    fn refuses_symlinks_and_enforces_permissions() {
        let root = temp_test_dir("headset-desk-fs-safe");
        let secret = root.join("secret");
        fs::write(&secret, "preserve").unwrap();
        let link = root.join("link");
        symlink(&secret, &link).unwrap();

        assert!(read_regular_bounded(&link, 64).is_err());
        assert!(write_atomic(&link, b"overwrite", 0o700, 0o600).is_err());
        assert!(open_lock_file(&link).is_err());
        assert!(!write_new_no_overwrite(&link, b"overwrite", 0o700, 0o600).unwrap());
        assert_eq!(fs::read_to_string(&secret).unwrap(), "preserve");

        let managed = root.join("sub/keep-awake");
        write_atomic(&managed, b"enabled\n", 0o700, 0o600).unwrap();
        let mode = fs::metadata(&managed).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(read_regular_bounded(&managed, 16).unwrap(), "enabled\n");
        assert!(read_regular_bounded(&managed, 4).is_err());

        fs::remove_dir_all(root).unwrap();
    }
}
