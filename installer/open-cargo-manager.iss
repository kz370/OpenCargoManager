#define AppId "org.opencargomanager.app"
#define AppName "OpenCargoManager"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\release\ocm.exe"
#endif
#ifndef LibDir
  #define LibDir "..\release"
#endif
#ifndef OutputDir
  #define OutputDir "..\release"
#endif

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=OpenCargoManager contributors
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableDirPage=no
UsePreviousAppDir=yes
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=commandline
AllowNoIcons=yes
DisableProgramGroupPage=no
OutputDir={#OutputDir}
OutputBaseFilename=OpenCargoManager-{#AppVersion}-setup
UninstallDisplayIcon={app}\ocm.exe
SetupIconFile=setup.ico
Compression=lzma
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
CloseApplications=force
CloseApplicationsFilter=*.exe|*.dll
RestartApplications=yes

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#LibDir}\ocmc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#LibDir}\*.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\ocm.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\ocm.exe"; WorkingDir: "{app}"; Tasks: desktopicon
Name: "{autoprograms}\{#AppName} CLI"; Filename: "{app}\ocmc.exe"; IconFilename: "{app}\ocmc.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\ocm.exe"; Description: "Launch {#AppName}"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent runasoriginaluser
