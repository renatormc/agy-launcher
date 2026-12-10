//! Ícones e menu de contexto, sempre apenas para o usuário atual (sem administrador).

#[cfg(not(windows))]
pub use linux::{install, uninstall};
#[cfg(windows)]
pub use windows::{install, uninstall};

#[cfg(any(windows, test))]
const MENU_LABEL: &str = "Abrir com Antigravity";

#[cfg(not(windows))]
mod linux {
    use std::{
        fs, io,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process::{Command, Stdio},
    };

    fn data_dir() -> io::Result<PathBuf> {
        dirs::data_dir().ok_or_else(|| io::Error::other("pasta pessoal não encontrada"))
    }

    struct File {
        path: PathBuf,
        content: Vec<u8>,
        executable: bool,
    }

    fn files(exe: &str) -> io::Result<Vec<File>> {
        let data = data_dir()?;
        let exec = desktop_quote(exe);
        let launcher = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Antigravity Launcher\n\
             Comment=Escolha uma pasta e converse com o Antigravity\n\
             Exec={exec}\n\
             Icon=agy-launcher\n\
             Terminal=false\n\
             Categories=Development;\n\
             StartupWMClass=agy-launcher\n"
        );
        let file = |path: PathBuf, content: String, executable| File {
            path,
            content: content.into_bytes(),
            executable,
        };
        let mut files = vec![
            File {
                path: data.join("icons/hicolor/256x256/apps/agy-launcher.png"),
                content: crate::ICON.to_vec(),
                executable: false,
            },
            file(
                data.join("applications/agy-launcher.desktop"),
                launcher.clone(),
                true,
            ),
            // Dolphin (KDE)
            file(
                data.join("kio/servicemenus/agy-launcher.desktop"),
                format!(
                    "[Desktop Entry]\n\
                     Type=Service\n\
                     MimeType=inode/directory;\n\
                     Actions=abrir;\n\
                     X-KDE-Priority=TopLevel\n\n\
                     [Desktop Action abrir]\n\
                     Name=Abrir com Antigravity\n\
                     Icon=agy-launcher\n\
                     Exec={exec} %f\n"
                ),
                true,
            ),
            // Arquivos do GNOME: aparece em "Scripts". Sem seleção, usa a pasta atual.
            file(
                data.join("nautilus/scripts/Abrir com Antigravity"),
                format!(
                    "#!/bin/sh\n\
                     pasta=\"${{1:-$PWD}}\"\n\
                     [ -d \"$pasta\" ] || pasta=\"$PWD\"\n\
                     exec {} \"$pasta\"\n",
                    shell_quote(exe)
                ),
                true,
            ),
        ];
        // Nemo (Linux Mint): uma ação para a pasta clicada e outra para o fundo da janela.
        for (name, selection, extensions, target) in [
            ("pasta", "s", "dir;", "%F"),
            ("fundo", "none", "any;", "%P"),
        ] {
            files.push(file(
                data.join(format!("nemo/actions/agy-launcher-{name}.nemo_action")),
                format!(
                    "[Nemo Action]\n\
                     Active=true\n\
                     Name=Abrir com Antigravity\n\
                     Comment=Conversar com o Antigravity nesta pasta\n\
                     Exec={exec} {target}\n\
                     Icon-Name=agy-launcher\n\
                     Selection={selection}\n\
                     Extensions={extensions}\n\
                     Quote=double\n"
                ),
                false,
            ));
        }
        if let Some(desktop) = dirs::desktop_dir().filter(|d| d.is_dir()) {
            files.push(file(desktop.join("agy-launcher.desktop"), launcher, true));
        }
        Ok(files)
    }

    pub fn install() -> io::Result<()> {
        let exe = std::env::current_exe()?;
        let exe = exe
            .to_str()
            .ok_or_else(|| io::Error::other("caminho do programa inválido"))?;
        for file in files(exe)? {
            write(&file)?;
        }
        refresh();
        Ok(())
    }

    fn write(file: &File) -> io::Result<()> {
        if let Some(dir) = file.path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&file.path, &file.content)?;
        let mode = if file.executable { 0o755 } else { 0o644 };
        fs::set_permissions(&file.path, fs::Permissions::from_mode(mode))
    }

    pub fn uninstall() -> io::Result<()> {
        let exe = std::env::current_exe()?;
        for file in files("")? {
            remove(&file.path)?;
        }
        if let Some(dir) = crate::config::dir() {
            remove(&dir.join("config.json"))?;
            let _ = fs::remove_dir(dir);
        }
        refresh();
        remove(&exe)
    }

    fn remove(path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Avisa a área de trabalho das mudanças. São passos opcionais: nem todo
    /// sistema tem estes programas.
    fn refresh() {
        let run = |program: &str, args: &[&str]| {
            let _ = Command::new(program)
                .args(args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        };
        run("kbuildsycoca6", &[]);
        // O GNOME só abre ícones da área de trabalho marcados como confiáveis.
        if let Some(icon) = dirs::desktop_dir()
            .map(|d| d.join("agy-launcher.desktop"))
            .filter(|f| f.exists())
        {
            let icon = icon.to_string_lossy();
            run("gio", &["set", &icon, "metadata::trusted", "true"]);
        }
    }

    /// Aspas no formato da especificação Desktop Entry.
    fn desktop_quote(text: &str) -> String {
        let mut out = String::from("\"");
        for c in text.chars() {
            match c {
                // Escapado duas vezes: pela regra do Exec e pela de textos do arquivo.
                '\\' => out.push_str("\\\\\\\\"),
                '"' | '`' | '$' => {
                    out.push_str("\\\\");
                    out.push(c);
                }
                '%' => out.push_str("%%"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    fn shell_quote(text: &str) -> String {
        format!("'{}'", text.replace('\'', r"'\''"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn quoting() {
            assert_eq!(desktop_quote("/a b/x"), "\"/a b/x\"");
            assert_eq!(desktop_quote("/a$%"), "\"/a\\\\$%%\"");
            assert_eq!(shell_quote("/d'a"), r"'/d'\''a'");
        }

        #[test]
        fn menus_use_label() {
            let files = files("/opt/x").unwrap();
            let menus = files
                .iter()
                .filter(|f| {
                    f.path.to_string_lossy().contains(super::super::MENU_LABEL)
                        || String::from_utf8_lossy(&f.content).contains(super::super::MENU_LABEL)
                })
                .count();
            assert_eq!(menus, 4);
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::MENU_LABEL;
    use std::{io, os::windows::process::CommandExt, path::Path, process::Command};
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\agy-launcher";
    /// Clique em uma pasta, no fundo da janela de uma pasta e em um disco.
    const MENU_KEYS: [&str; 3] = [
        r"Software\Classes\Directory\shell\agy-launcher",
        r"Software\Classes\Directory\Background\shell\agy-launcher",
        r"Software\Classes\Drive\shell\agy-launcher",
    ];

    const CREATE_SHORTCUTS: &str = "\
        $ErrorActionPreference = 'Stop'; \
        $shell = New-Object -ComObject WScript.Shell; \
        foreach ($place in 'Desktop', 'Programs') { \
            $dir = [Environment]::GetFolderPath($place); \
            $link = $shell.CreateShortcut((Join-Path $dir 'Antigravity Launcher.lnk')); \
            $link.TargetPath = $env:AGY_LAUNCHER_EXE; \
            $link.Save() \
        }";
    const REMOVE_SHORTCUTS: &str = "\
        foreach ($place in 'Desktop', 'Programs') { \
            $dir = [Environment]::GetFolderPath($place); \
            Remove-Item (Join-Path $dir 'Antigravity Launcher.lnk') -ErrorAction SilentlyContinue \
        }; exit 0";

    pub fn install() -> io::Result<()> {
        let exe = std::env::current_exe()?;
        let path = exe.to_string_lossy();
        let user = RegKey::predef(HKEY_CURRENT_USER);
        for key in MENU_KEYS {
            let (menu, _) = user.create_subkey(key)?;
            menu.set_value("", &MENU_LABEL)?;
            menu.set_value("Icon", &format!("\"{path}\""))?;
            let (command, _) = menu.create_subkey("command")?;
            // O "\." evita que a barra final de "C:\" escape as aspas.
            command.set_value("", &format!("\"{path}\" \"%V\\.\""))?;
        }
        let (entry, _) = user.create_subkey(UNINSTALL_KEY)?;
        entry.set_value("DisplayName", &"Antigravity Launcher")?;
        entry.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
        entry.set_value("DisplayIcon", &format!("\"{path}\""))?;
        entry.set_value("UninstallString", &format!("\"{path}\" --uninstall"))?;
        entry.set_value("NoModify", &1u32)?;
        entry.set_value("NoRepair", &1u32)?;
        powershell(CREATE_SHORTCUTS, &exe)
    }

    pub fn uninstall() -> io::Result<()> {
        let exe = std::env::current_exe()?;
        let user = RegKey::predef(HKEY_CURRENT_USER);
        for key in MENU_KEYS.into_iter().chain([UNINSTALL_KEY]) {
            match user.delete_subkey_all(key) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        powershell(REMOVE_SHORTCUTS, &exe)?;
        if let Some(dir) = crate::config::dir() {
            let _ = std::fs::remove_file(dir.join("config.json"));
            let _ = std::fs::remove_dir(dir);
        }
        // Um programa em execução não pode se apagar: um processo à parte espera e remove.
        // A pasta só é removida se tiver ficado vazia.
        let script = "Start-Sleep 2; Remove-Item -LiteralPath $env:AGY_LAUNCHER_EXE -Force; \
            $dir = Split-Path $env:AGY_LAUNCHER_EXE; \
            if (-not (Get-ChildItem -LiteralPath $dir -Force)) { Remove-Item -LiteralPath $dir }";
        command(script, &exe).spawn().map(|_| ())
    }

    fn command(script: &str, exe: &Path) -> Command {
        let mut command = Command::new("powershell.exe");
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("AGY_LAUNCHER_EXE", exe)
            .current_dir(std::env::temp_dir())
            .creation_flags(CREATE_NO_WINDOW);
        command
    }

    fn powershell(script: &str, exe: &Path) -> io::Result<()> {
        let status = command(script, exe).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("falha ao atualizar os atalhos"))
        }
    }
}
