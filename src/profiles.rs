//! Perfis de conta do agy: salva o login atual e alterna entre os logins salvos.
//!
//! Usa os mesmos arquivos do agy-switch (`~/.agy-switch`), então os perfis
//! aparecem nos dois programas.

use crate::credential::Credential;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    System::SystemInformation::{GetLocalTime, GetSystemTime},
};

const TOKEN_FILE: &str = "antigravity-oauth-token";
const MAX_BACKUPS: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub email: Option<String>,
}

/// Situação dos perfis em um dado momento, para mostrar na tela.
#[derive(Default)]
pub struct Status {
    pub profiles: Vec<Profile>,
    /// Perfil que corresponde ao login atual do agy.
    pub current: Option<String>,
    pub logged_in: bool,
    pub email: Option<String>,
}

impl Status {
    /// Há um login no agy que se perderia ao trocar de conta.
    pub fn unsaved(&self) -> bool {
        self.logged_in && self.current.is_none()
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    active: Option<String>,
}

#[derive(Clone)]
pub struct Store {
    home: PathBuf,
    /// Onde o agy guarda o login quando não consegue usar o Windows.
    fallback: PathBuf,
    credential: Credential,
}

impl Store {
    pub fn open() -> io::Result<Self> {
        let user =
            dirs::home_dir().ok_or_else(|| io::Error::other("pasta pessoal não encontrada"))?;
        let dir = |name: &str, default: PathBuf| {
            env::var_os(name)
                .filter(|v| !v.is_empty())
                .map_or(default, PathBuf::from)
        };
        Ok(Self {
            home: dir("AGY_SWITCH_HOME", user.join(".agy-switch")),
            fallback: dir("AGY_HOME", user.join(".gemini").join("antigravity-cli"))
                .join(TOKEN_FILE),
            credential: Credential::new("gemini:antigravity", "antigravity"),
        })
    }

    pub fn status(&self) -> io::Result<Status> {
        let profiles = self.list()?;
        let live = self.live()?;
        let email = live.as_deref().and_then(email);
        let current = live
            .is_some()
            .then(|| self.matching(&profiles, email.as_deref()))
            .flatten();
        Ok(Status {
            profiles,
            current,
            logged_in: live.is_some(),
            email,
        })
    }

    /// Salva o login atual do agy em um perfil novo.
    pub fn save(&self, name: &str) -> io::Result<()> {
        self.check_new(name)?;
        let live = self
            .live()?
            .ok_or_else(|| io::Error::other("o Antigravity não está conectado a nenhuma conta"))?;
        self.write_profile(name, &live)?;
        self.set_active(Some(name))
    }

    pub fn switch(&self, name: &str) -> io::Result<()> {
        let token = fs::read(self.token_path(name))?;
        if self.status()?.current.as_deref() != Some(name) {
            self.sync_current()?;
            self.backup()?;
            self.credential.write(&token)?;
        }
        self.set_active(Some(name))
    }

    /// Apaga o perfil salvo. O login atual do agy não muda.
    pub fn remove(&self, name: &str) -> io::Result<()> {
        check_name(name)?;
        fs::remove_dir_all(self.profile_dir(name))?;
        if self.active().as_deref() == Some(name) {
            self.set_active(None)?;
        }
        Ok(())
    }

    /// Desconecta o agy para entrar em outra conta, que será salva como `name`.
    pub fn begin_login(&self, name: &str) -> io::Result<PendingLogin> {
        self.check_new(name)?;
        self.sync_current()?;
        self.backup()?;
        let pending = PendingLogin {
            store: self.clone(),
            name: name.to_owned(),
            previous: self.live()?,
            done: false,
        };
        self.credential.delete()?;
        remove_if_exists(&self.fallback)?;
        Ok(pending)
    }

    /// O nome é válido e ainda não está em uso.
    pub fn check_new(&self, name: &str) -> io::Result<()> {
        check_name(name)?;
        if self.token_path(name).exists() {
            return Err(io::Error::other(format!(
                "já existe um perfil chamado “{name}”"
            )));
        }
        Ok(())
    }

    fn live(&self) -> io::Result<Option<Vec<u8>>> {
        match self.credential.read()? {
            Some(token) => Ok(Some(token)),
            None => read_if_exists(&self.fallback),
        }
    }

    fn list(&self) -> io::Result<Vec<Profile>> {
        let entries = match fs::read_dir(self.home.join("profiles")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut profiles: Vec<_> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| check_name(name).is_ok())
            .filter_map(|name| {
                let token = fs::read(self.token_path(&name)).ok()?;
                let email = email(&token);
                Some(Profile { name, email })
            })
            .collect();
        profiles.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(profiles)
    }

    /// Perfil da conta `email`, com preferência para o último usado. A conta
    /// pode ter sido trocada dentro do próprio agy, então só o estado não basta.
    fn matching(&self, profiles: &[Profile], email: Option<&str>) -> Option<String> {
        let active = self.active();
        let mut same = profiles.iter().filter(|p| p.email.as_deref() == email);
        let found = same
            .clone()
            .find(|p| Some(&p.name) == active.as_ref())
            .or_else(|| email.and_then(|_| same.next()))?;
        Some(found.name.clone())
    }

    /// O agy renova o login sozinho: guarda a versão mais nova no perfil em uso.
    /// Sem e-mail não dá para ter certeza de que a conta é a mesma.
    fn sync_current(&self) -> io::Result<()> {
        let status = self.status()?;
        if let (Some(name), Some(_), Some(live)) = (status.current, status.email, self.live()?) {
            self.write_profile(&name, &live)?;
        }
        Ok(())
    }

    fn write_profile(&self, name: &str, token: &[u8]) -> io::Result<()> {
        let dir = self.profile_dir(name);
        write(&dir.join(TOKEN_FILE), token)?;
        let path = dir.join("meta.json");
        let mut meta: Map<String, Value> = fs::read(&path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        let now = utc_timestamp();
        meta.entry("created_at")
            .or_insert_with(|| now.clone().into());
        meta.insert("updated_at".into(), now.into());
        meta.insert("email".into(), email(token).into());
        write(&path, &serde_json::to_vec_pretty(&meta)?)
    }

    /// Guarda o login atual em `backups`, mantendo só os mais recentes.
    fn backup(&self) -> io::Result<()> {
        let Some(token) = self.live()? else {
            return Ok(());
        };
        let dir = self.home.join("backups");
        write(&dir.join(format!("{TOKEN_FILE}.{}", local_stamp())), &token)?;
        let mut backups: Vec<_> = fs::read_dir(&dir)?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(TOKEN_FILE))
            })
            .collect();
        backups.sort();
        for old in backups.iter().rev().skip(MAX_BACKUPS) {
            let _ = fs::remove_file(old);
        }
        Ok(())
    }

    fn active(&self) -> Option<String> {
        let data = fs::read(self.home.join("state.json")).ok()?;
        serde_json::from_slice::<State>(&data).ok()?.active
    }

    fn set_active(&self, name: Option<&str>) -> io::Result<()> {
        let state = State {
            active: name.map(str::to_owned),
        };
        write(
            &self.home.join("state.json"),
            &serde_json::to_vec_pretty(&state)?,
        )
    }

    fn profile_dir(&self, name: &str) -> PathBuf {
        self.home.join("profiles").join(name)
    }

    fn token_path(&self, name: &str) -> PathBuf {
        self.profile_dir(name).join(TOKEN_FILE)
    }
}

/// Login em outra conta em andamento. Se não for concluído, inclusive ao fechar
/// a janela, o login anterior volta.
pub struct PendingLogin {
    store: Store,
    name: String,
    previous: Option<Vec<u8>>,
    done: bool,
}

impl PendingLogin {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Salva a conta nova. Falha se ninguém entrou em uma conta.
    pub fn finish(mut self) -> io::Result<()> {
        self.store.save(&self.name)?;
        self.done = true;
        Ok(())
    }
}

impl Drop for PendingLogin {
    fn drop(&mut self) {
        if !self.done
            && let Some(token) = &self.previous
            && let Err(error) = self.store.credential.write(token)
        {
            eprintln!("não foi possível restaurar o login anterior: {error}");
        }
    }
}

/// Mesma regra do agy-switch. O ponto final é proibido porque o Windows o ignora.
fn check_name(name: &str) -> io::Result<()> {
    let valid = (1..=64).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if valid {
        Ok(())
    } else {
        Err(io::Error::other(
            "use no nome do perfil só letras sem acento, números, ponto, hífen e sublinhado, sem espaços",
        ))
    }
}

/// E-mail da conta de um login do agy.
fn email(token: &[u8]) -> Option<String> {
    let token: Value = serde_json::from_slice(token).ok()?;
    let text = |value: &Value, key: &str| {
        let text = value.get(key)?.as_str()?;
        (!text.is_empty()).then(|| text.to_owned())
    };
    text(&token, "id_token_email").or_else(|| {
        // Algumas versões do agy guardam só o JWT.
        let jwt = text(&token, "id_token")?;
        let payload = jwt.split('.').nth(1)?.trim_end_matches('=');
        let claims = URL_SAFE_NO_PAD.decode(payload).ok()?;
        text(&serde_json::from_slice(&claims).ok()?, "email")
    })
}

/// Grava em um arquivo temporário e renomeia, para nunca deixar um login pela metade.
fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", std::process::id()));
    let result = fs::write(&temp, data).and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn read_if_exists(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        result => result.map(Some),
    }
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn utc_timestamp() -> String {
    let mut t = SYSTEMTIME::default();
    unsafe { GetSystemTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Data e hora local com microssegundos, como nos backups do agy-switch.
fn local_stamp() -> String {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}000",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    /// Gravações simultâneas no Gerenciador de Credenciais podem se perder.
    static CREDENTIALS: Mutex<()> = Mutex::new(());

    /// Perfis e credencial só do teste: nunca toca no login real do agy.
    struct Sandbox(Store, #[allow(dead_code)] MutexGuard<'static, ()>);

    impl Sandbox {
        fn new(test: &str) -> Self {
            let id = format!("agy-launcher-teste-{test}-{}", std::process::id());
            let home = env::temp_dir().join(&id);
            let store = Store {
                fallback: home.join("agy").join(TOKEN_FILE),
                home,
                credential: Credential::new(&id, "teste"),
            };
            let lock = CREDENTIALS.lock();
            Self(store, lock.unwrap_or_else(PoisonError::into_inner))
        }

        fn login(&self, email: &str, version: u32) {
            self.0.credential.write(&token(email, version)).unwrap();
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = self.0.credential.delete();
            let _ = fs::remove_dir_all(&self.0.home);
        }
    }

    fn token(email: &str, version: u32) -> Vec<u8> {
        format!(r#"{{"id_token_email":"{email}","token":{version}}}"#).into_bytes()
    }

    #[test]
    fn saves_switches_and_removes() {
        let sandbox = Sandbox::new("troca");
        let store = &sandbox.0;
        assert!(store.save("a").is_err(), "sem login não há o que salvar");

        sandbox.login("a@x.com", 1);
        assert!(store.status().unwrap().unsaved());
        store.save("a").unwrap();
        assert!(store.save("A").is_err(), "nome repetido");
        sandbox.login("b@x.com", 1);
        store.save("b").unwrap();
        assert_eq!(store.status().unwrap().current.as_deref(), Some("b"));

        // O agy renovou o login de "b": a versão nova não pode se perder.
        sandbox.login("b@x.com", 2);
        store.switch("a").unwrap();
        assert_eq!(store.live().unwrap().unwrap(), token("a@x.com", 1));
        assert_eq!(store.status().unwrap().current.as_deref(), Some("a"));
        store.switch("b").unwrap();
        assert_eq!(store.live().unwrap().unwrap(), token("b@x.com", 2));

        store.remove("b").unwrap();
        let status = store.status().unwrap();
        assert_eq!(status.profiles.len(), 1);
        assert!(status.unsaved());
        assert_eq!(store.active(), None);
    }

    #[test]
    fn account_changed_inside_agy_does_not_overwrite_profile() {
        let sandbox = Sandbox::new("externa");
        let store = &sandbox.0;
        sandbox.login("a@x.com", 1);
        store.save("a").unwrap();
        sandbox.login("b@x.com", 1);
        store.save("b").unwrap();

        // O estado diz "b", mas a pessoa entrou em outra conta pelo agy.
        sandbox.login("a@x.com", 2);
        assert_eq!(store.status().unwrap().current.as_deref(), Some("a"));
        store.switch("b").unwrap();
        assert_eq!(store.live().unwrap().unwrap(), token("b@x.com", 1));
        assert_eq!(
            fs::read(store.token_path("a")).unwrap(),
            token("a@x.com", 2)
        );
    }

    #[test]
    fn login_is_saved_or_undone() {
        let sandbox = Sandbox::new("login");
        let store = &sandbox.0;
        sandbox.login("a@x.com", 1);

        let pending = store.begin_login("b").unwrap();
        assert_eq!(store.live().unwrap(), None);
        drop(pending);
        assert_eq!(store.live().unwrap().unwrap(), token("a@x.com", 1));

        let pending = store.begin_login("b").unwrap();
        assert!(pending.finish().is_err(), "ninguém entrou");
        assert_eq!(store.live().unwrap().unwrap(), token("a@x.com", 1));

        let pending = store.begin_login("b").unwrap();
        sandbox.login("b@x.com", 1);
        pending.finish().unwrap();
        assert_eq!(store.live().unwrap().unwrap(), token("b@x.com", 1));
        assert_eq!(store.status().unwrap().current.as_deref(), Some("b"));
    }

    #[test]
    fn old_backups_are_deleted() {
        let sandbox = Sandbox::new("backup");
        let dir = sandbox.0.home.join("backups");
        for i in 0..15 {
            write(&dir.join(format!("{TOKEN_FILE}.2000-{i:02}")), b"x").unwrap();
        }
        sandbox.login("a@x.com", 1);
        sandbox.0.backup().unwrap();
        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        names.sort();
        assert_eq!(names.len(), MAX_BACKUPS);
        assert_eq!(
            fs::read(names.last().unwrap()).unwrap(),
            token("a@x.com", 1)
        );
    }

    #[test]
    fn email_from_token() {
        let jwt = URL_SAFE_NO_PAD.encode(r#"{"email":"jwt@x.com"}"#);
        let jwt = format!(r#"{{"id_token":"x.{jwt}.y"}}"#);
        assert_eq!(email(&token("a@x.com", 1)).as_deref(), Some("a@x.com"));
        assert_eq!(email(jwt.as_bytes()).as_deref(), Some("jwt@x.com"));
        for invalid in [r#"{"id_token":"não é jwt"}"#, "não é json", "[]", ""] {
            assert_eq!(email(invalid.as_bytes()), None);
        }
    }

    #[test]
    fn profile_names() {
        for name in ["trabalho", "a.b_c-1"] {
            assert!(check_name(name).is_ok(), "{name}");
        }
        for name in ["", ".x", "a/b", "../x", r"a\b", "a b", "a."] {
            assert!(check_name(name).is_err(), "{name}");
        }
    }
}
