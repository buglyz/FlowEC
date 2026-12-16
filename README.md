<p align="center">
  <img src="docs/images/logo.png" alt="TrafficMonitor-ECC Logo" width="108" />
</p>

<h1 align="center">TrafficMonitor-ECC</h1>

面向神舟 **QNLXS / NL5** 平台，将 [buglyz/ecc](https://github.com/buglyz/ecc) 使用纯 Rust 完整重写并深度嵌入 [buglyz/traffic-monitor-rs](https://github.com/buglyz/traffic-monitor-rs) 的一体化系统监控与 EC 风扇控制工具。

> 下载最新版：[Releases](https://github.com/buglyz/traffic-monitor-ecc/releases/latest)

## 界面预览

### 任务栏控制栏

支持在任务栏直接查看网速、CPU/内存、CPU/GPU 温度与风扇占空比 / 转速，悬停即可查看当前模式与双风扇转速：

![任务栏控制栏](docs/images/taskbar-bar.png)

### 现代级联右键菜单

全新自绘 **Warm Paper & Terracotta（暖纸赤陶）** 风格圆角阴影浮层菜单，支持多级悬停展开与键盘导航，右键任务栏控制栏或托盘图标即可直达「风扇控制」子菜单——实时查看占空比与双风扇转速，一键切换预设、目标温控闭环、手动固定转速（20%–100%）、释放交还原厂（`0xFF`）或打开风扇控制设置：

![暖纸赤陶级联右键菜单](docs/images/context-menu.png)

### 原生「选项设置 → 风扇控制」界面

全部风扇控制功能已完全融入 TrafficMonitor 原生「选项设置」窗口（左侧暖亚麻导航栏第 4 项，与主窗口设置、任务栏窗口设置、常规设置并列），不再启动本地 HTTP 服务或额外独立面板：支持实时 EC/温度/转速状态、模式切换、手动滑块、多挡位增删改恢复、目标温度闭环调参、可拖拽 5 点风扇曲线编辑器与 1 分钟–8 小时 4 曲线历史趋势图，一体免 UAC 开机自启直接在「常规设置」中统一管理：

![原生选项设置与风扇控制界面](docs/images/options-fan-control.png)

## 核心特性

- **零外挂进程纯 Rust EC 引擎**：
  - 直接通过 Win32 `DeviceIoControl` 驱动 **PawnIO** + `LpcACPIEC.bin`（SHA-256 校验，兼容 HVCI）读写 ACPI EC：
    - 风扇占空比上限写入：`0x2C` / `0x2D`（退出/高温保护/释放交还写回 `0xFF`）
    - 风扇实时转速读取：`0xB0/0xB1`（Fan1）、`0xB2/0xB3`（Fan2）
    - CPU 温度读取：`0x58`；GPU 温度直接复用内置 NVML / D3DKMT 传感器
  - 彻底移除原 Go 版的 `GmwmiCli.exe`、`PowerShell`、`LibreHardwareMonitorLib.dll` 以及本地 HTTP Web 服务依赖。
- **控制栏 + 原生选项设置全功能融合**：
  - **任务栏 / 悬浮窗**：内置「风扇占空比」与「风扇转速 (RPM)」显示项及状态条，悬停 Tooltip 实时展示当前模式与双风扇转速，支持配置双击直接打开「风扇控制」设置页。
  - **现代右键 / 托盘菜单**：自绘 32-bit 抗锯齿圆角阴影级联菜单（暖纸赤陶配色），内置「风扇控制」子菜单，实时展示当前占空比与双风扇转速，一键切换静音/平衡/性能/自定义预设、自动曲线、目标温度、手动固定转速（20%~100%）、释放交还原厂控制，或直达「风扇控制设置...」。
  - **现代化原生设置界面**：直接内嵌在 TrafficMonitor「选项设置」窗口的左侧导航栏中，统一采用 DWM 暖白标题栏、圆角描边卡片、抗锯齿圆角按钮与 DirectWrite 曲线/历史趋势画布，零外部 GUI 框架与零本地端口监听。
- **硬件与配置安全保障**：
  - 独立分离进程看门狗（`--ecc-watchdog`）：主进程强杀或控制循环卡死超过 30 秒自动写回 `0xFF/0xFF`。
  - 92°C CPU / 87°C GPU 高温硬保护优先于所有模式（含手动模式），自动释放并在回差内保持。
  - NL5 原厂 ControlCenter 所有权仲裁（检测 `FanControlStatus=1` 自动暂停并交还 EC）。
  - 兼容原 `%LOCALAPPDATA%\FanController\config.json` 配置文件，写盘失败自动回滚保留原配置；无电池限制的高权限免 UAC 计划任务一体开机自启。

## 运行要求

1. Windows 10 / 11（x64），管理员权限运行。
2. 已安装 **PawnIO 2.x** 驱动（`winget install namazso.PawnIO`）。
3. **安装包一键安装（推荐）**：从 [Releases](https://github.com/buglyz/traffic-monitor-ecc/releases/latest) 下载 `TrafficMonitor-ECC-*-Setup-x64.exe`，双击安装即可自动部署程序、皮肤、语言包与 `pawnio/LpcACPIEC.bin`，并支持覆盖升级自动关闭旧进程与干净卸载。如需绿色便携版，也可下载对应 `.zip` 解压后运行 `traffic-monitor.exe`。
