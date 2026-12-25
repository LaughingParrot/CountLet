; Builds CountLet-Setup.exe with Inno Setup 6. See installer/build.sh.
; For the current user only, so it needs no administrator rights.

#ifndef Version
  #error Give the version, as in installer/build.sh
#endif
#ifndef Exe
  #define Exe "..\target\release\countlet.exe"
#endif

[Setup]
AppId={{B7A6F0C4-6C0E-4E0B-9B53-2F5E0B8C7D11}
AppName=CountLet
AppCopyright=Copyright 2026 Rushil Dharwal
AppVersion={#Version}
AppVerName=CountLet
AppPublisher=Rushil Dharwal
AppPublisherURL=https://github.com/LaughingParrot/CountLet
AppSupportURL=https://github.com/LaughingParrot/CountLet/issues
AppUpdatesURL=https://github.com/LaughingParrot/CountLet/releases
VersionInfoVersion={#Version}
VersionInfoDescription=CountLet Setup
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\CountLet
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
OutputDir=..\dist
OutputBaseFilename=CountLet-Setup
SetupIconFile=..\crates\countlet\assets\countlet.ico
UninstallDisplayIcon={app}\CountLet.exe
UninstallDisplayName=CountLet
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes
; CountLet ends its own copies, and saves before it does.
CloseApplications=no
RestartApplications=no
#ifdef Signed
SignTool=countlet
SignedUninstaller=yes
#endif

[Messages]
; At the lower edge of every page.
BeveledLabel=Count what matters

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "CountLet.exe"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "..\PRIVACY.md"; DestDir: "{app}"; DestName: "PRIVACY.txt"; Flags: ignoreversion
Source: "..\crates\countlet\assets\countlet.png"; DestDir: "{app}"; DestName: "CountLet.png"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\CountLet"; Filename: "{app}\CountLet.exe"; Comment: "Count what matters"

[Registry]
; Lets CountLet use the notification centre, and Windows tell it which button was chosen. Also in win/toast.rs.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\RushilDharwal.CountLet"; ValueType: string; ValueName: "DisplayName"; ValueData: "CountLet"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\RushilDharwal.CountLet"; ValueType: string; ValueName: "IconUri"; ValueData: "{app}\CountLet.png"
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\RushilDharwal.CountLet"; ValueType: string; ValueName: "CustomActivator"; ValueData: "{{6D2F1A54-93C7-4E0A-B1D8-5C7E2F90A3B6}"
Root: HKCU; Subkey: "Software\Classes\CLSID\{{6D2F1A54-93C7-4E0A-B1D8-5C7E2F90A3B6}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\CLSID\{{6D2F1A54-93C7-4E0A-B1D8-5C7E2F90A3B6}\LocalServer32"; ValueType: string; ValueData: """{app}\CountLet.exe"""

[Run]
; A copy from another folder may be open. It would keep this one from starting.
Filename: "{app}\CountLet.exe"; Parameters: "--quit"; Flags: runhidden; StatusMsg: "Finishing..."
Filename: "{app}\CountLet.exe"; Description: "Open CountLet"; Flags: postinstall nowait skipifsilent

[Code]
{ The exit code tells nothing useful: if a copy stays open, replacing the file fails with a clear message. }
procedure RunCountLet(Task: String);
var
  Code: Integer;
  Exe: String;
begin
  Exe := ExpandConstant('{app}\CountLet.exe');
  if FileExists(Exe) then
    Exec(Exe, Task, '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  RunCountLet('--quit');
  Result := '';
end;

{ CountLet has started this update by itself, and ends for it. It opens again in any case, with the new version or the old one. }
procedure DeinitializeSetup();
var
  Code: Integer;
begin
  if ExpandConstant('{param:OPENAFTER|0}') <> '1' then
    Exit;
  try
    Exec(ExpandConstant('{app}\CountLet.exe'), '', '', SW_SHOWNORMAL, ewNoWait, Code);
  except
    Log('CountLet could not be opened again.');
  end;
end;

{ Where CountLet itself keeps its files. }
function OwnFolder(Variable: String): String;
begin
  Result := GetEnv(Variable);
  if Result <> '' then
    Result := AddBackslash(Result) + 'CountLet';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Settings, Usage: String;
begin
  if Step = usUninstall then
    RunCountLet('--uninstall');
  if Step = usPostUninstall then
  begin
    Settings := OwnFolder('APPDATA');
    Usage := OwnFolder('LOCALAPPDATA');
    { Without a question, as in a silent uninstall, everything of the user stays. }
    if (DirExists(Settings) or DirExists(Usage)) and not UninstallSilent() then
      if MsgBox('Delete your CountLet settings, usage data and diagnostic log too?' + #13#10#13#10 +
                'Select No to keep them in case you install CountLet again.',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        if Settings <> '' then DelTree(Settings, True, True, True);
        if Usage <> '' then DelTree(Usage, True, True, True);
      end;
  end;
end;
