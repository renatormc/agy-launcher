//! Preferências do usuário: aceite do aviso e pastas recentes.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_RECENT: usize = 6;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub risk_accepted: bool,
    pub recent: Vec<PathBuf>,
}

pub fn dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("agy-launcher"))
}

impl Config {
    /// Um arquivo ausente ou corrompido equivale à configuração inicial.
    pub fn load() -> Self {
        dir()
            .and_then(|d| fs::read(d.join("config.json")).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Falhar ao salvar não deve impedir o uso; o aviso apenas aparecerá de novo.
    pub fn save(&self) {
        let Some(dir) = dir() else { return };
        let result = fs::create_dir_all(&dir).and_then(|()| {
            let json = serde_json::to_vec_pretty(self)?;
            fs::write(dir.join("config.json"), json)
        });
        if let Err(error) = result {
            eprintln!("não foi possível salvar a configuração: {error}");
        }
    }

    pub fn add_recent(&mut self, folder: &Path) {
        self.recent.retain(|f| f != folder);
        self.recent.insert(0, folder.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_folders_are_unique_and_limited() {
        let mut config = Config::default();
        for i in 0..10 {
            config.add_recent(Path::new(&format!("/p{i}")));
        }
        config.add_recent(Path::new("/p7"));
        assert_eq!(config.recent.len(), MAX_RECENT);
        assert_eq!(config.recent[0], Path::new("/p7"));
        assert_eq!(
            config.recent.iter().filter(|f| f.ends_with("p7")).count(),
            1
        );
    }
}
