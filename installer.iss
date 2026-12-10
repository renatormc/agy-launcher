; Instalador do Windows (Inno Setup 6). Compile com:
;   ISCC /DAppVersion=0.1.0 installer.iss
; Instala só para o usuário atual, sem pedir administrador.

#ifndef AppVersion
  #error Informe a versão com /DAppVersion=x.y.z
#endif
#ifndef Exe
  #define Exe "target\release\agy-launcher.exe"
#endif

#define AppName "Antigravity Launcher"
#define Menu "Abrir com Antigravity"

[Setup]
; Nunca mude o AppId: é ele que faz uma versão nova atualizar a antiga.
AppId={{6B0E6C1B-7C55-4E0B-9C1D-2B6E0B7F4A53}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=renatormc
AppPublisherURL=https://github.com/renatormc/agy-launcher
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\agy-launcher
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Primeira versão do Windows com o terminal usado pelo programa (ConPTY).
MinVersion=10.0.17763
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
WizardStyle=modern
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\agy-launcher.exe
OutputDir=dist
OutputBaseFilename=agy-launcher-setup
SolidCompression=yes

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktop"; Description: "Criar um ícone na área de trabalho"
Name: "menu"; Description: "Adicionar ""{#Menu}"" ao clicar com o botão direito em uma pasta"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "agy-launcher.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\agy-launcher.exe"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\agy-launcher.exe"; Tasks: desktop

; Clique em uma pasta, no fundo da janela de uma pasta e em um disco.
; O "\." depois de %V evita que a barra final de "C:\" escape as aspas.
[Registry]
Root: HKCU; Subkey: "Software\Classes\Directory\shell\agy-launcher"; ValueType: string; ValueData: "{#Menu}"; Flags: uninsdeletekey; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\agy-launcher"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\agy-launcher.exe"; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\agy-launcher\command"; ValueType: string; ValueData: """{app}\agy-launcher.exe"" ""%V\."""; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\agy-launcher"; ValueType: string; ValueData: "{#Menu}"; Flags: uninsdeletekey; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\agy-launcher"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\agy-launcher.exe"; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\agy-launcher\command"; ValueType: string; ValueData: """{app}\agy-launcher.exe"" ""%V\."""; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\agy-launcher"; ValueType: string; ValueData: "{#Menu}"; Flags: uninsdeletekey; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\agy-launcher"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\agy-launcher.exe"; Tasks: menu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\agy-launcher\command"; ValueType: string; ValueData: """{app}\agy-launcher.exe"" ""%V\."""; Tasks: menu

[Run]
Filename: "{app}\agy-launcher.exe"; Description: "Abrir o {#AppName} agora"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{userappdata}\agy-launcher\config.json"
Type: dirifempty; Name: "{userappdata}\agy-launcher"
