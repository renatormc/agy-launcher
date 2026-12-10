//! Localiza o executável do Antigravity CLI.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

pub const INSTALL_URL: &str = "https://antigravity.google/docs/cli/install";
pub const ARGS: &[&str] = &["--dangerously-skip-permissions"];

const EXE: &str = if cfg!(windows) { "agy.exe" } else { "agy" };

/// Procura no PATH e nos locais padrão do instalador oficial. Programas abertos
/// por ícone muitas vezes não recebem o PATH configurado no terminal.
pub fn find() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .chain(default_dirs())
        .map(|dir| dir.join(EXE))
        .find(|file| is_executable(file))
}

fn default_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        dirs.extend(dirs::data_local_dir().map(|d| d.join("agy").join("bin")));
    } else {
        dirs.extend(["/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    }
    dirs.extend(dirs::home_dir().map(|d| d.join(".local").join("bin")));
    dirs
}

#[cfg(unix)]
fn is_executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    file.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(file: &Path) -> bool {
    file.is_file()
}

/// PATH para o agy, garantindo que a pasta dele esteja incluída.
pub fn child_path(agy: &Path) -> Option<OsString> {
    let dir = agy.parent()?.to_path_buf();
    let current = env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<_> = env::split_paths(&current).collect();
    if !dirs.contains(&dir) {
        dirs.push(dir);
    }
    env::join_paths(dirs).ok()
}
