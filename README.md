# Smooth-I

**Windows 11 悬浮任务栏、独立设置窗口与开始菜单应用库**　·　[下载最新版](https://github.com/DoraJasmine/Smooth-I/releases/latest)　·　[中文使用指南](docs/zh-CN.md)　·　[English](docs/en.md)　·　[更新日志](CHANGELOG.md)

![Smooth-I 悬浮栏，包含系统监控、时钟、输入法、媒体胶囊和窗口按钮](docs/images/u-bar.png)

> **声明 / Attribution**
>
> **Smooth-I**（`DoraJasmine/Smooth-I`）基于 **[Walifun/Smooth-U](https://github.com/Walifun/Smooth-U)** 开发，而 `Walifun/Smooth-U` 衍生自原作者的 **[fursonek/smooth](https://github.com/fursonek/smooth)**。
> 本项目为非官方独立维护分支，与 `Walifun`、`fursonek` 及 Microsoft 均无隶属关系；整体沿用 **[GNU GPL v3.0](LICENSE)** 开源协议（`motion`、`shapes`、`compose` 保留各自 MIT 或 Apache-2.0 许可）。感谢上游作者与所有贡献者。

## 核心特性

### 悬浮任务栏与多显示器

- **自由布局与外观**：支持底部、顶部及左右竖向任务栏，组件可在左/中/右三区自由排布；提供「液态玻璃」（Direct3D 11 局部折射模糊）、「灵动」弹性动画、阴影调节及精简状态栏。
- **多显示器适配**：按显示器独立过滤任务按钮与窗口预览，支持跨屏独立配置。
- **实用状态组件**：CPU / 内存 / 显卡 / 网络监控、磁盘、无线外设电量、GitHub 贡献、屏幕时间、托盘图标固定排序与单应用音量混合器。

### 开始菜单与 App 资源库

- **双标签视图**：搜索框下方支持 `[ 主页 | 应用库 ]` 切换，精选主页展示「已固定」（支持拖拽排序与收纳文件夹）、「常用应用」与「最近使用」。
- **App 资源库**：支持「分类 / 列表 / 网格」三种视图，自动按 8 大类生成玻璃卡片；多快捷方式文件夹与同目录附属工具自动折叠为套件，支持中文拼音 `A–Z` 索引与全局即时搜索。

### 独立副胶囊与日常工具

- **多活动独立副胶囊**：计时器、音乐（支持网易云、QQ 音乐、酷狗、Spotify 等，简体中文界面自动转换繁体歌词）、近期日程、智能体（Claude Code / Codex / Kettu 桥接）各自独立显示，互不遮挡。
- **主面板与快捷工具**：共享日历（支持农历、节日与 `.ics` 订阅）、天气、OCR 图片文字识别、二维码生成、本地加密剪贴板、通知快捷操作与聊天软件托盘闪烁提醒。
- **天气高精度定位**：选择「我的位置」后通过 Windows 高精度定位与逆地理编码显示**城市、区域与街道/道路**（OpenStreetMap Nominatim + BigDataCloud 降级）。

### 独立设置窗口

- 无边框圆角独立窗口，支持任务栏 / Alt+Tab 切换、最小化、拖拽、多 DPI 适配、二级下钻面包屑导航与全局搜索。

## 安装与使用

### 方式一：安装包（推荐）

前往 [Releases](https://github.com/DoraJasmine/Smooth-I/releases/latest) 下载对应架构的安装包：

- **x64**：`Smooth-I-Setup-x64.exe`
- **ARM64**：`Smooth-I-Setup-arm64.exe`

免 UAC 用户级安装至 `%LOCALAPPDATA%\Programs\Smooth-I\Smooth-I.exe`，与内置安装及应用内热更新路径完全一致。

### 方式二：便携版 / 单文件

- **便携 ZIP**：下载 `Smooth-I-x64.zip`（或 `Smooth-I-arm64.zip`），解压后运行 `Smooth-I.exe`。
- **单文件 EXE**：下载 `Smooth-I.exe`（或 `Smooth-I-arm64.exe`），直接运行即可；便携启动时可在欢迎向导中一键安装。

### 从 Smooth U 升级

- 安装包会自动关闭旧版运行中的 `Smooth U.exe`，清理重复的卸载项、启动项与旧开始菜单快捷方式。
- 首次启动 `Smooth-I` 时，若 `%LOCALAPPDATA%\Smooth-I` 尚不存在且检测到 `%LOCALAPPDATA%\Smooth U`，会自动复制迁移已有配置与数据（保留原目录作为备份）。

### 退出与任务栏恢复

- 右键时钟选择「退出」即可关闭程序并恢复 Windows 原生任务栏。
- 若异常退出导致任务栏未恢复，可在程序目录执行：

```powershell
& '.\Smooth-I.exe' --restore
```

## 数据与更新

- **本地数据**：配置与个人数据保存在 `%LOCALAPPDATA%\Smooth-I`（可通过 `SMOOTH_HOME` 环境变量自定义），无账号体系、无遥测上报。
- **网络请求**：仅在你启用对应功能时访问 Open-Meteo（天气）、OpenStreetMap Nominatim / BigDataCloud（定位地名）、订阅日历 `.ics` 或 GitHub（贡献与更新检查）。
- **自动更新**：从 [`DoraJasmine/Smooth-I` Releases](https://github.com/DoraJasmine/Smooth-I/releases) 检查与下载更新，安装前严格校验文件大小、SHA-256 与版本号；可在「设置 → 关于」中关闭。

## 本地构建

环境要求：Windows 11、Rust 1.90+、Visual Studio C++ 构建工具（可选 Inno Setup 6 用于编译安装包）。

```powershell
# 运行测试
cargo test --workspace --locked

# 编译 Release 可执行文件（产物为 target\release\smooth.exe）
cargo build --release --locked -p smooth-shell

# 打包 EXE、ZIP（以及在已安装 Inno Setup 6 时编译 Setup.exe）
pwsh ./scripts/package.ps1 -Architecture x64
```

更多说明：[中文使用指南](docs/zh-CN.md) · [English](docs/en.md) · [界面与架构](docs/DESIGN.md) · [更新日志](CHANGELOG.md) · [参与开发](CONTRIBUTING.md)

## 开源协议与致谢

- 整体沿用 **[GNU GPL v3.0](LICENSE)**；`motion`、`shapes`、`compose` 保留各自 MIT 或 Apache-2.0 许可。
- 上游项目：[Walifun/Smooth-U](https://github.com/Walifun/Smooth-U) · [fursonek/smooth](https://github.com/fursonek/smooth)。
- 天气数据来自 [Open-Meteo](https://open-meteo.com/)（CC BY 4.0）；逆地理编码来自 [OpenStreetMap Nominatim](https://nominatim.openstreetmap.org/) 与 [BigDataCloud](https://www.bigdatacloud.com/)。
- 部分历史实现参考并感谢 [basarersek/smooth](https://github.com/basarersek/smooth) 与 [ShouHe158/Smooth-U](https://github.com/ShouHe158/Smooth-U)。
- Windows 是 Microsoft 的商标；截图使用程序内置演示数据。
