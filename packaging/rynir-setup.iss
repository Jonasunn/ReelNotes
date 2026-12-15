; ReelNotes installer for Windows (Inno Setup 6).
; Built by packaging\build-installer.ps1, which creates dist\ReelNotes-Setup.exe.
;
; Installing on many computers at once (e.g. a whole office), optionally with a shared folder:
;   ReelNotes-Setup.exe /SILENT /FOLDER="\\server\Videos"
; /FOLDER is optional (the older /MAPPA also works). Without it, each person picks a folder
; with "Folder..." inside the program.

#define AppName "ReelNotes"
#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\ReelNotes-Windows"
#endif

[Setup]
AppId={{6E0C8A51-3F2B-4B8E-9C47-52A1D7F0B3E4}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=ReelNotes
AppPublisherURL=https://github.com/Jonasunn/ReelNotes
AppSupportURL=https://github.com/Jonasunn/ReelNotes/issues
AppUpdatesURL=https://github.com/Jonasunn/ReelNotes/releases
DefaultDirName={autopf}\ReelNotes
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; No administrator rights needed: installs for the current user. IT can choose
; "for all users" in the dialog that appears.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=ReelNotes-Setup
SetupIconFile=rynir.ico
UninstallDisplayIcon={app}\rynir.ico
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
; Updates (run by ReelNotes itself with /VERYSILENT /CURRENTUSER or /ALLUSERS and /DIR) ask
; nothing: the same folder, install mode, shortcuts and Start menu entry as last time are
; reused, and the pages that would only repeat earlier answers are skipped.
UsePreviousAppDir=yes
UsePreviousTasks=yes
UsePreviousPrivileges=yes
DisableDirPage=auto
DisableReadyPage=yes
DisableWelcomePage=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"

[Files]
Source: "{#SourceDir}\ReelNotes.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\ffprobe.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LESTU-MIG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "rynir.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\ReelNotes.exe"; IconFilename: "{app}\rynir.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\ReelNotes.exe"; IconFilename: "{app}\rynir.ico"; Tasks: desktopicon

[Registry]
; Right-click menu on video files in Explorer ("Open with ReelNotes" / "Compress for Púls Media").
; ReelNotes adds these itself for the current user every time it starts (in the chosen
; language, also for the portable version). The installer only removes them on uninstall.
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.mp4\shell\ReelNotesPuls"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.mov\shell\ReelNotesPuls"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\ReelNotesClean"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\ReelNotesClean"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\ReelNotesClean"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\ReelNotesClean"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\ReelNotesClean"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\ReelNotesClean"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\ReelNotesOpen"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.bmp\shell\ReelNotesClean"; Flags: uninsdeletekey dontcreatekey
; "Open with > ReelNotes" (also written by ReelNotes itself at start-up); removed on uninstall.
Root: HKCU; Subkey: "Software\Classes\ReelNotes.Media"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\Applications\ReelNotes.exe"; Flags: uninsdeletekey dontcreatekey
; ReelNotes' own project files (.rnedit, .meditz = project with its files)
Root: HKCU; Subkey: "Software\Classes\ReelNotes.Project"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.rnedit"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.meditz"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.m4v\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.mpg\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.mpeg\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.mxf\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.mts\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.m2ts\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: none; ValueName: "ReelNotes.Media"; Flags: uninsdeletevalue dontcreatekey

[Run]
; Pings on the local network (UDP port 47811). When installed for all users (as administrator)
; the firewall rule is added here, so nobody gets a firewall question. Otherwise Windows asks
; once, the first time ReelNotes starts: allow it on private networks.
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""ReelNotes pings"""; Flags: runhidden; Check: IsAdminInstallMode
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""ReelNotes pings"" dir=in action=allow program=""{app}\ReelNotes.exe"" protocol=UDP localport=47811 profile=private,domain enable=yes"; Flags: runhidden; Check: IsAdminInstallMode
Filename: "{app}\ReelNotes.exe"; Description: "Open ReelNotes"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""ReelNotes pings"""; Flags: runhidden; Check: IsAdminInstallMode; RunOnceId: "DelFirewallRule"

[UninstallDelete]
Type: files; Name: "{app}\sameiginleg-mappa.txt"

[Code]
// No wizard page for the shared folder: it can only be given on the command line
// (/FOLDER="..." or /MAPPA="..."), which is handy for installing on many computers.
procedure CurStepChanged(CurStep: TSetupStep);
var
  Folder: String;
begin
  if CurStep = ssPostInstall then
  begin
    Folder := Trim(ExpandConstant('{param:FOLDER|}'));
    if Folder = '' then
      Folder := Trim(ExpandConstant('{param:MAPPA|}'));
    if Folder <> '' then
      SaveStringToFile(ExpandConstant('{app}\sameiginleg-mappa.txt'), Folder, False);
  end;
end;
