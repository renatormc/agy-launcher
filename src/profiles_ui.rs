//! Tela de perfis: mostra, salva, troca e remove contas do agy.

use crate::{
    agy,
    app::{SUCCESS, WARNING, notice, primary},
    profiles::{PendingLogin, Profile, Status, Store},
};
use eframe::egui::{self, Align, Frame, Layout, RichText, ScrollArea, Ui, Vec2};
use std::{
    io,
    time::{Duration, Instant},
};

const WIDTH: f32 = 560.0;
/// O login também pode mudar fora daqui, pelo agy ou pelo agy-switch.
const REFRESH: Duration = Duration::from_secs(2);

pub enum Event {
    Back,
    Login(PendingLogin),
}

#[derive(Clone)]
enum Command {
    Save(String),
    Switch(String),
    Login(String),
    Remove(String),
}

pub struct ProfilesScreen {
    store: Store,
    status: Status,
    agy_running: bool,
    refreshed: Instant,
    name: String,
    message: Option<Result<String, String>>,
    /// Ação à espera de confirmação.
    confirm: Option<Command>,
}

impl ProfilesScreen {
    pub fn new(store: Store, message: Option<Result<String, String>>) -> Self {
        let mut screen = Self {
            store,
            status: Status::default(),
            agy_running: false,
            refreshed: Instant::now(),
            name: String::new(),
            message,
            confirm: None,
        };
        screen.refresh();
        screen
    }

    fn refresh(&mut self) {
        self.refreshed = Instant::now();
        self.agy_running = agy::is_running();
        match self.store.status() {
            Ok(status) => self.status = status,
            Err(error) => {
                self.message = Some(Err(format!("Não foi possível ler os perfis: {error}.")))
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) -> Option<Event> {
        if self.refreshed.elapsed() >= REFRESH {
            self.refresh();
        }
        ui.ctx().request_repaint_after(REFRESH);

        if let Some(command) = self.confirm.clone() {
            let confirmed = self.confirmation(ui, &command)?;
            self.confirm = None;
            return confirmed.then(|| self.run(command)).flatten();
        }

        let mut event = None;
        let mut command = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let margin = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_width(WIDTH.min(ui.available_width()));
                        if ui.button("Voltar").clicked() {
                            event = Some(Event::Back);
                        }
                        ui.heading(RichText::new("Perfis").size(24.0));
                        ui.label("Cada perfil guarda o login de uma conta do Antigravity.");
                        if self.agy_running {
                            ui.colored_label(
                                WARNING,
                                "O Antigravity está aberto. Encerre as conversas antes de trocar de \
                                 perfil, para elas não misturarem as contas.",
                            );
                        }
                        match &self.message {
                            Some(Ok(text)) => drop(ui.colored_label(SUCCESS, text)),
                            Some(Err(text)) => drop(ui.colored_label(WARNING, text)),
                            None => {}
                        }
                        ui.add_space(8.0);
                        for profile in &self.status.profiles {
                            let current = self.status.current.as_ref() == Some(&profile.name);
                            command = row(ui, profile, current).or(command.take());
                        }
                        if self.status.profiles.is_empty() {
                            ui.weak("Nenhum perfil salvo ainda.");
                        }
                        ui.add_space(16.0);
                        command = self.new_profile(ui).or(command.take());
                    });
                });
            });

        if let Some(command) = command {
            self.message = None;
            let loses_login = matches!(command, Command::Switch(_) | Command::Login(_));
            if matches!(command, Command::Remove(_)) || loses_login && self.status.unsaved() {
                self.confirm = Some(command);
            } else {
                event = self.run(command).or(event);
            }
        }
        event
    }

    fn new_profile(&mut self, ui: &mut Ui) -> Option<Command> {
        ui.strong("Novo perfil");
        if self.status.unsaved() {
            let email = self
                .status
                .email
                .as_deref()
                .unwrap_or("e-mail desconhecido");
            ui.label(format!(
                "A conta conectada agora ({email}) ainda não está salva."
            ));
        }
        let label = ui.label("Nome do perfil, por exemplo “trabalho” ou “pessoal”:");
        ui.add(
            egui::TextEdit::singleline(&mut self.name)
                .char_limit(64)
                .margin(Vec2::new(10.0, 8.0))
                .desired_width(300.0),
        )
        .labelled_by(label.id);
        let name = self.name.trim();
        let valid = self.store.check_new(name);
        if let (false, Err(error)) = (name.is_empty(), &valid) {
            ui.colored_label(WARNING, sentence(error));
        }
        let mut command = None;
        ui.add_enabled_ui(valid.is_ok(), |ui| {
            ui.horizontal(|ui| {
                if self.status.unsaved() && ui.add(primary("Salvar conta atual")).clicked() {
                    command = Some(Command::Save(name.to_owned()));
                }
                if ui
                    .button("Entrar em outra conta…")
                    .on_hover_text("Abre o login do Antigravity e salva a conta neste perfil.")
                    .clicked()
                {
                    command = Some(Command::Login(name.to_owned()));
                }
            });
        });
        command
    }

    /// `None` enquanto a pessoa não responde.
    fn confirmation(&self, ui: &mut Ui, command: &Command) -> Option<bool> {
        let email = self
            .status
            .email
            .as_deref()
            .unwrap_or("e-mail desconhecido");
        let (title, text, button) = match command {
            Command::Remove(name) => (
                format!("Remover o perfil “{name}”?"),
                "O login salvo neste perfil será apagado deste computador. A conta em si e a conta \
                 conectada agora não mudam."
                    .to_owned(),
                "Remover",
            ),
            _ => (
                "A conta atual não está salva".to_owned(),
                format!(
                    "Se continuar, você precisará entrar de novo para voltar a usar a conta \
                     conectada agora ({email}). Para não perder o login, cancele e salve essa conta \
                     em um perfil antes."
                ),
                "Continuar sem salvar",
            ),
        };
        notice(ui, &title, &[&text], |ui| {
            if ui.add(primary("Cancelar")).clicked() {
                return Some(false);
            }
            ui.button(button).clicked().then_some(true)
        })
    }

    fn run(&mut self, command: Command) -> Option<Event> {
        let result = match command {
            Command::Save(name) => self
                .store
                .save(&name)
                .map(|()| format!("Conta salva no perfil “{name}”.")),
            Command::Switch(name) => self
                .store
                .switch(&name)
                .map(|()| format!("Agora o Antigravity usa o perfil “{name}”.")),
            Command::Remove(name) => self
                .store
                .remove(&name)
                .map(|()| format!("Perfil “{name}” removido.")),
            Command::Login(name) => match self.store.begin_login(&name) {
                Ok(pending) => return Some(Event::Login(pending)),
                Err(error) => Err(error),
            },
        };
        if result.is_ok() {
            self.name.clear();
        }
        self.message = Some(result.map_err(|error| sentence(&error)));
        self.refresh();
        None
    }
}

fn row(ui: &mut Ui, profile: &Profile, current: bool) -> Option<Command> {
    let mut command = None;
    Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Remover").clicked() {
                    command = Some(Command::Remove(profile.name.clone()));
                }
                if current {
                    ui.colored_label(SUCCESS, "Em uso");
                } else if ui.add(primary("Usar")).clicked() {
                    command = Some(Command::Switch(profile.name.clone()));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&profile.name).strong()).truncate());
                    let email = profile.email.as_deref().unwrap_or("e-mail desconhecido");
                    ui.add(egui::Label::new(RichText::new(email).weak()).truncate());
                });
            });
        });
    });
    command
}

/// Mensagem de erro com maiúscula no início e ponto no fim.
fn sentence(error: &io::Error) -> String {
    let text = error.to_string();
    let mut chars = text.trim_end_matches('.').chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    format!("{}{}.", first.unwrap_or_default(), chars.as_str())
}
