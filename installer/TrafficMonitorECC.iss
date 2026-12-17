; FlowEC Inno Setup 6 Installer Script
; Builds a single click-to-install Windows x64 setup executable.

#ifndef MyAppVersion
  #define MyAppVersion "0.3.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\FlowEC-windows-x86_64"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif
#ifndef OutputBaseFilename
  #define OutputBaseFilename "FlowEC-Setup-x64"
#endif

[Setup]
AppId={{8E5F2A71-4D2B-4B94-B91C-7F9A21C58E30}
AppName=FlowEC
AppVersion={#MyAppVersion}
AppVerName=FlowEC {#MyAppVersion}
AppPublisher=buglyz
AppPublisherURL=https://github.com/buglyz/FlowEC
AppSupportURL=https://github.com/buglyz/FlowEC/issues
DefaultDirName={autopf}\FlowEC
DefaultGroupName=FlowEC
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
SetupIconFile=..\assets\res\TrafficMonitor.ico
UninstallDisplayIcon={app}\FlowEC.exe
ChangesAssociations=yes
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
#ifdef UseZhCn
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
#else
Name: "english"; MessagesFile: "compiler:Default.isl"
#endif

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务:"

[InstallDelete]
Type: files; Name: "{app}\traffic-monitor.exe"
Type: filesandordirs; Name: "{app}\skins"
Type: filesandordirs; Name: "{app}\plugins"
Type: files; Name: "{autoprograms}\TrafficMonitor-ECC.lnk"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#ifdef PawnIoSetup
Source: "{#PawnIoSetup}"; DestDir: "{tmp}"; DestName: "PawnIO_setup.exe"; Flags: ignoreversion deleteafterinstall; Check: NeedsPawnIoInstall
#endif

[Icons]
Name: "{autoprograms}\FlowEC"; Filename: "{app}\FlowEC.exe"
Name: "{autodesktop}\FlowEC"; Filename: "{app}\FlowEC.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\FlowEC.exe"; Description: "立即启动 FlowEC"; Flags: nowait postinstall skipifsilent shellexec

[Code]
var
  PawnIoNeedsReboot: Boolean;

procedure StopRunningApp();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM FlowEC.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM traffic-monitor.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(400);
end;

function ParseMajorVersion(const VerStr: String): Integer;
var
  DotPos: Integer;
  MajorStr: String;
begin
  DotPos := Pos('.', VerStr);
  if DotPos > 1 then
    MajorStr := Copy(VerStr, 1, DotPos - 1)
  else
    MajorStr := VerStr;
  Result := StrToIntDef(Trim(MajorStr), 0);
end;

function IsPawnIo2Installed(): Boolean;
var
  MajorDWord: Cardinal;
  DisplayVer: String;
  ImagePath: String;
  WinDir: String;
  VerMS, VerLS: Cardinal;
begin
  Result := False;
  if not RegKeyExists(HKEY_LOCAL_MACHINE, 'SYSTEM\CurrentControlSet\Services\PawnIO') then
    Exit;

  if RegQueryDWordValue(HKEY_LOCAL_MACHINE, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO', 'VersionMajor', MajorDWord) then
  begin
    if MajorDWord >= 2 then
    begin
      Result := True;
      Exit;
    end;
  end;

  if RegQueryStringValue(HKEY_LOCAL_MACHINE, 'SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO', 'DisplayVersion', DisplayVer) then
  begin
    if ParseMajorVersion(DisplayVer) >= 2 then
    begin
      Result := True;
      Exit;
    end;
  end;

  if RegQueryStringValue(HKEY_LOCAL_MACHINE, 'SYSTEM\CurrentControlSet\Services\PawnIO', 'ImagePath', ImagePath) then
  begin
    WinDir := ExpandConstant('{win}');
    if CompareText(Copy(ImagePath, 1, 4), '\??\') = 0 then
      ImagePath := Copy(ImagePath, 5, Length(ImagePath))
    else if CompareText(Copy(ImagePath, 1, 12), '\SystemRoot\') = 0 then
      ImagePath := WinDir + Copy(ImagePath, 12, Length(ImagePath))
    else if CompareText(Copy(ImagePath, 1, 9), 'System32\') = 0 then
      ImagePath := WinDir + '\' + ImagePath;

    if FileExists(ImagePath) and GetVersionNumbers(ImagePath, VerMS, VerLS) then
    begin
      if (VerMS shr 16) >= 2 then
      begin
        Result := True;
        Exit;
      end;
    end;
  end;
end;

function NeedsPawnIoInstall(): Boolean;
begin
  Result := not IsPawnIo2Installed();
end;

procedure InstallPawnIoDriver();
var
  SetupPath: String;
  ResultCode: Integer;
  PrevStatus: String;
  InstalledOk: Boolean;
begin
  if IsPawnIo2Installed() then
    Exit;

  SetupPath := ExpandConstant('{tmp}\PawnIO_setup.exe');
  PrevStatus := '';
  if not WizardSilent then
    PrevStatus := WizardForm.StatusLabel.Caption;
  InstalledOk := False;
  ResultCode := -1;

  if FileExists(SetupPath) then
  begin
    if not WizardSilent then
    begin
      WizardForm.StatusLabel.Caption := '正在自动安装 PawnIO 2.x 驱动，请稍候...';
      WizardForm.StatusLabel.Refresh;
    end;
    if Exec(SetupPath, '-install -silent', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    begin
      if ResultCode = 3010 then
      begin
        InstalledOk := True;
        PawnIoNeedsReboot := True;
      end
      else if (ResultCode = 0) or IsPawnIo2Installed() then
        InstalledOk := True;
    end;
  end
  else
  begin
    if not WizardSilent then
    begin
      WizardForm.StatusLabel.Caption := '正在通过 winget 自动安装 PawnIO 2.x 驱动，请稍候...';
      WizardForm.StatusLabel.Refresh;
    end;
    if Exec('winget.exe', 'install --id namazso.PawnIO -e --silent --accept-package-agreements --accept-source-agreements', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    begin
      if ResultCode = 3010 then
      begin
        InstalledOk := True;
        PawnIoNeedsReboot := True;
      end
      else if (ResultCode = 0) or IsPawnIo2Installed() then
        InstalledOk := True;
    end;
  end;

  if not WizardSilent then
  begin
    WizardForm.StatusLabel.Caption := PrevStatus;
    WizardForm.StatusLabel.Refresh;
  end;

  if (not InstalledOk) and (not IsPawnIo2Installed()) and (not WizardSilent) then
  begin
    MsgBox(
      'FlowEC 已安装完成，但自动安装 PawnIO 2.x 驱动失败（退出码: ' + IntToStr(ResultCode) + '）。' + #13#10 +
      '风扇 EC 控制需要 PawnIO 2.x 驱动支持，请在管理员终端执行：' + #13#10 +
      'winget install namazso.PawnIO',
      mbInformation,
      MB_OK
    );
  end
  else if PawnIoNeedsReboot and (not WizardSilent) then
  begin
    MsgBox(
      'PawnIO 2.x 驱动已自动安装完成，需要重启计算机后生效。',
      mbInformation,
      MB_OK
    );
  end;
end;

function NeedRestart(): Boolean;
begin
  Result := PawnIoNeedsReboot;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningApp();
  DeleteFile(ExpandConstant('{autodesktop}\TrafficMonitor-ECC.lnk'));
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    InstallPawnIoDriver();
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    StopRunningApp();
    Exec(ExpandConstant('{sys}\schtasks.exe'), '/Delete /TN "\TrafficMonitorECC" /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;
