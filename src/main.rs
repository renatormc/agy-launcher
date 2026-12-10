// Sem janela preta de console no Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agy;
mod app;
mod config;
#[cfg(not(windows))]
mod integrate;
mod keys;
mod safety;
mod term;

use eframe::egui;
use std::{path::PathBuf, process::ExitCode};

const ICON: &[u8] = include_bytes!("../assets/icon.png");

const HELP: &str = "\
Uso: agy-launcher [PASTA]

Sem PASTA, pergunta em qual pasta trabalhar.

  --install     (Linux) cria o ícone e o item no menu de contexto das pastas
  --uninstall   (Linux) remove o ícone, o item do menu e este programa
  --version     mostra a versão";

fn main() -> ExitCode {
    let arg = std::env::args_os().nth(1);
    let result = match arg.as_deref().and_then(|a| a.to_str()) {
        #[cfg(not(windows))]
        Some("--install") => integrate::install().map_err(|e| e.to_string()),
        #[cfg(not(windows))]
        Some("--uninstall") => integrate::uninstall().map_err(|e| e.to_string()),
        Some("--version") => {
            println!("agy-launcher {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        _ => run(arg.map(PathBuf::from)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("erro: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(folder: Option<PathBuf>) -> Result<(), String> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Antigravity")
        .with_app_id("agy-launcher")
        .with_inner_size([1000.0, 680.0])
        .with_min_inner_size([620.0, 420.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        "agy-launcher",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(&cc.egui_ctx, folder)))),
    );
    result.map_err(|error| {
        // Quem abriu pelo ícone não vê o terminal.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Antigravity Launcher")
            .set_description(format!(
                "Não foi possível abrir a janela. Atualize o driver de vídeo e tente de novo.\n\n{error}"
            ))
            .show();
        error.to_string()
    })
}
