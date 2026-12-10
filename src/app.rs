//! Janela do launcher: escolha da pasta, avisos e sessão do agy.

use crate::{
    agy,
    config::Config,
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
const WARNING: Color32 = Color32::from_rgb(0xff, 0xc7, 0x77);

enum Screen {
    Home,
    AgyMissing(PathBuf),
    RiskNotice(PathBuf),
    CriticalFolder(PathBuf, &'static str),
    Session(PathBuf, Terminal),
}

enum Action {
    Pick,
    Open(PathBuf),
    AcceptRisk(PathBuf),
    OpenCritical(PathBuf),
    Home,
}

pub struct App {
    config: Config,
    screen: Screen,
    error: Option<String>,
    /// Resposta do seletor de pastas do sistema, enquanto ele está aberto.
    picker: Option<mpsc::Receiver<Option<PathBuf>>>,
    logo: Option<egui::TextureHandle>,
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
            picker: None,
            logo: load_logo(ctx),
        };
        if let Some(folder) = folder {
            app.open(ctx, &folder, false);
        }
        app
    }

    /// Abre a pasta, passando antes pelos avisos que ainda forem necessários.
    fn open(&mut self, ctx: &egui::Context, folder: &Path, critical_confirmed: bool) {
        self.error = None;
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
            self.screen = Screen::AgyMissing(folder);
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

        let mut env = HashMap::new();
        if let Some(path) = agy::child_path(&program) {
            env.insert("PATH".into(), path.to_string_lossy().into_owned());
        }
        let command = Command {
            program,
            args: agy::ARGS.iter().map(|arg| arg.to_string()).collect(),
            folder: folder.clone(),
            env,
        };
        match Terminal::spawn(command, ctx.clone()) {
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
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.1);
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(84.0)));
            }
            ui.heading(RichText::new("Em qual pasta você quer trabalhar?").size(24.0));
            ui.label("O Antigravity vai ler e alterar os arquivos da pasta escolhida.");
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
            Screen::Session(folder, terminal) => session(ui, folder, terminal),
            Screen::Home => panel.show(ui, |ui| self.home(ui)).inner,
            Screen::AgyMissing(folder) => panel.show(ui, |ui| agy_missing(ui, folder)).inner,
            Screen::RiskNotice(folder) => panel.show(ui, |ui| risk_notice(ui, folder)).inner,
            Screen::CriticalFolder(folder, reason) => {
                panel
                    .show(ui, |ui| critical_folder(ui, folder, reason))
                    .inner
            }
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
                self.screen = Screen::Home;
                ctx.send_viewport_cmd(ViewportCommand::Title(TITLE.into()));
            }
            None => {}
        }
    }
}

fn session(ui: &mut Ui, folder: &Path, terminal: &mut Terminal) -> Option<Action> {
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

fn agy_missing(ui: &mut Ui, folder: &Path) -> Option<Action> {
    notice(
        ui,
        "O Antigravity não está instalado",
        &[
            "Este programa abre o Antigravity CLI (agy), mas não o encontrei neste computador.",
            "Siga as instruções da página oficial para instalar e depois clique em “Já instalei”.",
        ],
        |ui| {
            if ui.add(primary("Abrir página de instalação")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(agy::INSTALL_URL));
            }
            if ui.button("Já instalei").clicked() {
                return Some(Action::Open(folder.to_path_buf()));
            }
            ui.button("Voltar").clicked().then_some(Action::Home)
        },
    )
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

fn notice(
    ui: &mut Ui,
    title: &str,
    paragraphs: &[&str],
    buttons: impl FnOnce(&mut Ui) -> Option<Action>,
) -> Option<Action> {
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

fn primary(text: &str) -> Button<'_> {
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
