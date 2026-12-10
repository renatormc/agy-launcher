//! Instala o Antigravity CLI com o instalador oficial, sem abrir um terminal.

use crate::{
    agy,
    app::{notice, primary},
};
use eframe::egui::{self, OpenUrl, Spinner, Ui};
use std::{
    env, fs,
    io::{self, Read},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

/// O script confere a integridade do que baixa e instala só para o usuário atual.
const SCRIPT: &str = "\
    $ErrorActionPreference = 'Stop'; \
    try { \
        [Net.ServicePointManager]::SecurityProtocol = \
            [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; \
        Invoke-RestMethod 'https://antigravity.google/cli/install.ps1' | Invoke-Expression \
    } catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }";

pub enum Event {
    Back,
    /// O agy foi encontrado; segue para a pasta escolhida antes, se houver.
    Ready(Option<PathBuf>),
}

pub struct InstallScreen {
    folder: Option<PathBuf>,
    job: Option<Job>,
    error: Option<String>,
}

impl InstallScreen {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self {
            folder,
            job: None,
            error: None,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) -> Option<Event> {
        match self.job.as_mut().and_then(Job::result) {
            Some(Ok(())) if agy::find().is_some() => {
                self.job = None;
                return Some(Event::Ready(self.folder.take()));
            }
            Some(result) => {
                self.job = None;
                let detail = result.err().unwrap_or_default();
                self.error = Some(format!(
                    "Não foi possível instalar. Confira a internet e tente de novo.\n{detail}"
                ));
            }
            None => {}
        }
        if self.job.is_some() {
            self.installing(ui);
            return None;
        }
        self.missing(ui)
    }

    fn missing(&mut self, ui: &mut Ui) -> Option<Event> {
        let error = self.error.clone();
        let mut paragraphs = vec![
            "Este programa usa o Antigravity CLI, do Google, que não está neste computador.",
            "Clique em “Instalar agora” para baixá-lo do site oficial (cerca de 300 MB). Não precisa \
             de administrador.",
        ];
        paragraphs.extend(error.as_deref());
        notice(ui, "Falta instalar o Antigravity", &paragraphs, |ui| {
            if ui.add(primary("Instalar agora")).clicked() {
                self.error = None;
                match Job::start(SCRIPT) {
                    Ok(job) => self.job = Some(job),
                    Err(error) => {
                        self.error = Some(format!("Não foi possível abrir o instalador: {error}"));
                    }
                }
            }
            if ui.button("Já instalei").clicked() {
                if agy::find().is_some() {
                    return Some(Event::Ready(self.folder.take()));
                }
                self.error = Some("Ainda não encontrei o Antigravity neste computador.".into());
            }
            if ui.button("Ver página oficial").clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(agy::INSTALL_URL));
            }
            (self.folder.is_some() && ui.button("Voltar").clicked()).then_some(Event::Back)
        })
    }

    fn installing(&mut self, ui: &mut Ui) {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
        // Com o programa já no lugar, interromper deixaria o arquivo pela metade.
        let finishing = agy::find().is_some();
        let progress = match downloaded() {
            _ if finishing => "Finalizando…".to_owned(),
            Some(bytes) if bytes > 0 => format!("Baixando… {} MB", bytes / 1_000_000),
            _ => "Preparando…".to_owned(),
        };
        let cancelled = notice(
            ui,
            "Instalando o Antigravity",
            &["Isso pode levar alguns minutos. Deixe esta janela aberta."],
            |ui| {
                ui.add(Spinner::new().size(24.0));
                ui.label(progress);
                ui.add_enabled(!finishing, egui::Button::new("Cancelar"))
                    .clicked()
                    .then_some(())
            },
        );
        if cancelled.is_some() {
            self.job = None;
        }
    }
}

/// Tamanho do arquivo temporário usado pelo instalador oficial.
fn downloaded() -> Option<u64> {
    let local = agy::local_data_dir()?;
    let file = local.join("antigravity").join("staging").join("agy.exe");
    fs::metadata(file).ok().map(|m| m.len())
}

struct Job {
    child: Child,
    errors: mpsc::Receiver<String>,
}

impl Job {
    fn start(script: &str) -> io::Result<Self> {
        let system = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let powershell =
            PathBuf::from(system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut child = Command::new(powershell)
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .current_dir(env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stderr = child.stderr.take().expect("stderr foi redirecionado");
        let (sender, errors) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes);
            let _ = sender.send(String::from_utf8_lossy(&bytes).into_owned());
        });
        Ok(Self { child, errors })
    }

    /// `None` enquanto a instalação não termina.
    fn result(&mut self) -> Option<Result<(), String>> {
        match self.child.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) if status.success() => Some(Ok(())),
            Ok(Some(_)) => {
                let text = self.errors.recv_timeout(Duration::from_secs(1));
                let text = text.unwrap_or_default();
                Some(Err(text.trim().chars().take(400).collect()))
            }
            Err(error) => Some(Err(error.to_string())),
        }
    }
}

impl Drop for Job {
    /// Cancela o download, mas não interrompe uma instalação na etapa final.
    fn drop(&mut self) {
        if agy::find().is_none() {
            let _ = self.child.kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn run(script: &str) -> Result<(), String> {
        let mut job = Job::start(script).unwrap();
        let start = Instant::now();
        loop {
            if let Some(result) = job.result() {
                return result;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "não terminou");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn reports_result_of_script() {
        assert_eq!(run("exit 0"), Ok(()));
        let error = run("[Console]::Error.WriteLine('sem rede'); exit 1");
        assert_eq!(error, Err("sem rede".into()));
    }
}
