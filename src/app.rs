//! Janela do launcher: escolha da pasta, avisos e sessão do agy.

use crate::{
    agy,
    config::Config,
    install::{self, InstallScreen},
    profiles::{PendingLogin, Store},
    profiles_ui::{self, ProfilesScreen},
    safety,
    term::{Command, Terminal},
};
use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, Frame, Layout, Margin, Panel, RichText, Ui, Vec2,
    ViewportCommand,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc,
};

const TITLE: &str = "Antigravity";
const ACCENT: Color32 = Color32::from_rgb(0x52, 0x5c, 0xf0);
pub const SUCCESS: Color32 = Color32::from_rgb(0x8b, 0xd4, 0x9c);
pub const WARNING: Color32 = Color32::from_rgb(0xff, 0xc7, 0x77);

enum Screen {
    Home,
    Install(InstallScreen),
    RiskNotice(PathBuf),
    CriticalFolder(PathBuf, &'static str),
    Session(PathBuf, Terminal),
    Profiles(ProfilesScreen),
    /// O terminal vem antes para o agy ser encerrado antes de o login ser desfeito.
    Login(Terminal, PendingLogin),
}

enum Action {
    Pick,
    Open(PathBuf),
    AcceptRisk(PathBuf),
    OpenCritical(PathBuf),
    Home,
    Installed,
    Profiles,
    Login(PendingLogin),
    LoginEnded,
    CancelLogin,
}

pub struct App {
    config: Config,
    screen: Screen,
    error: Option<String>,
    info: Option<&'static str>,
    /// Resposta do seletor de pastas do sistema, enquanto ele está aberto.
    picker: Option<mpsc::Receiver<Option<PathBuf>>>,
    logo: Option<egui::TextureHandle>,
    /// Conta em uso, mostrada na tela inicial.
    account: String,
}

impl App {
    pub fn new(ctx: &egui::Context, folder: Option<PathBuf>) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        ctx.all_styles_mut(|style| {
            style.spacing.button_padding = Vec2::new(14.0, 8.0);
            style.spacing.item_spacing = Vec2::new(10.0, 10.0);
            style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(215);
        });
        let mut app = Self {
            config: Config::load(),
            screen: Screen::Home,
            error: None,
            info: None,
            picker: None,
            logo: load_logo(ctx),
            account: account(),
        };
        if let Some(folder) = folder {
            app.open(ctx, &folder, false);
        } else if agy::find().is_none() {
            app.screen = Screen::Install(InstallScreen::new(None));
        }
        app
    }

    /// Abre a pasta, passando antes pelos avisos que ainda forem necessários.
    fn open(&mut self, ctx: &egui::Context, folder: &Path, critical_confirmed: bool) {
        self.error = None;
        self.info = None;
        self.screen = Screen::Home;
        let folder = match dunce::canonicalize(folder) {
            Ok(path) if path.is_dir() => path,
            _ => {
                self.config.recent.retain(|f| f != folder);
                self.config.save();
                self.error = Some(format!("Não encontrei a pasta {}", folder.display()));
                return;
            }
        };
        let Some(program) = agy::find() else {
            self.screen = Screen::Install(InstallScreen::new(Some(folder)));
            return;
        };
        if !self.config.risk_accepted {
            self.screen = Screen::RiskNotice(folder);
            return;
        }
        if !critical_confirmed && let Some(reason) = safety::critical_reason(&folder) {
            self.screen = Screen::CriticalFolder(folder, reason);
            return;
        }

        match spawn(ctx, program, agy::ARGS, folder.clone()) {
            Ok(terminal) => {
                self.config.add_recent(&folder);
                self.config.save();
                ctx.send_viewport_cmd(ViewportCommand::Title(format!(
                    "{} – {TITLE}",
                    folder_name(&folder)
                )));
                self.screen = Screen::Session(folder, terminal);
            }
            Err(error) => {
                self.error = Some(format!("Não foi possível iniciar o Antigravity: {error}"));
            }
        }
    }

    fn show_profiles(&mut self, message: Option<Result<String, String>>) {
        match Store::open() {
            Ok(store) => self.screen = Screen::Profiles(ProfilesScreen::new(store, message)),
            Err(error) => self.error = Some(format!("Não foi possível abrir os perfis: {error}")),
        }
    }

    /// Se algo falhar, `pending` é descartado e o login anterior volta.
    fn login(&mut self, ctx: &egui::Context, pending: PendingLogin) {
        let result = agy::find()
            .ok_or_else(|| "o Antigravity não está instalado".to_owned())
            .and_then(|program| {
                spawn(ctx, program, agy::LOGIN_ARGS, std::env::temp_dir())
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(terminal) => self.screen = Screen::Login(terminal, pending),
            Err(error) => {
                drop(pending);
                self.show_profiles(Some(Err(format!(
                    "Não foi possível abrir o login: {error}."
                ))));
            }
        }
    }

    fn end_login(&mut self, cancelled: bool) {
        let Screen::Login(terminal, pending) = std::mem::replace(&mut self.screen, Screen::Home)
        else {
            return;
        };
        drop(terminal);
        let name = pending.name().to_owned();
        let message = if cancelled {
            drop(pending);
            Err("Login cancelado. A conta anterior continua conectada.".to_owned())
        } else {
            match pending.finish() {
                Ok(()) => Ok(format!(
                    "Conta salva no perfil “{name}”, que agora está em uso."
                )),
                Err(error) => Err(format!("O login não foi concluído: {error}.")),
            }
        };
        self.show_profiles(Some(message));
    }

    fn pick_folder(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.picker.is_some() {
            return;
        }
        let start = self.config.recent.first().and_then(|f| f.parent());
        let mut dialog = rfd::FileDialog::new()
            .set_title("Escolha a pasta de trabalho")
            .set_parent(frame);
        if let Some(dir) = start.map(Path::to_path_buf).or_else(dirs::home_dir) {
            dialog = dialog.set_directory(dir);
        }
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(dialog.pick_folder());
            ctx.request_repaint();
        });
        self.picker = Some(receiver);
    }

    fn home(&self, ui: &mut Ui) -> Option<Action> {
        let mut action = None;
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui
                .add_enabled(self.picker.is_none(), Button::new(&self.account))
                .on_hover_text("Salvar e trocar contas do Antigravity")
                .clicked()
            {
                action = Some(Action::Profiles);
            }
        });
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.1);
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(84.0)));
            }
            ui.heading(RichText::new("Em qual pasta você quer trabalhar?").size(24.0));
            ui.label("O Antigravity vai ler e alterar os arquivos da pasta escolhida.");
            if let Some(info) = self.info {
                ui.colored_label(SUCCESS, info);
            }
            ui.add_space(8.0);
            let picking = self.picker.is_some();
            let text = if picking {
                "Escolhendo…"
            } else {
                "Escolher pasta…"
            };
            if ui.add_enabled(!picking, primary(text)).clicked() {
                action = Some(Action::Pick);
            }
            if let Some(error) = &self.error {
                ui.colored_label(WARNING, error);
            }
            if !self.config.recent.is_empty() {
                ui.add_space(16.0);
                ui.weak("Pastas recentes");
                for folder in &self.config.recent {
                    let button = Button::new(folder_name(folder))
                        .right_text(RichText::new(parent_name(folder)).weak())
                        .truncate()
                        .min_size(Vec2::new(460.0, 34.0));
                    let button = ui
                        .scope(|ui| {
                            ui.set_max_width(460.0);
                            ui.add_enabled(!picking, button)
                        })
                        .inner;
                    if button.on_hover_text(folder.to_string_lossy()).clicked() {
                        action = Some(Action::Open(folder.clone()));
                    }
                }
            }
        });
        action
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut action = None;

        match self.picker.as_ref().map(|picker| picker.try_recv()) {
            Some(Ok(folder)) => {
                self.picker = None;
                action = folder.map(Action::Open);
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.picker = None;
                self.error = Some("Não foi possível abrir o seletor de pastas.".into());
            }
            _ => {}
        }

        let panel = CentralPanel::default()
            .frame(Frame::central_panel(ui.style()).inner_margin(Margin::same(24)));
        let clicked = match &mut self.screen {
            Screen::Session(folder, terminal) => session(ui, folder, terminal, &self.account),
            Screen::Home => panel.show(ui, |ui| self.home(ui)).inner,
            Screen::Install(screen) => {
                panel
                    .show(ui, |ui| screen.ui(ui))
                    .inner
                    .map(|event| match event {
                        install::Event::Back => Action::Home,
                        install::Event::Ready(Some(folder)) => Action::Open(folder),
                        install::Event::Ready(None) => Action::Installed,
                    })
            }
            Screen::RiskNotice(folder) => panel.show(ui, |ui| risk_notice(ui, folder)).inner,
            Screen::CriticalFolder(folder, reason) => {
                panel
                    .show(ui, |ui| critical_folder(ui, folder, reason))
                    .inner
            }
            Screen::Profiles(screen) => {
                panel
                    .show(ui, |ui| screen.ui(ui))
                    .inner
                    .map(|event| match event {
                        profiles_ui::Event::Back => Action::Home,
                        profiles_ui::Event::Login(pending) => Action::Login(pending),
                    })
            }
            Screen::Login(terminal, pending) => login(ui, terminal, pending.name()),
        };

        match clicked.or(action) {
            Some(Action::Pick) => self.pick_folder(&ctx, frame),
            Some(Action::Open(folder)) => self.open(&ctx, &folder, false),
            Some(Action::OpenCritical(folder)) => self.open(&ctx, &folder, true),
            Some(Action::AcceptRisk(folder)) => {
                self.config.risk_accepted = true;
                self.config.save();
                self.open(&ctx, &folder, false);
            }
            Some(Action::Home) => {
                self.error = None;
                self.account = account();
                self.screen = Screen::Home;
                ctx.send_viewport_cmd(ViewportCommand::Title(TITLE.into()));
            }
            Some(Action::Installed) => {
                self.info = Some(
                    "Antigravity instalado! Escolha uma pasta para começar. Na primeira vez, ele \
                     pede para entrar na sua conta Google.",
                );
                self.screen = Screen::Home;
            }
            Some(Action::Profiles) => {
                ctx.send_viewport_cmd(ViewportCommand::Title(TITLE.into()));
                self.show_profiles(None);
            }
            Some(Action::Login(pending)) => self.login(&ctx, pending),
            Some(Action::LoginEnded) => self.end_login(false),
            Some(Action::CancelLogin) => self.end_login(true),
            None => {}
        }
    }
}

fn spawn(
    ctx: &egui::Context,
    program: PathBuf,
    args: &[&str],
    folder: PathBuf,
) -> std::io::Result<Terminal> {
    let mut env = HashMap::new();
    if let Some(path) = agy::child_path(&program) {
        env.insert("PATH".into(), path.to_string_lossy().into_owned());
    }
    let command = Command {
        program,
        args: args.iter().map(|arg| arg.to_string()).collect(),
        folder,
        env,
    };
    Terminal::spawn(command, ctx.clone())
}

/// Texto do botão que abre os perfis.
fn account() -> String {
    let status = Store::open().and_then(|store| store.status());
    match status.map(|status| (status.current, status.email)) {
        Ok((Some(name), _)) => format!("Perfil: {name}"),
        Ok((None, Some(email))) => format!("Conta: {email}"),
        _ => "Perfis".to_owned(),
    }
}

fn login(ui: &mut Ui, terminal: &mut Terminal, name: &str) -> Option<Action> {
    let mut action = None;
    let bar = Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(12, 6));
    Panel::top("login").frame(bar).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Cancelar").clicked() {
                    action = Some(Action::CancelLogin);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.strong(format!("Entre na conta do perfil “{name}”"));
                    ui.add(
                        egui::Label::new(
                            RichText::new("Continue no navegador que vai abrir.").weak(),
                        )
                        .truncate(),
                    );
                });
            });
        });
    });
    CentralPanel::default()
        .frame(Frame::new().fill(crate::term::BACKGROUND).inner_margin(6))
        .show(ui, |ui| terminal.ui(ui));
    if terminal.exit_status().is_some() {
        action = action.or(Some(Action::LoginEnded));
    }
    action
}

fn session(ui: &mut Ui, folder: &Path, terminal: &mut Terminal, account: &str) -> Option<Action> {
    let mut action = None;
    let bar = Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(12, 6));
    Panel::top("barra").frame(bar).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button("Abrir outra pasta")
                    .on_hover_text("Abre uma nova janela; esta continua funcionando.")
                    .clicked()
                    && let Ok(exe) = std::env::current_exe()
                    && let Err(error) = std::process::Command::new(exe).spawn()
                {
                    eprintln!("não foi possível abrir outra janela: {error}");
                }
                // Trocar de conta com o agy aberto misturaria os logins.
                ui.menu_button(account, |ui| {
                    ui.label("Para trocar de perfil, esta conversa precisa ser encerrada.");
                    if ui.button("Encerrar e abrir os perfis").clicked() {
                        action = Some(Action::Profiles);
                    }
                });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.strong(folder_name(folder));
                    ui.add(
                        egui::Label::new(RichText::new(folder.to_string_lossy()).weak()).truncate(),
                    );
                });
            });
        });
    });

    if let Some(success) = terminal.exit_status() {
        Panel::bottom("encerrado").frame(bar).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                if success {
                    ui.label("A conversa foi encerrada.");
                } else {
                    ui.colored_label(WARNING, "O Antigravity parou com um erro.");
                }
                if ui.add(primary("Abrir novamente")).clicked() {
                    action = Some(Action::Open(folder.to_path_buf()));
                }
                if ui.button("Escolher outra pasta").clicked() {
                    action = Some(Action::Home);
                }
            });
        });
    }

    CentralPanel::default()
        .frame(Frame::new().fill(crate::term::BACKGROUND).inner_margin(6))
        .show(ui, |ui| terminal.ui(ui));
    action
}

fn risk_notice(ui: &mut Ui, folder: &Path) -> Option<Action> {
    notice(
        ui,
        "Antes de começar",
        &[
            "O Antigravity vai trabalhar sem pedir confirmação: ele pode criar, alterar e apagar \
             arquivos e executar comandos no computador por conta própria.",
            "Use pastas específicas de cada projeto e tenha uma cópia do que for importante. Ele \
             não fica preso à pasta escolhida.",
            "Este aviso aparece só uma vez.",
        ],
        |ui| {
            if ui.add(primary("Entendi, continuar")).clicked() {
                return Some(Action::AcceptRisk(folder.to_path_buf()));
            }
            ui.button("Cancelar").clicked().then_some(Action::Home)
        },
    )
}

fn critical_folder(ui: &mut Ui, folder: &Path, reason: &str) -> Option<Action> {
    let path = folder.to_string_lossy();
    notice(
        ui,
        "Tem certeza de que quer usar esta pasta?",
        &[
            &path,
            reason,
            "O Antigravity pode alterar ou apagar arquivos sem perguntar. É mais seguro escolher \
             uma pasta só do seu projeto.",
        ],
        |ui| {
            if ui.add(primary("Escolher outra pasta")).clicked() {
                return Some(Action::Home);
            }
            ui.button("Abrir mesmo assim")
                .clicked()
                .then(|| Action::OpenCritical(folder.to_path_buf()))
        },
    )
}

pub fn notice<T>(
    ui: &mut Ui,
    title: &str,
    paragraphs: &[&str],
    buttons: impl FnOnce(&mut Ui) -> Option<T>,
) -> Option<T> {
    const WIDTH: f32 = 560.0;
    let margin = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
    ui.add_space(ui.available_height() * 0.2);
    ui.horizontal(|ui| {
        ui.add_space(margin);
        ui.vertical(|ui| {
            ui.set_max_width(WIDTH);
            ui.heading(RichText::new(title).size(24.0).color(WARNING));
            for paragraph in paragraphs {
                ui.label(RichText::new(*paragraph).size(15.0));
            }
            ui.add_space(12.0);
            ui.horizontal(buttons).inner
        })
        .inner
    })
    .inner
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let icon = eframe::icon_data::from_png_bytes(crate::ICON).ok()?;
    let size = [icon.width as usize, icon.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
    Some(ctx.load_texture("logo", image, egui::TextureOptions::LINEAR))
}

pub fn primary(text: &str) -> Button<'_> {
    Button::new(RichText::new(text).size(16.0).color(Color32::WHITE)).fill(ACCENT)
}

fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .unwrap_or(folder.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn parent_name(folder: &Path) -> String {
    folder
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}
