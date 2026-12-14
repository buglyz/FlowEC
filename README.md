# TrafficMonitor-ECC

面向神舟 **QNLXS / NL5** 平台，将 [buglyz/ecc](https://github.com/buglyz/ecc) 使用纯 Rust 完整重写并深度嵌入 [buglyz/traffic-monitor-rs](https://github.com/buglyz/traffic-monitor-rs) 的一体化系统监控与 EC 风扇控制工具。

> 下载最新版：[Releases](https://github.com/buglyz/traffic-monitor-ecc/releases/latest)

## 界面预览

### 任务栏控制栏

支持在任务栏直接查看网速、CPU/内存、CPU/GPU 温度与风扇占空比 / 转速，右键即可一键切换预设、控制模式、手动转速或打开原生风扇控制面板：

![任务栏控制栏](docs/images/taskbar-bar.png)

### 原生桌面风扇控制面板（浅色 / 深色）

全部控制功能已完全融入 `traffic-monitor.exe` 的原生 Win32 桌面窗口，不再启动本地 HTTP 服务或依赖浏览器，支持 5 点拖拽风扇曲线编辑、目标温度闭环调速、自定义挡位管理、1–480 分钟实时温度与风扇转速历史曲线、浅色/深色主题切换以及一体化免 UAC 开机自启（也支持在设置中将任务栏/悬浮窗双击动作绑定为“打开风扇控制面板”）。

## 核心特性

- **零外挂进程纯 Rust EC 引擎**：
  - 直接通过 Win32 `DeviceIoControl` 驱动 **PawnIO** + `LpcACPIEC.bin`（SHA-256 校验，兼容 HVCI）读写 ACPI EC：
    - 风扇占空比上限写入：`0x2C` / `0x2D`（退出/高温保护/释放交还写回 `0xFF`）
    - 风扇实时转速读取：`0xB0/0xB1`（Fan1）、`0xB2/0xB3`（Fan2）
    - CPU 温度读取：`0x58`；GPU 温度直接复用内置 NVML / D3DKMT 传感器
  - 彻底移除原 Go 版的 `GmwmiCli.exe`、`PowerShell`、`LibreHardwareMonitorLib.dll` 以及本地 HTTP Web 服务依赖。
- **控制栏 + 原生桌面风扇控制面板全功能融合**：
  - **任务栏 / 悬浮窗**：内置「风扇占空比」与「风扇转速 (RPM)」显示项及状态条，悬停 Tooltip 实时展示当前模式与双风扇转速，支持配置双击直接打开风扇控制面板。
  - **右键 / 托盘菜单**：内置「风扇控制」子菜单，一键切换静音/平衡/性能/自定义预设、自动曲线、目标温度、手动固定转速（20%~100%）、释放交还原厂控制，或直接打开原生「风扇控制面板」。
  - **原生桌面控制面板**：纯 Win32 + 双缓冲 GDI 绘制，无端口监听、无浏览器开销；完整内置实时仪表盘、5 点可拖拽/数值编辑风扇曲线画布、多挡位增删改恢复、目标温度闭环调参（目标温度 / 回差 / 比例增益）、手动固定滑块、温度合成策略切换、1–480 分钟 4 曲线交互式历史趋势图、浅色/深色主题与一体开机自启开关。
- **硬件与配置安全保障**：
  - 独立分离进程看门狗（`--ecc-watchdog`）：主进程强杀或控制循环卡死超过 30 秒自动写回 `0xFF/0xFF`。
  - 92°C CPU / 87°C GPU 高温硬保护优先于所有模式（含手动模式），自动释放并在回差内保持。
  - NL5 原厂 ControlCenter 所有权仲裁（检测 `FanControlStatus=1` 自动暂停并交还 EC）。
  - 兼容原 `%LOCALAPPDATA%\FanController\config.json` 配置文件，写盘失败自动回滚保留原配置；无电池限制的高权限免 UAC 计划任务一体开机自启。

## 运行要求

1. Windows 10 / 11（x64），管理员权限运行。
2. 已安装 **PawnIO 2.x** 驱动（`winget install namazso.PawnIO`）。
3. **单文件即点即用**：从 [Releases](https://github.com/buglyz/traffic-monitor-ecc/releases/latest) 直接下载 **`TrafficMonitor-ECC.exe`** 即可双击运行（`LpcACPIEC.bin`、中英文语言包、图标与默认皮肤已全部内嵌至单个 `.exe`，配置自动保存在 `%LOCALAPPDATA%\TrafficMonitorECC` 与 `%LOCALAPPDATA%\FanController`，不在桌面/下载目录产生杂乱文件）。如需额外皮肤包，也可下载便携压缩包。
