; The installer for Kraal, for Inno Setup 6.
; Build it with: pwsh tools/build-installer.ps1

; Never change this ID. Windows uses it to recognise an installed Kraal, so a
; new ID would install a second copy instead of updating the first.
#ifndef AppGuid
  #define AppGuid "FD5302BC-351D-4945-96F9-A56FB3E131F9"
#endif
; These can be changed from the command line, so that a test never touches a
; real installation.
#ifndef AppName
  #define AppName "Kraal"
#endif
#ifndef RunParameters
  #define RunParameters ""
#endif

#define Exe "..\target\release\kraal.exe"
#define AppVersion GetStringFileInfo(Exe, "ProductVersion")
#define Url "https://github.com/nixiso/kraal"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
AppId={{{#AppGuid}}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Nico Prinsloo
AppPublisherURL={#Url}
AppSupportURL={#Url}/issues
AppUpdatesURL={#Url}/releases
VersionInfoVersion={#AppVersion}
; For the current user only, so there is no administrator prompt.
PrivilegesRequired=lowest
; This is %LOCALAPPDATA%\Programs\Kraal.
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=..\assets\kraal.ico
UninstallDisplayIcon={app}\kraal.exe
WizardStyle=modern
OutputDir=..\target\installer
OutputBaseFilename=KraalSetup

[Files]
Source: "{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\kraal.exe"; Parameters: "{#RunParameters}"

; There is no "Start with Windows" option here on purpose. Kraal's own menu has it,
; and Windows Defender distrusts installers that set it. Uninstalling removes it.

[Run]
Filename: "{app}\kraal.exe"; Parameters: "{#RunParameters}"; Description: "Start Kraal"; Flags: nowait postinstall skipifsilent
; A silent update has no last page with a tick box.
Filename: "{app}\kraal.exe"; Parameters: "{#RunParameters}"; Flags: nowait skipifnotsilent; Check: WasRunning

[Code]
const
  WM_CLOSE = $0010;

var
  KraalWasRunning: Boolean;

function WasRunning: Boolean;
begin
  Result := KraalWasRunning;
end;

// Asks every running Kraal to exit, so that it saves its layout first.
// Returns False if one is still running after ten seconds.
function CloseKraal: Boolean;
var
  Window: HWND;
  Tries: Integer;
begin
  for Tries := 1 to 50 do
  begin
    Window := FindWindowByClassName('KraalController');
    if Window = 0 then
      Break;
    KraalWasRunning := True;
    PostMessage(Window, WM_CLOSE, 0, 0);
    Sleep(200);
  end;
  Result := FindWindowByClassName('KraalController') = 0;
  if KraalWasRunning then
    Sleep(300); // Windows needs a moment to let go of kraal.exe.
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if CloseKraal then
    Result := ''
  else
    Result := 'Kraal is still running. Exit it from its tray menu, then try again.';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  if not CloseKraal then
  begin
    SuppressibleMsgBox('Kraal is still running. Exit it from its tray menu, then uninstall again.',
      mbError, MB_OK, IDOK);
    Abort;
  end;
  // Leave the entry alone if it starts a copy of Kraal somewhere else.
  if RegQueryStringValue(HKCU, '{#RunKey}', '{#AppName}', Command) then
    if CompareText(Command, ExpandConstant('"{app}\kraal.exe"')) = 0 then
      RegDeleteValue(HKCU, '{#RunKey}', '{#AppName}');
end;
