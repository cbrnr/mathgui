; MathGUI's installer for Windows (Inno Setup 6), built by .github/workflows/binaries.yml:
;
;   iscc /DVersion=0.1.0 /DNumericVersion=0.1.0 /DBinary=path\to\mathgui.exe
;        /DOutput=MathGUI-0.1.0-windows-x86_64 packaging\windows\mathgui.iss
;
; It installs for the current user by default (to %LOCALAPPDATA%\Programs\MathGUI, without
; administrator rights), or for all users if chosen; adds a Start menu entry, a desktop
; shortcut and MathGUI to PATH if chosen; and opens worksheets (.mgw) with MathGUI. The
; uninstaller removes all of it and, if asked (No by default), MathGUI's settings and its
; copies of unsaved worksheets (%APPDATA%\mathgui).

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef NumericVersion
  #define NumericVersion "0.0.0"
#endif
#ifndef Binary
  #define Binary "..\..\target\release\mathgui.exe"
#endif
#ifndef Output
  #define Output "MathGUI-" + Version + "-windows-x86_64"
#endif

[Setup]
AppId={{10710FA8-4955-4EFE-ABCF-FB4BB45A8943}
AppName=MathGUI
AppVersion={#Version}
AppVerName=MathGUI {#Version}
AppPublisher=MathGUI developers
AppPublisherURL=https://github.com/cbrnr/mathgui
AppSupportURL=https://github.com/cbrnr/mathgui/issues
AppCopyright=© MathGUI developers
VersionInfoVersion={#NumericVersion}
DefaultDirName={autopf}\MathGUI
DisableProgramGroupPage=yes
DisableReadyPage=no
; Per user by default; the first page offers all users (which asks for administrator rights).
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\..\crates\mathgui\assets\mathgui.ico
UninstallDisplayIcon={app}\mathgui.exe
UninstallDisplayName=MathGUI
OutputDir=.
OutputBaseFilename={#Output}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
ChangesAssociations=yes
ChangesEnvironment=yes
CloseApplications=yes

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: addtopath; Description: "Add MathGUI to PATH to start it with ""mathgui"" in a terminal"; GroupDescription: "Terminal:"; Flags: unchecked

[Files]
Source: "{#Binary}"; DestDir: "{app}"; DestName: "mathgui.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\crates\mathgui-layout\assets\STIXTwo-OFL.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\MathGUI"; Filename: "{app}\mathgui.exe"
Name: "{autodesktop}\MathGUI"; Filename: "{app}\mathgui.exe"; Tasks: desktopicon

[Registry]
; The file type of worksheets, which MathGUI opens; HKA is the current user's classes or, for
; all users, the machine's.
Root: HKA; Subkey: "Software\Classes\MathGUI.Worksheet"; ValueType: string; ValueData: "MathGUI Worksheet"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\MathGUI.Worksheet\DefaultIcon"; ValueType: string; ValueData: "{app}\mathgui.exe,0"
Root: HKA; Subkey: "Software\Classes\MathGUI.Worksheet\shell\open\command"; ValueType: string; ValueData: """{app}\mathgui.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.mgw"; ValueType: string; ValueData: "MathGUI.Worksheet"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.mgw\OpenWithProgids"; ValueType: string; ValueName: "MathGUI.Worksheet"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
; MathGUI itself, with the type it supports.
Root: HKA; Subkey: "Software\Classes\Applications\mathgui.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "MathGUI"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\mathgui.exe\DefaultIcon"; ValueType: string; ValueData: "{app}\mathgui.exe,0"
Root: HKA; Subkey: "Software\Classes\Applications\mathgui.exe\shell\open\command"; ValueType: string; ValueData: """{app}\mathgui.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\mathgui.exe\SupportedTypes"; ValueType: string; ValueName: ".mgw"; ValueData: ""

[Code]
const
  SystemEnvironment = 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment';

{ PATH: the user's for a per-user install, the machine's for all users. }
function EnvironmentRoot: Integer;
begin
  if IsAdminInstallMode then
    Result := HKEY_LOCAL_MACHINE
  else
    Result := HKEY_CURRENT_USER;
end;

function EnvironmentKey: String;
begin
  if IsAdminInstallMode then
    Result := SystemEnvironment
  else
    Result := 'Environment';
end;

function ReadPath: String;
begin
  if not RegQueryStringValue(EnvironmentRoot, EnvironmentKey, 'Path', Result) then
    Result := '';
end;

procedure AddToPath(Dir: String);
var
  Paths: String;
begin
  Paths := ReadPath;
  if Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';') > 0 then
    Exit;
  if (Paths <> '') and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  RegWriteExpandStringValue(EnvironmentRoot, EnvironmentKey, 'Path', Paths + Dir);
end;

procedure RemoveFromPath(Dir: String);
var
  Paths, Padded: String;
  P: Integer;
begin
  Paths := ReadPath;
  Padded := ';' + Paths + ';';
  P := Pos(';' + Uppercase(Dir) + ';', Uppercase(Padded));
  if P = 0 then
    Exit;
  Delete(Padded, P, Length(Dir) + 1);
  { Without the semicolons added above. }
  Paths := Copy(Padded, 2, Length(Padded) - 2);
  RegWriteExpandStringValue(EnvironmentRoot, EnvironmentKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    AddToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  RemoveFromPath(ExpandConstant('{app}'));
  { Settings and copies stay unless the user asks; a silent uninstall keeps them. }
  if UninstallSilent then
    Exit;
  if MsgBox('Also remove MathGUI''s settings and its copies of unsaved worksheets?' + #13#10#13#10 +
            'They are kept otherwise, for a later install.',
            mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    DelTree(ExpandConstant('{userappdata}\mathgui'), True, True, True);
end;
