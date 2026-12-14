# TrafficMonitor-ECC

面向神舟 **QNLXS / NL5** 平台，将 [buglyz/ecc](https://github.com/buglyz/ecc) 使用纯 Rust 完整重写并深度嵌入 [buglyz/traffic-monitor-rs](https://github.com/buglyz/traffic-monitor-rs) 的一体化系统监控与 EC 风扇控制工具。

> 下载最新版：[Releases](https://github.com/buglyz/traffic-monitor-ecc/releases/latest)

## 界面预览

### 任务栏控制栏

支持在任务栏直接查看网速、CPU/内存、CPU/GPU 温度与风扇占空比 / 转速，右键即可一键切换预设、控制模式、手动转速或打开 Web 控制台：

![任务栏控制栏](docs/images/taskbar-bar.png)

### Web 风扇控制台（浅色 / 深色）

内置轻量本地 HTTP 服务（默认 `http://127.0.0.1:18521`），与任务栏控制栏双向实时同步，支持 5 点风扇曲线编辑、目标温度闭环调速、实时 RPM 与历史趋势图以及一体化免 UAC 开机自启：

![Web 控制台浅色界面](docs/images/dashboard-light.png)

![Web 控制台深色界面](docs/images/dashboard-dark.png)

## 核心特性

- **零外挂进程纯 Rust EC 引擎**：
  - 直接通过 Win32 `DeviceIoControl` 驱动 **PawnIO** + `LpcACPIEC.bin`（SHA-256 校验，兼容 HVCI）读写 ACPI EC：
    - 风扇占空比上限写入：`0x2C` / `0x2D`（退出/高温保护/释放交还写回 `0xFF`）
    - 风扇实时转速读取：`0xB0/0xB1`（Fan1）、`0xB2/0xB3`（Fan2）
    - CPU 温度读取：`0x58`；GPU 温度直接复用内置 NVML / D3DKMT 传感器
  - 彻底移除原 Go 版的 `GmwmiCli.exe`、`PowerShell` 与 `LibreHardwareMonitorLib.dll` 依赖。
- **控制栏原生控制 + 玻璃态 Web 控制台双端联动**：
  - **任务栏 / 悬浮窗**：内置「风扇占空比」与「风扇转速 (RPM)」显示项及状态条，悬停 Tooltip 实时展示当前模式与双风扇转速。
  - **右键 / 托盘菜单**：新增「风扇控制」子菜单，一键切换静音/平衡/性能/自定义预设、自动曲线、目标温度、手动固定转速（20%~100%）、释放交还原厂控制，或一键打开 Web 控制台。
  - **Web 控制台**：内置轻量本地 HTTP 服务（默认 `127.0.0.1:18521`），保留原版玻璃态曲线编辑器、目标温度调参、480 分钟历史趋势图与会话 Token / Host CSRF 防护；与控制栏实时双向同步，重启后旧网页标签页自动刷新 Token。
- **硬件与配置安全保障**：
  - 独立分离进程看门狗（`--ecc-watchdog`）：主进程强杀或控制循环卡死超过 30 秒自动写回 `0xFF/0xFF`。
  - 92°C CPU / 87°C GPU 高温硬保护优先于所有模式（含手动模式），自动释放并在回差内保持。
  - NL5 原厂 ControlCenter 所有权仲裁（检测 `FanControlStatus=1` 自动暂停并交还 EC）。
  - 兼容原 `%LOCALAPPDATA%\FanController\config.json` 配置文件，写盘失败自动回滚保留原配置；无电池限制的高权限免 UAC 计划任务一体开机自启。

## 运行要求

1. Windows 10 / 11（x64），管理员权限运行。
2. 已安装 **PawnIO 2.x** 驱动（`winget install namazso.PawnIO`）。
3. 从 [Releases](https://github.com/buglyz/traffic-monitor-ecc/releases/latest) 下载 `traffic-monitor-ecc-*-windows-x86_64.zip`，解压后保持 `pawnio/LpcACPIEC.bin` 与 `traffic-monitor.exe` 同级目录，直接运行 `traffic-monitor.exe`。
