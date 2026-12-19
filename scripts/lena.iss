[Setup]
AppId=SpectateHaZe.Lena
AppName=Lena
AppVersion={#Version}
AppPublisher=SpectateHaZe
AppPublisherURL=https://github.com/SpectateHaZe/lena
DefaultDirName={localappdata}\Programs\Lena
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=no
WizardStyle=modern
SetupIconFile=..\assets\lena.ico
UninstallDisplayIcon={app}\lena.exe
OutputDir=..\dist
OutputBaseFilename=Setup-Lena-v{#Version}-x64
Compression=lzma2/fast
SolidCompression=yes
CloseApplications=no
RestartApplications=no

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts"

[Files]
Source: "..\dist\lena.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\tools\ffmpeg.exe"; DestDir: "{app}\tools"; Flags: ignoreversion
Source: "..\tools\ffprobe.exe"; DestDir: "{app}\tools"; Flags: ignoreversion
Source: "..\tools\ffplay.exe"; DestDir: "{app}\tools"; Flags: ignoreversion
Source: "{#FFLicense}"; DestDir: "{app}\tools"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Lena"; Filename: "{app}\lena.exe"
Name: "{userdesktop}\Lena"; Filename: "{app}\lena.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\lena.exe"; Description: "Open Lena"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\lena.exe.old"
Type: files; Name: "{app}\lena.exe.new"

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

function Running: Boolean;
var
  Lock: String;
  Stream: TFileStream;
begin
  Result := False;
  Lock := ExpandConstant('{localappdata}\Lena\instance.lock');
  if FileExists(Lock) then begin
    try
      Stream := TFileStream.Create(Lock, fmOpenRead or fmShareDenyNone);
      Stream.Free;
    except
      Result := True;
    end;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if Running then
    Result := 'Right-click Lena in the system tray and choose Quit Lena, then retry setup.';
end;

function StartupCommand: String;
begin
  Result := ExpandConstant('"{app}\lena.exe" --background');
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if (Step = ssPostInstall) and RegValueExists(HKCU, RunKey, 'Lena') then
    RegWriteStringValue(HKCU, RunKey, 'Lena', StartupCommand);
end;

function InitializeUninstall: Boolean;
begin
  Result := not Running;
  if not Result then
    SuppressibleMsgBox('Quit Lena from the system tray before uninstalling.', mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command: String;
begin
  if (Step = usUninstall) and RegQueryStringValue(HKCU, RunKey, 'Lena', Command) then
    if CompareText(Command, StartupCommand) = 0 then
      RegDeleteValue(HKCU, RunKey, 'Lena');
end;
