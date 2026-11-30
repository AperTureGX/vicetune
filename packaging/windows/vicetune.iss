; ViceTune's Windows installer, built with Inno Setup 6 by the release
; workflow from the release binary:
;
;   iscc /DVersion=1.0.9 /DBinary=...\vicetune.exe /DOutputDir=dist ^
;        packaging\windows\vicetune.iss
;
; It needs no administrator rights: ViceTune goes to the user's own
; %LOCALAPPDATA%\Programs\ViceTune with a Start menu entry and a desktop
; shortcut. vicetune-installer.txt beside the program tells the in-app
; updater this is an installed copy: it updates by downloading the next
; vicetune-v<version>-x86_64-pc-windows-msvc-setup.exe and running it
; silently (/VERYSILENT), which closes ViceTune, replaces it and keeps the
; shortcuts the first install made.

#ifndef Version
  #error Version must be defined on the ISCC command line
#endif
#ifndef Binary
  #error Binary must be defined on the ISCC command line
#endif
#ifndef OutputDir
  #error OutputDir must be defined on the ISCC command line
#endif

#define AppName "ViceTune"
#define AppExeName "vicetune.exe"

[Setup]
; Never change: this is how Windows tells an update from a new program.
AppId={{3038F01B-0665-43E5-863D-BADAAB5B2C4E}
AppName={#AppName}
AppVersion={#Version}
AppVerName={#AppName} {#Version}
AppPublisher=AperTureGX
AppPublisherURL=https://github.com/AperTureGX/vicetune
AppSupportURL=https://github.com/AperTureGX/vicetune/issues
AppUpdatesURL=https://github.com/AperTureGX/vicetune/releases
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=vicetune-v{#Version}-x86_64-pc-windows-msvc-setup
SetupIconFile=spotifast.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
VersionInfoVersion={#Version}.0

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"

[Files]
Source: "{#Binary}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "vicetune-installer.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CloseInstalledViceTune;
var
  Locator, Services, Processes, Process, Path: Variant;
  Index: Integer;
  Exe: String;
begin
  Exe := ExpandConstant('{app}\{#AppExeName}');
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Services := Locator.ConnectServer('', 'root\CIMV2');
    Processes := Services.ExecQuery('SELECT * FROM Win32_Process WHERE Name = ''{#AppExeName}''');
    for Index := 0 to Processes.Count - 1 do begin
      Process := Processes.ItemIndex(Index);
      Path := Process.ExecutablePath;
      // A portable copy can have the same name. Never close it by name alone.
      if not VarIsNull(Path) then
        if CompareText(Path, Exe) = 0 then
          Log('Closing installed ViceTune: result ' + IntToStr(Process.Terminate(0)));
    end;
  except
    Log('Could not close installed ViceTune: ' + GetExceptionMessage);
  end;
end;

// CloseApplications covers Setup, not Uninstall. Check the installed file
// before removing anything, including the uninstaller needed to try again.
function InitializeUninstall: Boolean;
var
  Exe: String;
  Probe: TFileStream;
begin
  Result := False;
  Exe := ExpandConstant('{app}\{#AppExeName}');
  while FileExists(Exe) do begin
    try
      // Windows denies write access to a running executable.
      Probe := TFileStream.Create(Exe, fmOpenReadWrite or fmShareExclusive);
      Probe.Free;
      Result := True;
      Exit;
    except
      Log('Cannot open the installed executable for uninstall: ' + GetExceptionMessage);
    end;
    if UninstallSilent then
      Exit;
    case SuppressibleTaskDialogMsgBox('ViceTune cannot be removed yet.',
      'It is still running. Quit ViceTune and retry, or close it here to continue.',
      mbError, MB_YESNOCANCEL, ['Retry', 'Close ViceTune'], 0, IDCANCEL) of
      IDYES: ;
      IDNO: begin
        CloseInstalledViceTune;
        Sleep(200);
      end;
    else
      Exit;
    end;
  end;
  Result := True;
end;
