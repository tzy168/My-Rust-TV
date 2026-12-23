# My-Rust-TV

**中文** | [English](#english) · License: [MIT](LICENSE)

---

## 简介

**My-Rust-TV** 是一款基于 Rust + `eframe`/`egui` 打造的轻量级本地桌面端工具，面向 **Binance USD-M 永续合约** 提供实时看盘、跨周期画线与实盘交易功能。

> 本项目**目前以个人自用为主**，持续按需迭代。

### 核心特性

- **实时行情与多周期 K 线**：REST 历史补拉 + WebSocket 实时推送与断线重连，支持 `1m` ~ `1w` 周期、对数坐标、实心/空心 K 线与白天/夜晚双主题。
- **内置 HTTP 代理支持**：支持界面配置或自动读取 `HTTPS_PROXY`/`HTTP_PROXY` 环境变量，同时作用于 REST 与 WebSocket。
- **跨周期画线引擎**：支持水平线、趋势线、矩形、测距尺与多空盈亏比仓位盒（自动按风险额反算仓位），支持 OHLC 磁吸、撤销/重做及本地持久化。
- **实盘交易与安全凭据**：支持账户余额/持仓/挂单实时同步、图表直接拖拽改价与平仓/撤单；API 密钥仅加密保存于系统原生凭据库（**Windows 凭据管理器** / **macOS 钥匙串**），不落盘明文。
- **跨平台支持**：原生支持 Windows（64 位 / 32 位）与 macOS（Apple Silicon M 芯片 / Intel 芯片）。

---

## 如何使用

### 方式一：直接下载（推荐）

前往 [GitHub Releases](https://github.com/tzy168/My-Rust-TV/releases) 下载对应平台安装包：

| 平台 | 发布产物 | 最低系统要求 |
| :--- | :--- | :--- |
| Windows 64位（安装版，推荐） | `My-Rust-TV-windows-x64-setup.exe` | Windows 10 / 11 (x64) |
| Windows 64位（绿色免安装） | `My-Rust-TV-windows-x64.zip` | Windows 10 / 11 (x64) |
| Windows 32位（安装版） | `My-Rust-TV-windows-x86-setup.exe` | Windows 10 / 11 (x86) |
| Windows 32位（绿色免安装） | `My-Rust-TV-windows-x86.zip` | Windows 10 / 11 (x86) |
| macOS (M 芯片 / Apple Silicon) | `My-Rust-TV-macos-arm64.dmg` | macOS 11+ (arm64) |
| macOS (Intel 芯片) | `My-Rust-TV-macos-x64.dmg` | macOS 11+ (x86_64) |

- **Windows（安装版）**：双击 `*-setup.exe` 按向导安装（免管理员权限），自动创建桌面与开始菜单图标，后续点击桌面图标一键启动，支持在系统「已安装的应用」中卸载。
- **Windows（绿色版）**：解压后直接运行 `my-rust-tv.exe`（已静态链接运行库，开箱即用）。
- **macOS**：打开 `.dmg` 将 `My-Rust-TV.app` 拖入「应用程序」。由于开源构建未进行 Apple 公证，首次打开若提示“已损坏”或“无法打开”，请在终端执行一次放行命令：
  ```bash
  xattr -cr /Applications/My-Rust-TV.app
  ```

### 方式二：从源码编译运行

需安装 [Rust 工具链](https://rustup.rs/)：

```bash
git clone https://github.com/tzy168/My-Rust-TV.git
cd My-Rust-TV
cargo run --release
```

Windows 本地一键编译并安装到桌面图标（可直接双击启动）：

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-desktop.ps1
```

macOS（Apple Silicon M 芯片 / Intel 芯片）本地一键编译并安装到「应用程序」与桌面图标（需已安装 Xcode 命令行工具 `xcode-select --install`）：

```bash
bash ./scripts/install-desktop.sh
```

> macOS 脚本会自动识别当前芯片架构（M 芯片 / Intel 芯片）并打包为带应用图标的 `My-Rust-TV.app`；如需手动指定架构或构建通用包，可附加 `--arch arm64`、`--arch x64` 或 `--arch universal`（另支持 `--launch` 安装后立即启动、`--skip-build` 跳过编译）。

运行单元测试：

```bash
cargo test
```

> 维护者发布新版本：推送 `v*` 标签（如 `git tag v0.1.0 && git push origin v0.1.0`），GitHub Actions 将自动编译四端产物并创建 Release。

### 常用快捷键与说明

| 快捷键 | 功能 |
| :--- | :--- |
| `1` ~ `6` | 切换工具：指针 / 水平线 / 趋势线 / 矩形 / 做多仓位盒 / 做空仓位盒 |
| `M` | 开关 OHLC 磁吸（按住 `Ctrl` / `Cmd` 可临时反转） |
| `L` / `R` | 切换对数坐标 / 重置视图到最新 K 线 |
| `Shift + 拖拽` | 指针模式下临时测距；画趋势线时锁定水平 |
| `Delete` / `Backspace` | 删除选中画线 |
| `Ctrl+Z` / `Ctrl+Y` | 撤销 / 重做（macOS 支持 `Cmd+Z` / `Cmd+Shift+Z`） |
| `Esc` | 取消当前画线或取消选中 |

- **缩放与平移**：支持鼠标滚轮缩放、macOS 触控板平滑滚动与双指捏合缩放、右侧价格轴拖拽缩放（双击恢复自动适配）。
- **本地数据目录**：配置与画线自动保存于 `%LOCALAPPDATA%\My-Rust-TV\`（Windows）或 `~/Library/Application Support/My-Rust-TV/`（macOS）。
- **实盘 API 安全建议**：在币安后台创建 API 密钥时，**仅勾选「读取 / 合约交易」权限，严禁开启提现权限**。

---

## 欢迎提问题

虽然目前以个人自用为主，但非常欢迎大家使用、交流与反馈：

- 遇到 Bug、界面显示问题或有好用的功能建议，欢迎直接提交 [GitHub Issue](https://github.com/tzy168/My-Rust-TV/issues)（反馈 Bug 时建议附上操作系统版本、复现步骤或截图）。
- 也欢迎提交 Pull Request 一起完善。

---

## 开源协议与免责声明

本项目基于 [MIT License](LICENSE) 开源，可自由使用、修改与分发。

> **免责声明**：本软件按“现状（AS IS）”提供，不提供任何形式的明示或暗示担保。涉及实盘下单、改单与平仓操作时请务必自行核对参数，使用本工具产生的任何交易盈亏或风险均由使用者自行承担。

---

## English

### Introduction

**My-Rust-TV** is a lightweight, native desktop charting, drawing, and trading client for **Binance USD-M Perpetual Futures**, built with Rust and `eframe`/`egui`.

> Currently maintained primarily for **personal use**, with ongoing improvements as needed.

- **Real-time Market Data**: REST history backfill + WebSocket live updates (`1m`–`1w`), log scale, solid/hollow candles, light/dark themes, and built-in HTTP proxy support (REST + WS).
- **Cross-timeframe Drawing Tools**: Horizontal line, trendline, rectangle, measure tool, and Long/Short Risk-Reward position boxes with OHLC magnet, undo/redo, and local persistence.
- **Live Trading & Secure Credentials**: Real-time balance/position/order sync and direct chart trading (drag order lines to modify price, quick cancel/close). API keys are stored only in the OS native credential store (**Windows Credential Manager** / **macOS Keychain**).
- **Cross-Platform**: Supports Windows (64-bit & 32-bit) and macOS (Apple Silicon & Intel).

### How to Use

1. **Download from [GitHub Releases](https://github.com/tzy168/My-Rust-TV/releases)**:
   - Windows Installer (recommended, creates Desktop & Start Menu shortcuts): `My-Rust-TV-windows-x64-setup.exe` / `My-Rust-TV-windows-x86-setup.exe`
   - Windows Portable ZIP: `My-Rust-TV-windows-x64.zip` / `My-Rust-TV-windows-x86.zip`
   - macOS Apple Silicon / Intel: `My-Rust-TV-macos-arm64.dmg` / `My-Rust-TV-macos-x64.dmg`
   - *macOS first-launch note*: Since builds are unsigned/not notarized, if macOS reports the app is damaged or cannot be opened, run once in Terminal:
     ```bash
     xattr -cr /Applications/My-Rust-TV.app
     ```
2. **Or build from source**:
   ```bash
   cargo run --release
   ```
   - One-click build & install desktop icon on Windows:
     ```powershell
     powershell -ExecutionPolicy Bypass -File .\scripts\install-desktop.ps1
     ```
   - One-click build & install desktop icon on macOS (Apple Silicon & Intel; requires `xcode-select --install`):
     ```bash
     bash ./scripts/install-desktop.sh
     ```
     *(Auto-detects Apple Silicon / Intel; supports `--arch arm64|x64|universal`, `--launch`, and `--skip-build`.)*
3. **Shortcuts**: `1`–`6` select tools, `M` toggle magnet (`Ctrl`/`Cmd` to invert), `L` log scale, `R` reset view, `Shift+Drag` measure / horizontal lock, `Ctrl+Z` / `Ctrl+Y` (`Cmd+Z` / `Cmd+Shift+Z` on macOS) undo/redo. Trackpad smooth scroll and pinch-to-zoom are supported on macOS.
4. **Security**: When creating Binance API keys, enable **Read & Futures Trading only** — never enable withdrawals.

### Issues & Feedback

Questions, bug reports, feature suggestions, and pull requests are all welcome via [GitHub Issues](https://github.com/tzy168/My-Rust-TV/issues).

### License & Disclaimer

Licensed under the [MIT License](LICENSE).

> **Disclaimer**: Provided "AS IS" without warranty of any kind. Live trading involves financial risk; always verify order parameters and use at your own risk.
