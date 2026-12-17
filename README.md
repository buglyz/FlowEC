<p align="center">
  <img src="docs/images/logo.png" alt="FlowEC Logo" width="108" />
</p>

<h1 align="center">FlowEC</h1>

<p align="center">纯 Rust Windows 任务栏系统监控与 ACPI EC 风扇控制工具（原 TrafficMonitor-ECC）</p>

面向神舟 **QNLXS / NL5** 平台，将 [buglyz/ecc](https://github.com/buglyz/ecc) 使用纯 Rust 完整重写并深度融合 [buglyz/traffic-monitor-rs](https://github.com/buglyz/traffic-monitor-rs) 的一体化监控与温控工具——兼顾**网络流量（Network Flow）**与**散热气流（Airflow）**的实时感知与闭环控制。

> 下载最新版：[Releases](https://github.com/buglyz/FlowEC/releases/latest)

## 界面预览

### 任务栏控制栏

支持在任务栏直接查看网速、CPU/内存、CPU/GPU 温度与风扇占空比 / 转速，悬停即可查看当前模式与双风扇转速：

![任务栏控制栏](docs/images/taskbar-bar.png)

### 现代级联右键菜单

全新自绘 **Warm Paper & Terracotta（暖纸赤陶）** 风格圆角阴影浮层菜单，支持多级悬停展开与键盘导航，右键任务栏控制栏或托盘图标即可直达「风扇控制」子菜单——实时查看占空比与双风扇转速，一键切换预设、目标温控闭环、手动固定转速（20%–100%）、释放交还原厂（`0xFF`）或打开风扇控制设置：

![暖纸赤陶级联右键菜单](docs/images/context-menu.png)

### 原生「选项设置 → 风扇控制」仪表盘

全部风扇控制功能已完全融入 FlowEC 原生「选项设置」窗口（精简后的 3 栏侧边导航：**风扇控制 [默认] / 任务栏设置 / 常规设置**），不再启动本地 HTTP 服务或额外独立面板，同时移除了原版遗留的桌面悬浮窗、皮肤包与 C++ 插件体系以保持极致轻量：支持顶部硬件状态胶囊与原厂释放开关、4 格实时 KPI 卡片、3 段式模式分段控制器（自动曲线 / 目标温控 / 手动转速）、多挡位增删改恢复、首屏零滚动切换可拖拽 5 点风扇曲线编辑器与 1 分钟–8 小时 4 曲线历史趋势图，一体免 UAC 开机自启直接在「常规设置」中统一管理：

![FlowEC 选项设置与风扇控制界面](docs/images/options-fan-control.png)

## 核心特性

- **零外挂进程纯 Rust EC 引擎**：
  - 直接通过 Win32 `DeviceIoControl` 驱动 **PawnIO** + `LpcACPIEC.bin`（SHA-256 校验，兼容 HVCI）读写 ACPI EC：
    - 风扇占空比上限写入：`0x2C` / `0x2D`（退出/高温保护/释放交还写回 `0xFF`）
    - 风扇实时转速读取：`0xB0/0xB1`（Fan1）、`0xB2/0xB3`（Fan2）
    - CPU 温度读取：`0x58`；GPU 温度直接复用内置 NVML / D3DKMT 传感器
  - 彻底移除原 Go 版的 `GmwmiCli.exe`、`PowerShell`、`LibreHardwareMonitorLib.dll` 以及本地 HTTP Web 服务依赖。
- **Warm Paper & Terracotta 现代化界面**：
  - **任务栏控制栏**：内置「风扇占空比」与「风扇转速 (RPM)」在内的 15 项监控指标及状态条/历史曲线，悬停 Tooltip 实时展示当前模式与双风扇转速，支持配置双击直接打开「风扇控制」设置页。
  - **统一现代右键 / 托盘菜单**：自绘 32-bit 抗锯齿圆角阴影级联菜单（暖纸赤陶配色），托盘与任务栏共用一套精简菜单，内置「风扇控制」子菜单，实时展示当前占空比与双风扇转速，一键切换静音/平衡/性能/自定义预设、自动曲线、目标温度、手动固定转速（20%~100%）、释放交还原厂控制，或直达「风扇控制设置...」。
  - **零滚动现代设置界面**：左侧暖亚麻图标导航栏 + 纯白圆角卡片 + 全套自绘无蓝赤陶控件 + 一屏完整展示的风扇仪表盘与 DirectWrite 曲线/历史趋势画布，零外部 GUI 框架与零本地端口监听。
- **硬件与配置安全保障**：
  - 独立分离进程看门狗（`--ecc-watchdog`）：主进程强杀或控制循环卡死超过 30 秒自动写回 `0xFF/0xFF`。
  - 92°C CPU / 87°C GPU 高温硬保护优先于所有模式（含手动模式），自动释放并在回差内保持。
  - NL5 原厂 ControlCenter 所有权仲裁（检测 `FanControlStatus=1` 自动暂停并交还 EC）。
  - 兼容原 `%LOCALAPPDATA%\FanController\config.json` 配置文件，写盘失败自动回滚保留原配置；无电池限制的高权限免 UAC 计划任务一体开机自启。

## 运行要求

1. Windows 10 / 11（x64），管理员权限运行。
2. **安装包一键安装（推荐）**：从 [Releases](https://github.com/buglyz/FlowEC/releases/latest) 下载 `FlowEC-*-Setup-x64.exe`，双击安装即可自动部署程序、语言包与 `pawnio/LpcACPIEC.bin`；若检测到系统未安装 **PawnIO 2.x** 驱动，安装包将自动离线静默安装官方签名的 PawnIO 2.2.0 驱动（已安装 2.x 则自动跳过），并支持覆盖升级自动关闭旧进程、清理历史遗留文件与干净卸载。
3. **绿色便携版**：如需免安装使用，可下载对应 `.zip` 解压后以管理员权限运行 `FlowEC.exe`；便携版需手动确保系统已安装 **PawnIO 2.x** 驱动（`winget install namazso.PawnIO`）。
