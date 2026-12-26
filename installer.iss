[Setup]
AppName=GlassNotes
AppVersion=1.0.0
DefaultDirName={autopf}\GlassNotes
PrivilegesRequired=lowest
OutputDir=output
OutputBaseFilename=GlassNotes-Setup
UninstallDisplayIcon={app}\glassnotes.exe

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"

[Files]
Source: "target\release\glassnotes.exe"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\GlassNotes"; Filename: "{app}\glassnotes.exe"
Name: "{autodesktop}\GlassNotes"; Filename: "{app}\glassnotes.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\glassnotes.exe"; Description: "Start GlassNotes"; Flags: nowait postinstall skipifsilent
