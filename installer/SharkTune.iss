; Instalador de SharkTune para Windows (Inno Setup 6).
;
; Lo compila la integración continua (.github/workflows/build.yml) a partir de la carpeta
; con el ejecutable y sus licencias:
;   iscc /DAppVersion=0.1.0 /DSourceDir=<carpeta instalada> /DOutputDir=<salida> SharkTune.iss
;
; Se instala para el usuario (sin permisos de administrador), así las actualizaciones se
; instalan sin avisos de Windows.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\SharkTune"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
; Identificador fijo: con él, una versión nueva sustituye a la anterior. No cambia nunca.
AppId={{03AC1B9B-C538-403B-9B14-0D68B79C6184}
AppName=SharkTune
AppVersion={#AppVersion}
AppVerName=SharkTune {#AppVersion}
AppPublisher=KyoSumiVT
AppCopyright=Copyright (C) 2026 KyoSumiVT
AppPublisherURL=https://kyosharkcode.github.io/SharkTune/
AppSupportURL=https://github.com/KyoSharkCode/SharkTune/issues
AppUpdatesURL=https://kyosharkcode.github.io/SharkTune/
DefaultDirName={autopf}\SharkTune
; Every Shark app goes into the "SharkApps" folder of the Start menu.
DefaultGroupName=SharkApps
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutputDir}
OutputBaseFilename=SharkTune-{#AppVersion}-Setup
SetupIconFile=..\assets\icons\sharktune.ico
UninstallDisplayIcon={app}\SharkTune.exe
UninstallDisplayName=SharkTune
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=force

[Languages]
; Every language of the family that Inno Setup has: the dialog starts on the one of Windows.
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"

[CustomMessages]
es.Escritorio=Crear un acceso directo en el escritorio
en.Escritorio=Create a desktop shortcut
ja.Escritorio=デスクトップにショートカットを作成する
de.Escritorio=Verknüpfung auf dem Desktop erstellen
ko.Escritorio=바탕 화면에 바로 가기 만들기
es.Accesos=Accesos directos:
en.Accesos=Shortcuts:
ja.Accesos=ショートカット:
de.Accesos=Verknüpfungen:
ko.Accesos=바로 가기:
es.Abrir=Abrir SharkTune
en.Abrir=Open SharkTune
ja.Abrir=SharkTune を開く
de.Abrir=SharkTune öffnen
ko.Abrir=SharkTune 열기

[Tasks]
Name: "escritorio"; Description: "{cm:Escritorio}"; GroupDescription: "{cm:Accesos}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{group}\SharkTune"; Filename: "{app}\SharkTune.exe"; AppUserModelID: "KyoSumiVT.SharkTune"
Name: "{autodesktop}\SharkTune"; Filename: "{app}\SharkTune.exe"; AppUserModelID: "KyoSumiVT.SharkTune"; Tasks: escritorio

[Registry]
; «Abrir con SharkTune» para las pistas de audio (sin quitar el programa que ya las abre).
Root: HKA; Subkey: "Software\Classes\Applications\SharkTune.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "SharkTune"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\SharkTune.exe\shell\open\command"; ValueType: string; ValueData: """{app}\SharkTune.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\SharkTune.exe\SupportedTypes"; ValueType: string; ValueName: ".mp3"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\SharkTune.exe\SupportedTypes"; ValueType: string; ValueName: ".wav"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\SharkTune.exe\SupportedTypes"; ValueType: string; ValueName: ".flac"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\SharkTune.exe\SupportedTypes"; ValueType: string; ValueName: ".ogg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.mp3\OpenWithList\SharkTune.exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.wav\OpenWithList\SharkTune.exe"; Flags: uninsdeletekey

[Run]
Filename: "{app}\SharkTune.exe"; Description: "{cm:Abrir}"; Flags: nowait postinstall skipifsilent
