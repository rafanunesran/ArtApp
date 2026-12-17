; Instalador do ArtApp para Windows (Inno Setup 6). Gerado no CI (job `desktop` em
; .github/workflows/android.yml):  iscc /DAppVersion=<versão> /DSourceDir=<pasta com ArtApp.exe>
;
; Instala só para o usuário atual, em %LOCALAPPDATA%\Programs\ArtApp, sem pedir administrador.
; Assim a atualização interna (desktop_update.rs) consegue trocar o ArtApp.exe no lugar.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\ArtApp"
#endif
#ifndef OutputDir
  #define OutputDir "..\.."
#endif

[Setup]
; Não mude o AppId: é por ele que o Windows reconhece o ArtApp já instalado (instalar por cima e
; desinstalar).
AppId={{8CE04709-E811-4D21-A6D1-7434E7EADCBA}
AppName=ArtApp
AppVersion={#AppVersion}
AppVerName=ArtApp {#AppVersion}
AppPublisher=ArtApp
AppPublisherURL=https://rafanunesran.github.io/ArtApp/
AppSupportURL=https://github.com/rafanunesran/ArtApp/issues
AppUpdatesURL=https://github.com/rafanunesran/ArtApp/releases
DefaultDirName={localappdata}\Programs\ArtApp
DefaultGroupName=ArtApp
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName=ArtApp
UninstallDisplayIcon={app}\ArtApp.exe
CloseApplications=yes
RestartApplications=no
OutputDir={#OutputDir}
OutputBaseFilename=ArtApp-Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\ArtApp.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\ArtApp"; Filename: "{app}\ArtApp.exe"
Name: "{autodesktop}\ArtApp"; Filename: "{app}\ArtApp.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\ArtApp.exe"; Description: "{cm:LaunchProgram,ArtApp}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Restos da atualização interna (os desenhos ficam guardados em outra pasta e não são apagados).
Type: files; Name: "{app}\ArtApp.exe.old"
Type: filesandordirs; Name: "{app}\.artapp-atualizacao"
