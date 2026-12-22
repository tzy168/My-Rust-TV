# My-Rust-TV

面向 **Binance USD-M 永续合约** 的本地 Rust 看盘与画线工具（Phase 1 & Phase 2）。

## 已实现功能

### Phase 1：Binance 合约实时看盘
- **历史 + 实时行情**：通过 Binance USD-M Futures REST 拉取历史 K 线（向左拖动自动补拉更早历史），通过 WebSocket 实时更新最新 K 线并支持断线自动重连。
- **代理支持**：支持配置本地 HTTP 代理（如 `http://127.0.0.1:7897`），同时作用于 REST 与 WebSocket（HTTP CONNECT 隧道），自动读取 `HTTPS_PROXY`/`HTTP_PROXY` 环境变量。
- **极简高阶 UI**：支持 **白天 / 夜晚** 双主题一键切换、**实心 / 空心 K 线图**（阳线空心、阴线实心）切换、矢量图标左侧工具栏、半透明毛玻璃 OHLC HUD 与背景水印，所有偏好自动持久化。
- **丝滑交互**：滚轮缩放（以光标为中心）、拖拽平移、右侧价格轴拖拽缩放、双击价格轴恢复 Auto、对数坐标（Log）切换、十字光标 + 实时价格线 + K 线倒计时 + 成交量副图。
- **快捷切换**：内置常见合约快捷标签（BTC/ETH/SOL/BNB/DOGE/XRP），支持手动输入任意 Binance 永续合约交易对，支持多周期切换（`1m` ~ `1w`）。

### Phase 2：画线引擎与本地持久化
- **跨周期精准对齐**：所有画线锚点以数据坐标 `(timestamp_ms, price)` 存储，切换周期后自动对齐。
- **核心画线工具**：
  - 水平线 / 水平射线（右侧价格轴高亮标签）
  - 趋势线（支持向右延长、按住 `Shift` 锁定水平）
  - 矩形区域（支持 50% 中轴线）
  - **多空盈亏比仓位盒**：自动计算 `R:R`、止盈/止损幅度，并根据单笔风险额（USDT）反算建议仓位价值与数量
  - 测距尺（工具栏选择或在指针模式下按住 `Shift` 拖拽）
- **编辑与持久化**：OHLC 磁吸（`M` 键开关 / 按住 `Ctrl` 或 `Cmd` 临时反转）、锚点与整体拖拽、右键属性面板（颜色/线宽/虚线/锁定/备注/可见周期）、`Ctrl+Z` / `Ctrl+Y`（macOS 为 `Cmd+Z` / `Cmd+Shift+Z`）撤销重做，画线与配置自动持久化到本地目录（Windows：`%LOCALAPPDATA%\My-Rust-TV\`，macOS：`~/Library/Application Support/My-Rust-TV/`）。

### 实盘交易与账户同步（Binance USD-M Futures）
- **安全凭据管理**：API Key / Secret 仅加密保存于系统原生凭据库（**Windows 凭据管理器** / **macOS 钥匙串**，绝不写入明文 JSON），支持本地单笔最大名义价值风控上限与下单/改单/平仓二次确认弹窗。
- **实时同步**：通过签名 REST 快照 + User Data Stream 私有 WebSocket，毫秒级同步账户可用保证金、未实现盈亏、持仓均价、强平价与所有挂单（自动兼容单向/双向持仓模式，自动按 `exchangeInfo` 的 `tickSize` / `stepSize` 精度对齐）。
- **图表直接交易**：K 线图上实时绘制持仓均价线（含 `[平仓]` 按钮）、强平价虚线与挂单线（支持点击 `[×]` 撤单、**直接拖拽挂单线改价**），并支持从多空盈亏比仓位盒右键一键预填主单 + 止盈/止损单。

## 快捷键

| 快捷键 | 功能 |
| :--- | :--- |
| `1` ~ `6` | 切换工具：指针 / 水平线 / 趋势线 / 矩形 / 做多 / 做空 |
| `M` | 开关 OHLC 磁吸（按住 `Ctrl` / `Cmd` 可临时反转） |
| `L` | 切换对数坐标 (Log) |
| `R` | 重置视图到最新 K 线 |
| `Shift + 拖拽` | 指针模式下临时测距；画趋势线时锁定水平 |
| `Delete` / `Backspace` | 删除选中画线 |
| `Ctrl+Z` / `Ctrl+Y` | 撤销 / 重做（macOS 支持 `Cmd+Z` / `Cmd+Shift+Z`） |
| `Esc` | 取消当前画线或取消选中 |

> 注：图表支持鼠标滚轮、macOS 触控板平滑滚动以及双指捏合缩放。

## 下载安装与多平台支持

本项目支持以下 4 个桌面平台，推送 `v*` 标签后由 GitHub Actions 自动构建并发布至 Releases：

| 平台 | 发布产物 | 最低系统要求 |
| :--- | :--- | :--- |
| Windows 64位 | `My-Rust-TV-windows-x64.zip` | Windows 10 / 11 (x64) |
| Windows 32位 | `My-Rust-TV-windows-x86.zip` | Windows 10 / 11 (x86) |
| macOS (Apple Silicon / M 芯片) | `My-Rust-TV-macos-arm64.dmg` | macOS 11+ (arm64) |
| macOS (Intel 芯片) | `My-Rust-TV-macos-x64.dmg` | macOS 11+ (x86_64) |

### macOS 首次打开提示说明

开源构建产物未进行 Apple 公证（Notarization），首次将 `My-Rust-TV.app` 拖入「应用程序」后若系统提示“无法打开”或“已损坏”，请在终端执行一次以下命令放行：

```bash
xattr -cr /Applications/My-Rust-TV.app
```

### 发布新版本

```bash
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions 将自动编译四端产物、生成 `SHA256SUMS.txt` 并创建对应版本的 GitHub Release。

## 编译与运行

```powershell
cargo test
cargo run --release
```
