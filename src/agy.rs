//! Localiza o executável do Antigravity CLI.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};

pub const INSTALL_URL: &str = "https://antigravity.google/docs/cli/install";
pub const ARGS: &[&str] = &["--dangerously-skip-permissions"];
/// Entra em uma conta pelo navegador e termina.
pub const LOGIN_ARGS: &[&str] = &["login"];

const EXE: &str = "agy.exe";

/// Procura no PATH e nos locais padrão do instalador oficial. Programas abertos
/// por ícone muitas vezes não recebem o PATH configurado no terminal.
pub fn find() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .chain(default_dirs())
        .map(|dir| dir.join(EXE))
        .find(|file| file.is_file())
}

/// A mesma pasta que o instalador oficial usa.
pub fn local_data_dir() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(dirs::data_local_dir)
}

fn default_dirs() -> Vec<PathBuf> {
    let local = local_data_dir().map(|d| d.join("agy").join("bin"));
    let home = dirs::home_dir().map(|d| d.join(".local").join("bin"));
    local.into_iter().chain(home).collect()
}

/// Há algum agy aberto neste computador, dentro ou fora do launcher.
pub fn is_running() -> bool {
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `dwSize` informa o tamanho de `entry`, e o handle é fechado no fim.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more && !found {
            let name = entry
                .szExeFile
                .split(|c| *c == 0)
                .next()
                .unwrap_or_default();
            found = String::from_utf16_lossy(name).eq_ignore_ascii_case(EXE);
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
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
