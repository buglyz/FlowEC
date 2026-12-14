; TrafficMonitor-ECC Inno Setup 6 Installer Script
; Builds a single click-to-install Windows x64 setup executable.

#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\traffic-monitor-ecc-windows-x86_64"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif
#ifndef OutputBaseFilename
  #define OutputBaseFilename "TrafficMonitor-ECC-Setup-x64"
#endif

[Setup]
AppId={{8E5F2A71-4D2B-4B94-B91C-7F9A21C58E30}
AppName=TrafficMonitor-ECC
AppVersion={#MyAppVersion}
AppVerName=TrafficMonitor-ECC {#MyAppVersion}
AppPublisher=buglyz
AppPublisherURL=https://github.com/buglyz/traffic-monitor-ecc
AppSupportURL=https://github.com/buglyz/traffic-monitor-ecc/issues
DefaultDirName={autopf}\TrafficMonitorECC
DefaultGroupName=TrafficMonitor-ECC
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
SetupIconFile=..\assets\res\TrafficMonitor.ico
UninstallDisplayIcon={app}\traffic-monitor.exe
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

[Dirs]
Name: "{app}\plugins"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\TrafficMonitor-ECC"; Filename: "{app}\traffic-monitor.exe"
Name: "{autodesktop}\TrafficMonitor-ECC"; Filename: "{app}\traffic-monitor.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\traffic-monitor.exe"; Description: "立即启动 TrafficMonitor-ECC"; Flags: nowait postinstall skipifsilent shellexec

[Code]
procedure StopRunningApp();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM traffic-monitor.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(400);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningApp();
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and (not WizardSilent) then
  begin
    if not RegKeyExists(HKEY_LOCAL_MACHINE, 'SYSTEM\CurrentControlSet\Services\PawnIO') then
    begin
      MsgBox(
        '安装已完成！检测到当前系统尚未安装 PawnIO 2.x 驱动，风扇 EC 控制需要 PawnIO 支持。' + #13#10 +
        '可在终端执行 winget install namazso.PawnIO 完成安装。',
        mbInformation,
        MB_OK
      );
    end;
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
