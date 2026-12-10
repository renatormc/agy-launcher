//! Terminal embutido: executa um programa em um PTY e o desenha com o egui.

use crate::keys;
use alacritty_terminal::{
    event::{Event as TermEvent, EventListener, Notify, OnResize, WindowSize},
    event_loop::{EventLoop, Msg, Notifier},
    grid::{Dimensions, Scroll},
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionType},
    sync::FairMutex,
    term::{Config, Term, TermMode, cell::Flags, color::Colors},
    tty,
    vte::ansi::{Color, CursorShape, NamedColor, Rgb},
};
use eframe::egui::{
    self, Align2, Color32, Event, EventFilter, FontId, ImeEvent, MouseWheelUnit, Pos2, Rect, Sense,
    Stroke, TextFormat, Ui, Vec2, ViewportCommand, pos2, text::LayoutJob, vec2,
};
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::{Arc, mpsc},
};

const FONT_SIZE: f32 = 15.0;
pub const BACKGROUND: Color32 = Color32::from_rgb(0x16, 0x17, 0x1d);
const FOREGROUND: Color32 = Color32::from_rgb(0xe4, 0xe4, 0xea);
const SELECTION: Color32 = Color32::from_rgb(0x3a, 0x4a, 0x7a);
const ANSI: [u32; 16] = [
    0x2a2c37, 0xf07178, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc8cbd8, 0x666b85,
    0xff8b92, 0xb9f27c, 0xffc777, 0x9bb8ff, 0xd0b4ff, 0xa4e0ff, 0xffffff,
];

#[derive(Clone)]
struct Proxy {
    events: mpsc::Sender<TermEvent>,
    ctx: egui::Context,
}

impl EventListener for Proxy {
    fn send_event(&self, event: TermEvent) {
        let _ = self.events.send(event);
        self.ctx.request_repaint();
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Size {
    cols: usize,
    rows: usize,
    cell: Vec2,
}

impl Size {
    fn window(self) -> WindowSize {
        WindowSize {
            num_lines: self.rows as u16,
            num_cols: self.cols as u16,
            cell_width: self.cell.x.max(1.0) as u16,
            cell_height: self.cell.y.max(1.0) as u16,
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub folder: PathBuf,
    pub env: HashMap<String, String>,
}

pub struct Terminal {
    term: Arc<FairMutex<Term<Proxy>>>,
    notifier: Notifier,
    events: mpsc::Receiver<TermEvent>,
    size: Size,
    /// Sobra da rolagem que ainda não completou uma linha.
    scroll: f32,
    /// Texto em composição no método de entrada (acentos, emoji, CJK).
    preedit: String,
    exited: bool,
    success: bool,
}

impl Terminal {
    pub fn spawn(command: Command, ctx: egui::Context) -> io::Result<Self> {
        let mut env = command.env;
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        let mut program = command.program.to_string_lossy().into_owned();
        if cfg!(windows) {
            // O caminho vira parte da linha de comando e pode ter espaços.
            program = format!("\"{program}\"");
        }
        let options = tty::Options {
            shell: Some(tty::Shell::new(program, command.args)),
            working_directory: Some(command.folder),
            drain_on_exit: true,
            env,
            #[cfg(windows)]
            escape_args: true,
        };

        let size = Size {
            cols: 100,
            rows: 30,
            cell: vec2(9.0, 18.0),
        };
        let (sender, events) = mpsc::channel();
        let proxy = Proxy {
            events: sender,
            ctx,
        };
        let pty = tty::new(&options, size.window(), 0)?;
        let term = Term::new(Config::default(), &size, proxy.clone());
        let term = Arc::new(FairMutex::new(term));
        let event_loop = EventLoop::new(term.clone(), proxy, pty, options.drain_on_exit, false)?;
        let notifier = Notifier(event_loop.channel());
        event_loop.spawn();

        Ok(Self {
            term,
            notifier,
            events,
            size,
            scroll: 0.0,
            preedit: String::new(),
            exited: false,
            success: true,
        })
    }

    /// `Some(sucesso)` depois que o programa termina.
    pub fn exit_status(&self) -> Option<bool> {
        self.exited.then_some(self.success)
    }

    fn write(&self, bytes: impl Into<Vec<u8>>) {
        if !self.exited {
            self.notifier.notify(bytes.into());
        }
    }

    fn handle_term_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                TermEvent::PtyWrite(text) => self.write(text),
                TermEvent::ClipboardStore(_, text) => ctx.copy_text(text),
                TermEvent::ColorRequest(index, format) => {
                    let custom = self.term.lock().colors()[index];
                    let [r, g, b, _] = indexed(index).to_array();
                    self.write(format(custom.unwrap_or(Rgb { r, g, b })));
                }
                TermEvent::TextAreaSizeRequest(format) => {
                    self.write(format(self.size.window()));
                }
                TermEvent::ChildExit(status) => self.success = status.success(),
                TermEvent::Exit => self.exited = true,
                _ => {}
            }
        }
    }

    fn resize(&mut self, size: Size) {
        if size != self.size {
            self.size = size;
            self.term.lock().resize(size);
            self.notifier.on_resize(size.window());
        }
    }

    fn paste(&self, text: &str) {
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.term.lock().scroll_display(Scroll::Bottom);
        self.write(paste_bytes(text, bracketed));
    }

    fn selected_text(&self) -> Option<String> {
        self.term
            .lock()
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.handle_term_events(ui.ctx());

        let font = FontId::monospace(FONT_SIZE);
        let pixel = 1.0 / ui.ctx().pixels_per_point();
        let glyph = ui.fonts_mut(|f| vec2(f.glyph_width(&font, 'M'), f.row_height(&font)));
        // Células com número inteiro de pixels evitam frestas entre os blocos.
        let cell = vec2(
            (glyph.x / pixel).round().max(1.0) * pixel,
            (glyph.y / pixel).ceil().max(1.0) * pixel,
        );

        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let origin = rect.min;
        self.resize(Size {
            cols: ((rect.width() / cell.x) as usize).max(2),
            rows: ((rect.height() / cell.y) as usize).max(2),
            cell,
        });

        // O terminal fica sempre com o foco, inclusive de Tab, setas e Esc.
        let menu_open = response.context_menu_opened();
        if !menu_open {
            response.request_focus();
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });

        self.mouse(ui, &response, origin);
        if response.has_focus() {
            let events = ui.input(|i| i.events.clone());
            for event in events {
                self.input(ui.ctx(), event);
            }
        }

        response.context_menu(|ui| {
            let selected = self.selected_text();
            if ui
                .add_enabled(selected.is_some(), egui::Button::new("Copiar"))
                .clicked()
            {
                ui.ctx().copy_text(selected.unwrap_or_default());
                ui.close();
            }
            if ui.button("Colar").clicked() {
                response.request_focus();
                ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
                ui.close();
            }
        });

        self.paint(ui, rect, &font);
    }

    fn input(&mut self, ctx: &egui::Context, event: Event) {
        let typed = match event {
            Event::Text(text) => {
                let alt = ctx.input(|i| i.modifiers.alt);
                Some(if alt { format!("\x1b{text}") } else { text }.into_bytes())
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let app_cursor = self.term.lock().mode().contains(TermMode::APP_CURSOR);
                keys::encode(key, modifiers, app_cursor)
            }
            Event::Paste(text) => {
                self.paste(&text);
                None
            }
            // O agy lê a imagem da área de transferência ao receber Ctrl+V.
            Event::PasteImage(_) => Some(vec![0x16]),
            // Ctrl+C copia quando há seleção; senão, interrompe como em um terminal.
            Event::Copy => match self.selected_text() {
                Some(text) => {
                    ctx.copy_text(text);
                    self.term.lock().selection = None;
                    None
                }
                None => Some(vec![0x03]),
            },
            Event::Cut => Some(vec![0x18]),
            Event::Ime(ImeEvent::Preedit { text, .. }) => {
                self.preedit = text;
                None
            }
            Event::Ime(ImeEvent::Commit(text)) => {
                self.preedit.clear();
                Some(text.into_bytes())
            }
            _ => None,
        };
        if let Some(bytes) = typed {
            let mut term = self.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
            drop(term);
            self.write(bytes);
        }
    }

    /// Célula sob o ponteiro, em coordenadas da área visível.
    fn cell_at(&self, pos: Pos2, origin: Pos2) -> (usize, usize, Side) {
        let x = ((pos.x - origin.x) / self.size.cell.x).max(0.0);
        let y = ((pos.y - origin.y) / self.size.cell.y).max(0.0);
        let side = if x.fract() < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        (
            (x as usize).min(self.size.cols - 1),
            (y as usize).min(self.size.rows - 1),
            side,
        )
    }

    fn mouse(&mut self, ui: &Ui, response: &egui::Response, origin: Pos2) {
        let Some(pos) = response.interact_pointer_pos().or(response.hover_pos()) else {
            return;
        };
        let (col, row, side) = self.cell_at(pos, origin);
        let mode = *self.term.lock().mode();
        let modifiers = ui.input(|i| i.modifiers);
        // Shift permite selecionar texto mesmo quando o programa usa o mouse.
        let reports = mode.intersects(TermMode::MOUSE_MODE)
            && mode.contains(TermMode::SGR_MOUSE)
            && !modifiers.shift;
        let report = |terminal: &Self, button: u8, end: char| {
            terminal.write(format!("\x1b[<{button};{};{}{end}", col + 1, row + 1));
        };

        if response.hovered() {
            ui.ctx().set_cursor_icon(if reports {
                egui::CursorIcon::Default
            } else {
                egui::CursorIcon::Text
            });
            let mut lines = 0.0;
            ui.input(|i| {
                for event in &i.events {
                    if let Event::MouseWheel { unit, delta, .. } = event {
                        lines += match unit {
                            MouseWheelUnit::Line => delta.y * 3.0,
                            MouseWheelUnit::Page => delta.y * self.size.rows as f32,
                            MouseWheelUnit::Point => delta.y / self.size.cell.y,
                        };
                    }
                }
            });
            // Ctrl+rolagem é o zoom do egui.
            if !modifiers.ctrl {
                self.scroll += lines;
                let whole = self.scroll.trunc();
                self.scroll -= whole;
                let count = whole.abs() as usize;
                if count > 0 && reports {
                    let button = if whole > 0.0 { 64 } else { 65 };
                    // Programas com mouse rolam várias linhas por evento.
                    for _ in 0..count.div_ceil(3) {
                        report(self, button, 'M');
                    }
                } else if count > 0 && mode.contains(TermMode::ALT_SCREEN) {
                    if mode.contains(TermMode::ALTERNATE_SCROLL) {
                        let key = if whole > 0.0 {
                            egui::Key::ArrowUp
                        } else {
                            egui::Key::ArrowDown
                        };
                        let app_cursor = mode.contains(TermMode::APP_CURSOR);
                        let bytes = keys::encode(key, Default::default(), app_cursor);
                        self.write(bytes.unwrap_or_default().repeat(count));
                    }
                } else if count > 0 {
                    self.term.lock().scroll_display(Scroll::Delta(whole as i32));
                }
            }
        }

        let primary = egui::PointerButton::Primary;
        if reports {
            let (pressed, released, moved) = ui.input(|i| {
                (
                    i.pointer.primary_pressed() && response.hovered(),
                    i.pointer.primary_released(),
                    i.pointer.delta() != Vec2::ZERO,
                )
            });
            if pressed {
                report(self, 0, 'M');
            } else if released {
                report(self, 0, 'm');
            } else if moved
                && response.dragged_by(primary)
                && mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
            {
                report(self, 32, 'M');
            }
            return;
        }

        let mut term = self.term.lock();
        let offset = term.grid().display_offset() as i32;
        let point = Point::new(Line(row as i32 - offset), Column(col));
        let link = term.grid()[point]
            .hyperlink()
            .map(|link| link.uri().to_owned())
            .filter(|uri| is_web_link(uri));
        if let Some(uri) = link
            && response.hovered()
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if response.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(uri));
            }
        }
        if response.triple_clicked() {
            term.selection = Some(Selection::new(SelectionType::Lines, point, side));
        } else if response.double_clicked() {
            term.selection = Some(Selection::new(SelectionType::Semantic, point, side));
        } else if response.clicked() {
            term.selection = None;
        } else if response.drag_started_by(primary) {
            // O arraste só é reconhecido após alguns pixels; usa onde ele começou.
            let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            let (col, row, side) = self.cell_at(start, origin);
            let start = Point::new(Line(row as i32 - offset), Column(col));
            term.selection = Some(Selection::new(SelectionType::Simple, start, side));
        }
        if response.dragged_by(primary)
            && let Some(selection) = &mut term.selection
        {
            selection.update(point, side);
        }
    }

    fn paint(&self, ui: &Ui, rect: Rect, font: &FontId) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BACKGROUND);
        let cell = self.size.cell;
        let at = |line: i32, col: usize| rect.min + vec2(col as f32 * cell.x, line as f32 * cell.y);

        let term = self.term.lock();
        let content = term.renderable_content();
        let offset = content.display_offset as i32;
        let cursor = content.cursor;
        let cursor_pos = at(cursor.point.line.0 + offset, cursor.point.column.0);
        let block_cursor = cursor.shape == CursorShape::Block && !self.exited;

        for indexed in content.display_iter {
            let flags = indexed.flags;
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let point = indexed.point;
            let width = if flags.contains(Flags::WIDE_CHAR) {
                2.0
            } else {
                1.0
            };
            let min = at(point.line.0 + offset, point.column.0);
            let area = Rect::from_min_size(min, vec2(cell.x * width, cell.y));

            let mut fg = color(indexed.fg, content.colors);
            let mut bg = color(indexed.bg, content.colors);
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if flags.contains(Flags::DIM) {
                fg = fg.lerp_to_gamma(bg, 0.4);
            }
            if content.selection.is_some_and(|s| s.contains(point)) {
                bg = SELECTION;
            }
            if block_cursor && point == cursor.point {
                (fg, bg) = (BACKGROUND, FOREGROUND);
            }
            if bg != BACKGROUND {
                painter.rect_filled(area, 0.0, bg);
            }
            if flags.contains(Flags::HIDDEN) {
                continue;
            }
            if flags.intersects(Flags::ALL_UNDERLINES) {
                painter.hline(area.x_range(), area.bottom() - 1.5, Stroke::new(1.0, fg));
            }
            if flags.contains(Flags::STRIKEOUT) {
                painter.hline(area.x_range(), area.center().y, Stroke::new(1.0, fg));
            }
            if indexed.c == ' ' || indexed.c == '\t' {
                continue;
            }
            if let Some((blocks, count)) = block_element(indexed.c) {
                for part in &blocks[..count] {
                    let part = Rect::from_min_max(
                        area.lerp_inside(part.min.to_vec2()),
                        area.lerp_inside(part.max.to_vec2()),
                    );
                    painter.rect_filled(part, 0.0, fg);
                }
                continue;
            }

            let mut text = String::from(indexed.c);
            text.extend(indexed.zerowidth().into_iter().flatten());
            let format = TextFormat {
                font_id: font.clone(),
                color: fg,
                italics: flags.contains(Flags::ITALIC),
                ..Default::default()
            };
            let galley = painter.layout_job(LayoutJob::single_section(text, format));
            // A fonte não tem negrito; um segundo traço deslocado o simula.
            if flags.contains(Flags::BOLD) {
                painter.galley(min + vec2(0.5, 0.0), galley.clone(), fg);
            }
            painter.galley(min, galley, fg);
        }
        drop(term);

        let thin = match cursor.shape {
            _ if self.exited => None,
            CursorShape::Beam => Some(vec2(2.0, cell.y)),
            CursorShape::Underline => Some(vec2(cell.x, 2.0)),
            _ => None,
        };
        if let Some(size) = thin {
            let min = cursor_pos + vec2(0.0, cell.y - size.y);
            painter.rect_filled(Rect::from_min_size(min, size), 0.0, FOREGROUND);
        }
        if !self.preedit.is_empty() {
            let galley = painter.layout_no_wrap(self.preedit.clone(), font.clone(), FOREGROUND);
            let area = Align2::LEFT_TOP.anchor_size(cursor_pos, galley.size());
            painter.rect_filled(area, 0.0, SELECTION);
            painter.galley(cursor_pos, galley, FOREGROUND);
        }

        // Liga o método de entrada e posiciona a janela de sugestões no cursor.
        ui.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Terminal,
                rect,
                cursor_rect: Rect::from_min_size(cursor_pos, vec2(1.0, cell.y)),
                should_interrupt_composition: false,
            });
        });
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.notifier.0.send(Msg::Shutdown);
    }
}

/// Só endereços da web: outros esquemas poderiam abrir programas ou arquivos locais.
fn is_web_link(uri: &str) -> bool {
    let uri = uri.to_ascii_lowercase();
    uri.starts_with("https://") || uri.starts_with("http://")
}

fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    // Sem ESC o texto colado não consegue encerrar o modo de colagem.
    let text = text.replace("\r\n", "\n").replace('\x1b', "");
    if bracketed {
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.replace('\n', "\r").into_bytes()
    }
}

fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn color(color: Color, custom: &Colors) -> Color32 {
    let index = match color {
        Color::Spec(Rgb { r, g, b }) => return Color32::from_rgb(r, g, b),
        Color::Indexed(i) => i as usize,
        Color::Named(name) => name as usize,
    };
    match custom[index] {
        Some(Rgb { r, g, b }) => Color32::from_rgb(r, g, b),
        None => indexed(index),
    }
}

/// Paleta padrão: 16 cores ANSI, cubo 6x6x6, tons de cinza e cores nomeadas.
fn indexed(index: usize) -> Color32 {
    const DIM_BLACK: usize = NamedColor::DimBlack as usize;
    const DIM_WHITE: usize = NamedColor::DimWhite as usize;
    const BG: usize = NamedColor::Background as usize;
    match index {
        0..=15 => hex(ANSI[index]),
        16..=231 => {
            let i = index - 16;
            let level = |n: usize| if n == 0 { 0 } else { (55 + n * 40) as u8 };
            Color32::from_rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        232..=255 => Color32::from_gray((8 + (index - 232) * 10) as u8),
        BG => BACKGROUND,
        DIM_BLACK..=DIM_WHITE => hex(ANSI[index - DIM_BLACK]).lerp_to_gamma(BACKGROUND, 0.4),
        _ => FOREGROUND,
    }
}

/// Blocos (U+2580–U+259F) desenhados como retângulos, em frações da célula:
/// os glifos da fonte deixariam frestas em logotipos e barras.
fn block_element(c: char) -> Option<([Rect; 4], usize)> {
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let one = |rect| Some(([rect, Rect::ZERO, Rect::ZERO, Rect::ZERO], 1));
    let n = c as u32;
    match n {
        0x2580 => one(r(0.0, 0.0, 1.0, 0.5)),
        0x2581..=0x2588 => one(r(0.0, 1.0 - (n - 0x2580) as f32 / 8.0, 1.0, 1.0)),
        0x2589..=0x258F => one(r(0.0, 0.0, (0x2590 - n) as f32 / 8.0, 1.0)),
        0x2590 => one(r(0.5, 0.0, 1.0, 1.0)),
        0x2594 => one(r(0.0, 0.0, 1.0, 0.125)),
        0x2595 => one(r(0.875, 0.0, 1.0, 1.0)),
        0x2596..=0x259F => {
            // Bits: superior esquerdo 1, superior direito 2, inferior esquerdo 4 e direito 8.
            let mask = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14][(n - 0x2596) as usize];
            let quadrants = [
                r(0.0, 0.0, 0.5, 0.5),
                r(0.5, 0.0, 1.0, 0.5),
                r(0.0, 0.5, 0.5, 1.0),
                r(0.5, 0.5, 1.0, 1.0),
            ];
            let mut parts = [Rect::ZERO; 4];
            let mut count = 0;
            for (bit, quadrant) in quadrants.into_iter().enumerate() {
                if mask & (1 << bit) != 0 {
                    parts[count] = quadrant;
                    count += 1;
                }
            }
            Some((parts, count))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn run(program: &str, args: &[&str], folder: PathBuf) -> (Terminal, String) {
        let ctx = egui::Context::default();
        let command = Command {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            folder,
            env: HashMap::new(),
        };
        let mut terminal = Terminal::spawn(command, ctx.clone()).unwrap();
        let start = Instant::now();
        while terminal.exit_status().is_none() {
            assert!(start.elapsed() < Duration::from_secs(20), "não terminou");
            terminal.handle_term_events(&ctx);
            std::thread::sleep(Duration::from_millis(20));
        }
        let term = terminal.term.lock();
        let screen = term.bounds_to_string(
            Point::new(Line(0), Column(0)),
            Point::new(term.bottommost_line(), term.last_column()),
        );
        drop(term);
        (terminal, screen)
    }

    /// Executa um processo real em um PTY (ConPTY no Windows), em pasta com espaço e acento.
    #[test]
    fn runs_program_in_folder() {
        let folder = std::env::temp_dir().join(format!("agy teste ç {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (terminal, screen) = if cfg!(windows) {
            // O ConPTY entrega a saída com atraso: o processo precisa durar um pouco.
            let script = "cd&ping -n 3 127.0.0.1>nul";
            run("cmd.exe", &["/c", script], folder.clone())
        } else {
            run("/bin/sh", &["-c", "pwd"], folder.clone())
        };
        std::fs::remove_dir(&folder).ok();
        assert!(screen.contains("agy teste"), "{screen}");
        assert_eq!(terminal.exit_status(), Some(true));
    }

    #[test]
    fn reports_failure() {
        let (terminal, _) = if cfg!(windows) {
            run("cmd.exe", &["/c", "exit 3"], std::env::temp_dir())
        } else {
            run("/bin/sh", &["-c", "exit 3"], std::env::temp_dir())
        };
        assert_eq!(terminal.exit_status(), Some(false));
    }

    #[test]
    fn paste_cannot_escape_bracketed_mode() {
        assert_eq!(
            paste_bytes("a\r\nb\x1b[201~c", true),
            b"\x1b[200~a\nb[201~c\x1b[201~"
        );
        assert_eq!(paste_bytes("a\nb", false), b"a\rb");
    }

    #[test]
    fn only_web_links_open() {
        assert!(is_web_link("HTTPS://accounts.google.com/x"));
        assert!(!is_web_link("file:///etc/passwd"));
        assert!(!is_web_link("vscode://x"));
    }

    #[test]
    fn palette() {
        assert_eq!(indexed(16), Color32::BLACK);
        assert_eq!(indexed(231), Color32::WHITE);
        assert_eq!(indexed(NamedColor::Background as usize), BACKGROUND);
        assert_eq!(indexed(NamedColor::Foreground as usize), FOREGROUND);
    }
}
