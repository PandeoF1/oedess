; Installer for the current user: no administrator rights, nothing outside of the user's folders.
;   iscc /DVersion=0.1.0 installer\oedess.iss
#ifndef Version
  #error Give the version: iscc /DVersion=x.y.z
#endif
#ifndef Exe
  #define Exe "..\target\release\oedess.exe"
#endif

[Setup]
AppId={{8C0B4E0E-6F0A-4C1B-9C55-0EDE55A11001}
AppName=oedess
AppVersion={#Version}
AppVerName=oedess {#Version}
AppPublisher=oedess
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\oedess
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 11, and the servers of the same generation.
MinVersion=10.0.22000
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableReadyPage=yes
; We ask the running copy to leave ourselves, so that it puts the taskbar back.
CloseApplications=no
SetupIconFile=..\assets\oedess.ico
UninstallDisplayIcon={app}\oedess.exe
UninstallDisplayName=oedess
WizardStyle=modern dynamic
WizardSmallImageFile=..\assets\logo.png
WizardImageFile=
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\installer
OutputBaseFilename=oedess-{#Version}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[CustomMessages]
en.Autostart=Start oedess with Windows
fr.Autostart=Lancer oedess au démarrage de Windows
en.StillRunning=oedess is still running. Quit it from its menu, close its terminals and folders, then try again.
fr.StillRunning=oedess est encore ouvert. Quittez-le depuis son menu, fermez ses terminaux et ses dossiers, puis réessayez.

[Tasks]
Name: "autostart"; Description: "{cm:Autostart}"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "oedess.exe"; Flags: ignoreversion
Source: "..\config.example.toml"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\oedess"; Filename: "{app}\oedess.exe"

[Registry]
; The same value as the switch in the settings, which can therefore undo it. Removed with the program either way.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "oedess"; ValueData: """{app}\oedess.exe"""; Tasks: autostart
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "oedess"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\oedess.exe"; Description: "{cm:LaunchProgram,oedess}"; Flags: nowait postinstall skipifsilent
; A silent update puts back what it had to stop.
Filename: "{app}\oedess.exe"; Flags: nowait; Check: SilentUpdate

[UninstallDelete]
Type: files; Name: "{app}\oedess-old*.exe"
Type: files; Name: "{localappdata}\oedess\windows.txt"
Type: files; Name: "{localappdata}\oedess\oedess.log"
Type: files; Name: "{localappdata}\oedess\microsoft.key"
Type: filesandordirs; Name: "{localappdata}\oedess\update"
Type: dirifempty; Name: "{localappdata}\oedess"

[Code]
var
  WasRunning: Boolean;

{ Asks the running copy to quit and waits until it has. True if none is left. }
function Leave(Exe: String): Boolean;
var
  Code, I: Integer;
begin
  if CheckForMutexes('Local\oedess') and FileExists(Exe) then
    Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 50 do begin
    if not CheckForMutexes('Local\oedess') then Break;
    Sleep(200);
  end;
  Result := not CheckForMutexes('Local\oedess');
  { The guard goes shortly after, once the taskbar is back. }
  if Result and FileExists(Exe) then Sleep(500);
end;

{ A terminal may be busy: its windows stay, with the program they were opened with. The next start of oedess removes it. }
procedure SetAside;
var
  I: Integer;
begin
  if CheckForMutexes('Local\oedess-suite') then
    for I := 1 to 20 do
      if RenameFile(ExpandConstant('{app}\oedess.exe'), ExpandConstant('{app}\oedess-old') + IntToStr(I) + '.exe') then
        Exit;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  WasRunning := CheckForMutexes('Local\oedess');
  ExtractTemporaryFile('oedess.exe');
  { The copy in the installer does the asking: the one that runs may be elsewhere, or older. }
  if Leave(ExpandConstant('{tmp}\oedess.exe')) then
  begin
    Result := '';
    SetAside;
  end else
    Result := CustomMessage('StillRunning');
end;

function SilentUpdate: Boolean;
begin
  Result := WasRunning and WizardSilent;
end;

{ The reader of the temperature is not in the user's folders: Windows asks before it goes. }
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Code: Integer;
begin
  if (Step = usUninstall) and FileExists(ExpandConstant('{commonpf}\oedess\oedess-temperature.exe')) then
    ShellExec('runas', ExpandConstant('{app}\oedess.exe'), '--heat-off', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function InitializeUninstall: Boolean;
begin
  { The windows of the terminal are for the user to close. }
  Result := not CheckForMutexes('Local\oedess-suite');
  if Result then
    Result := Leave(ExpandConstant('{app}\oedess.exe'));
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillRunning'), mbError, MB_OK, IDOK);
end;
