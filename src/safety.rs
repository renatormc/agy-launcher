//! Reconhece pastas onde um agente sem confirmações poderia causar um grande estrago.

use std::path::{Path, PathBuf};

/// Motivo pelo qual a pasta é crítica, ou `None` se for uma pasta comum.
pub fn critical_reason(folder: &Path) -> Option<&'static str> {
    if folder.parent().is_none() || is_mount_root(folder) {
        return Some("Esta é a raiz de um disco inteiro.");
    }
    if let Some(home) = dirs::home_dir().and_then(|h| dunce::canonicalize(h).ok()) {
        if same(folder, &home) {
            return Some("Esta é a sua pasta pessoal inteira, com todos os seus arquivos.");
        }
        if inside(&home, folder) {
            return Some("Esta pasta contém as pastas pessoais dos usuários do computador.");
        }
        let private = [".ssh", ".gnupg", ".config", ".local", "AppData"];
        if private.iter().any(|d| inside(folder, &home.join(d))) {
            return Some("Esta pasta guarda configurações e senhas dos seus programas.");
        }
        // Alguns sistemas guardam as pastas pessoais dentro de /var/home.
        if inside(folder, &home) {
            return None;
        }
    }
    if system_dirs().iter().any(|d| inside(folder, d)) {
        return Some("Esta pasta faz parte do sistema operacional.");
    }
    None
}

#[cfg(windows)]
fn system_dirs() -> Vec<PathBuf> {
    [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .collect()
}

#[cfg(not(windows))]
fn system_dirs() -> Vec<PathBuf> {
    [
        "/bin",
        "/boot",
        "/dev",
        "/etc",
        "/lib",
        "/opt",
        "/proc",
        "/root",
        "/run/systemd",
        "/sbin",
        "/sys",
        "/usr",
        "/var",
    ]
    .map(PathBuf::from)
    .to_vec()
}

#[cfg(unix)]
fn is_mount_root(folder: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &Path| p.metadata().map(|m| m.dev()).ok();
    match folder.parent() {
        Some(parent) => dev(folder) != dev(parent),
        None => true,
    }
}

#[cfg(not(unix))]
fn is_mount_root(_: &Path) -> bool {
    false
}

/// No Windows os caminhos não diferenciam maiúsculas de minúsculas.
fn normalized(path: &Path) -> PathBuf {
    if cfg!(windows) {
        path.to_string_lossy().to_lowercase().into()
    } else {
        path.to_path_buf()
    }
}

fn same(a: &Path, b: &Path) -> bool {
    normalized(a) == normalized(b)
}

/// `path` é `base` ou está dentro dela.
fn inside(path: &Path, base: &Path) -> bool {
    normalized(path).starts_with(normalized(base))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_and_its_parents_are_critical() {
        let home = dunce::canonicalize(dirs::home_dir().unwrap()).unwrap();
        for folder in home.ancestors() {
            assert!(critical_reason(folder).is_some(), "{folder:?}");
        }
        assert!(critical_reason(&home.join(".ssh")).is_some());
    }

    #[test]
    fn ordinary_project_is_not_critical() {
        assert_eq!(
            critical_reason(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src")),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn unix_system_dirs() {
        assert!(critical_reason(Path::new("/")).is_some());
        assert!(critical_reason(Path::new("/etc")).is_some());
        assert!(critical_reason(Path::new("/usr/share")).is_some());
        assert!(critical_reason(Path::new("/proc")).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn windows_system_dirs() {
        assert!(critical_reason(Path::new(r"C:\")).is_some());
        assert!(critical_reason(Path::new(r"c:\windows\System32")).is_some());
        assert!(critical_reason(Path::new(r"C:\Program Files")).is_some());
    }
}
