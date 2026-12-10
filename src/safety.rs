//! Reconhece pastas onde um agente sem confirmações poderia causar um grande estrago.

use std::path::{Path, PathBuf};

/// Motivo pelo qual a pasta é crítica, ou `None` se for uma pasta comum.
pub fn critical_reason(folder: &Path) -> Option<&'static str> {
    if folder.parent().is_none() {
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
    }
    if system_dirs().iter().any(|d| inside(folder, d)) {
        return Some("Esta pasta faz parte do sistema operacional.");
    }
    None
}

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

/// No Windows os caminhos não diferenciam maiúsculas de minúsculas.
fn normalized(path: &Path) -> PathBuf {
    path.to_string_lossy().to_lowercase().into()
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

    #[test]
    fn system_dirs_are_critical() {
        assert!(critical_reason(Path::new(r"C:\")).is_some());
        assert!(critical_reason(Path::new(r"c:\windows\System32")).is_some());
        assert!(critical_reason(Path::new(r"C:\Program Files")).is_some());
    }
}
