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

[Icons]
Name: "{autoprograms}\FlowEC"; Filename: "{app}\FlowEC.exe"
Name: "{autodesktop}\FlowEC"; Filename: "{app}\FlowEC.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\FlowEC.exe"; Description: "立即启动 FlowEC"; Flags: nowait postinstall skipifsilent shellexec

[Code]
procedure StopRunningApp();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM FlowEC.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM traffic-monitor.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(400);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningApp();
  DeleteFile(ExpandConstant('{autodesktop}\TrafficMonitor-ECC.lnk'));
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
