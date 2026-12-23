; Builds Countlet-Setup.exe with Inno Setup 6. See installer/build.sh.
; For the current user only, so it needs no administrator rights.

#ifndef Version
  #error Give the version, as in installer/build.sh
#endif
#ifndef Exe
  #define Exe "..\target\release\countlet.exe"
#endif

[Setup]
AppId={{B7A6F0C4-6C0E-4E0B-9B53-2F5E0B8C7D11}
AppName=Countlet
AppCopyright=Copyright 2026 Rushil Dharwal
AppVersion={#Version}
AppVerName=Countlet
AppPublisher=Rushil Dharwal
AppPublisherURL=https://github.com/LaughingParrot/countlet
AppSupportURL=https://github.com/LaughingParrot/countlet/issues
AppUpdatesURL=https://github.com/LaughingParrot/countlet/releases
VersionInfoVersion={#Version}
VersionInfoDescription=Countlet Setup
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Countlet
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
OutputDir=..\dist
OutputBaseFilename=Countlet-Setup
SetupIconFile=..\crates\countlet\assets\countlet.ico
UninstallDisplayIcon={app}\Countlet.exe
UninstallDisplayName=Countlet
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes
; Countlet ends its own copies, and saves before it does.
CloseApplications=no
RestartApplications=no
#ifdef Signed
SignTool=countlet
SignedUninstaller=yes
#endif

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "Countlet.exe"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\LICENSE-GPL"; DestDir: "{app}"; DestName: "LICENSE-GPL.txt"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "..\PRIVACY.md"; DestDir: "{app}"; DestName: "PRIVACY.txt"; Flags: ignoreversion
Source: "..\crates\countlet\assets\countlet.png"; DestDir: "{app}"; DestName: "Countlet.png"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Countlet"; Filename: "{app}\Countlet.exe"; Comment: "Timer and stopwatch"

[Registry]
; Lets Countlet use the notification centre, and Windows tell it which button was chosen. Also in win/toast.rs.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\RushilDharwal.Countlet"; ValueType: string; ValueName: "DisplayName"; ValueData: "Countlet"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\RushilDharwal.Countlet"; ValueType: string; ValueName: "IconUri"; ValueData: "{app}\Countlet.png"
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\RushilDharwal.Countlet"; ValueType: string; ValueName: "CustomActivator"; ValueData: "{{6D2F1A54-93C7-4E0A-B1D8-5C7E2F90A3B6}"
Root: HKCU; Subkey: "Software\Classes\CLSID\{{6D2F1A54-93C7-4E0A-B1D8-5C7E2F90A3B6}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\CLSID\{{6D2F1A54-93C7-4E0A-B1D8-5C7E2F90A3B6}\LocalServer32"; ValueType: string; ValueData: """{app}\Countlet.exe"""

[Run]
; A copy from another folder may be open. It would keep this one from starting.
Filename: "{app}\Countlet.exe"; Parameters: "--quit"; Flags: runhidden; StatusMsg: "Finishing..."
Filename: "{app}\Countlet.exe"; Description: "Open Countlet"; Flags: postinstall nowait skipifsilent

[Code]
{ The exit code tells nothing useful: if a copy stays open, replacing the file fails with a clear message. }
procedure RunCountlet(Task: String);
var
  Code: Integer;
  Exe: String;
begin
  Exe := ExpandConstant('{app}\Countlet.exe');
  if FileExists(Exe) then
    Exec(Exe, Task, '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  RunCountlet('--quit');
  Result := '';
end;

{ Where Countlet itself keeps its files. }
function OwnFolder(Variable: String): String;
begin
  Result := GetEnv(Variable);
  if Result <> '' then
    Result := AddBackslash(Result) + 'Countlet';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Settings, Usage: String;
begin
  if Step = usUninstall then
    RunCountlet('--uninstall');
  if Step = usPostUninstall then
  begin
    Settings := OwnFolder('APPDATA');
    Usage := OwnFolder('LOCALAPPDATA');
    { Without a question, as in a silent uninstall, everything of the user stays. }
    if (DirExists(Settings) or DirExists(Usage)) and not UninstallSilent() then
      if MsgBox('Delete your Countlet settings, usage data and diagnostic log too?' + #13#10#13#10 +
                'Select No to keep them in case you install Countlet again.',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        if Settings <> '' then DelTree(Settings, True, True, True);
        if Usage <> '' then DelTree(Usage, True, True, True);
      end;
  end;
end;
