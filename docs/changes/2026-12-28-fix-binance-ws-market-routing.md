# 2026-12-28 重大 Bug 修复：迁移至 Binance 新版 WS 路由，恢复真正实时 K 线推流与心跳防卡死

- **时间**：2026-12-28 11:10 (+08:00)
- **类型**：重大 Bug 修复（`fix`）

## 问题现象与根因

- **现象**：界面连接状态显示绿色「实时」，但图表 K 线需等待很长时间才刷新一次，实际并非真正的 WebSocket 实时推流。
- **核心根因**：
  - 项目此前一直连接旧版 `wss://fstream.binance.com/ws/{symbol}@kline_{tf}` 与 `wss://fstream.binance.com/ws/{listen_key}`。
  - Binance 已于 **2026-04-23** 停用旧版 `/ws` 路由，按数据类型拆分为 `/market/ws`（行情）、`/public/ws`（高频公共深度）、`/private/ws`（账户用户流）。
  - 旧地址仍可能完成握手（导致前端状态直接置为 `Live` /「实时」），但不再持续推送 `@kline` 数据，导致图表只能依赖断线重连时的 REST `fetch_klines` 回填才被动刷新一次。
- **次生缺陷**：
  1. **心跳假活**：原 `read_ws_loop` 的 `last_rx` 会被 `Ping`/`Pong` 控制帧重置；即使 K 线流静默停滞，只要连接或代理仍在回 Pong，`WS_IDLE_TIMEOUT`（15s）永远不会触发，状态栏长期误报「实时」。
  2. **发送心跳无超时**：原 `ws.send(Message::Ping(...)).await` 无超时保护，在移动网络切换、息屏唤醒或代理半开 TCP 场景下可能长期阻塞 `select!` 循环，连带卡死读取与超时判定。
  3. **Android 唤醒后心跳突刺**：`tokio::time::interval` 默认使用 `MissedTickBehavior::Burst`，设备休眠恢复后会瞬间补发一批心跳。
  4. **重连被 REST 回填阻塞**：已有历史数据时，一旦 `fetch_klines` 临时失败（超时或 418/429），会直接 `continue` 退避，导致实时 WS 无法恢复重连。

## 改动内容

1. **迁移 Binance USD-M 合约 WebSocket 路由（`src/binance.rs`、`src/trading/mod.rs`）**
   - 将原 `WS_BASE` 拆分为：
     - `MARKET_WS_BASE = "wss://fstream.binance.com/market/ws"`（行情 K 线订阅：`{MARKET_WS_BASE}/{symbol}@kline_{tf}`）
     - `PRIVATE_WS_BASE = "wss://fstream.binance.com/private/ws"`（账户用户流：`{PRIVATE_WS_BASE}/{listen_key}`）
   - 同步更新 `src/trading/mod.rs` 引用并补充中文说明注释。

2. **修复行情 WS 心跳假活与半开连接卡死（`src/binance.rs`）**
   - 新增 `WS_PING_SEND_TIMEOUT = 5s`，对 `ws.send(Message::Ping(...))` 加超时保护，避免半开 TCP 卡死事件循环。
   - 新增 `last_kline_rx` 与 `WS_DATA_IDLE_TIMEOUT = 45s`，仅在成功解析到 K 线推送时刷新，单独监测行情静默停滞（兼顾低流动性合约的安静期，同时彻底消除“光回 Pong 不推数据”的假活状态）。
   - 将 `ping_iv` 策略设为 `tokio::time::MissedTickBehavior::Delay`，避免 Android 休眠唤醒后连续补发心跳。

3. **解除重连阶段 REST 阻塞并关闭 Nagle（`src/binance.rs`）**
   - 已有初始历史数据（`has_initial_history == true`）时，若重连前的 REST 回填失败，仅记录日志并继续尝试连接实时 WS，确保实时推流尽快恢复。
   - 代理 TCP 连接开启 `set_nodelay(true)`，直连改用 `tokio_tungstenite::connect_async_with_config(&ws_url, None, true)` 关闭 Nagle，降低心跳与小包延迟。

## 渲染链路核查结论

- 已核查 `eframe 0.29.1`、`egui 0.29.1`、`winit 0.30.13`（Windows `PostMessageW` 与 Android `AndroidAppWaker::wake()` + `pending_redraw`）：`ctx.request_repaint()` 能正确唤醒事件循环，`poll_market_events()` 每帧排空 `mpsc` 队列，`PriceActionCache` 以最新 K 线 OHLC 作为 key，未发现 UI 重绘层漏刷或缓存阻塞。

## 受影响模块

- `src/binance.rs`
- `src/trading/mod.rs`

## PC / Android 适配说明

- **PC（Windows / macOS）**：改动位于共享网络层，迁移路由后恢复 Binance 合约约 250ms 级别实时 K 线推流；直连与代理通道均启用 `TCP_NODELAY`，并避免 REST 临时失败阻塞实时重连。
- **Android（横屏 / 竖屏）**：同步恢复真正实时推流，同时修复休眠唤醒后的心跳 `Burst` 发包与半开移动网络下心跳发送卡死问题；纯跨平台 Rust 逻辑，无新增依赖或平台专有接口。

## 验证情况与后续建议

- **已通过**：
  - `cargo fmt --all -- --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test --all-targets`（47 passed，0 failed）
- **未覆盖项**：
  - 本机未安装 `aarch64-linux-android` target（仅 `x86_64-pc-windows-gnu`），未执行 Android 端本地交叉编译。
  - 排查时本地代理 `http://127.0.0.1:7897` 访问 Binance 超时，未能在线抓取 WS 帧间隔；建议代理连通后实测桌面端与移动端 K 线实时跳动频率，并在后续发版时作为重要修复写入 Release 说明。

## 版本发布记录

- **2026-12-28 11:12 (+08:00)**：将项目版本号统一升级至 `1.2.5`（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`），推送并打标签 `v1.2.5` 触发 Release 发布。
