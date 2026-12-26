; Installateur .exe (Inno Setup). Compilé par construire.ps1, qui donne Version, Exe et Sortie.
#define Nom "Gipdada-Router"

[Setup]
AppId={{7B0E3C52-5B57-4C0B-9E0D-6C1E5B0F4A71}
AppName={#Nom}
AppVersion={#Version}
AppPublisher=Gipdada
VersionInfoVersion={#Version}
DefaultDirName={autopf}\{#Nom}
DisableProgramGroupPage=yes
DisableDirPage=auto
; Tout le PC par défaut ; la première question propose « pour moi uniquement ».
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog commandline
#ifdef ExeArm
; Un seul fichier pour x64 et ARM64 : les versions déjà installées prennent le premier .exe publié, il doit convenir à tous.
ArchitecturesAllowed=x64compatible or arm64
ArchitecturesInstallIn64BitMode=x64compatible or arm64
OutputBaseFilename={#Nom}-{#Version}-setup
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename={#Nom}-{#Version}-x64-setup
#endif
MinVersion=10.0.17763
OutputDir={#Sortie}
SetupIconFile=..\ressources\icone.ico
UninstallDisplayIcon={app}\{#Nom}.exe
WizardStyle=modern
WizardSmallImageFile=..\ressources\icone.png
WizardImageFile=..\ressources\exe-fond.png
; Fin d'installation : Windows relit les icônes, au cas où le logo a changé.
ChangesAssociations=yes
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "bureau"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
#ifdef ExeArm
Source: "{#ExeArm}"; DestDir: "{app}"; DestName: "{#Nom}.exe"; Flags: ignoreversion; Check: IsArm64
Source: "{#Exe}"; DestDir: "{app}"; DestName: "{#Nom}.exe"; Flags: ignoreversion; Check: not IsArm64
#else
Source: "{#Exe}"; DestDir: "{app}"; DestName: "{#Nom}.exe"; Flags: ignoreversion
#endif

[Icons]
Name: "{autoprograms}\{#Nom}"; Filename: "{app}\{#Nom}.exe"
Name: "{autodesktop}\{#Nom}"; Filename: "{app}\{#Nom}.exe"; Tasks: bureau

[Registry]
; Lu par l'app pour se mettre à jour par le même chemin.
Root: HKA; Subkey: "Software\Gipdada\Router"; ValueType: string; ValueName: "Installation"; ValueData: "exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Gipdada\Router"; ValueType: string; ValueName: "Dossier"; ValueData: "{app}"

[Run]
Filename: "{app}\{#Nom}.exe"; Description: "{cm:LaunchProgram,{#Nom}}"; Flags: nowait postinstall skipifsilent

; La désinstallation ne touche pas aux données (%LOCALAPPDATA%\ControleReseau) ni aux mots de passe.
