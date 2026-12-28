# 2026-12-28 新增 ICT / SMC 高确定性买卖点信号并优化策略盈亏比框交互

- **时间**：2026-12-28 15:40 (+08:00)

## 改动内容

1. **新增 ICT / SMC 买卖点信号引擎（`src/chart/smc.rs`）**
   - **因果结构层（无未来函数、保持画布清爽）**：
     - 外部结构（左 4 + 右 2 确认）：维护未扫荡的外部流动性池（BSL 前高 / SSL 前低）用于流动性扫荡检测、外部 **BOS** 结构突破与动态 **DOL** 止盈目标。
     - 内部结构（左 2 + 右 2 确认）：在发生流动性扫荡后，快速精准识别反向突破内部关键结构位的 **MSS（市场结构转变）**。
     - **Liquidity Sweep（流动性扫荡）**：支持单根及双根影线刺破前高/前低并收回区间内的流动性扫荡识别，图表以克制的短虚线 + 极点 `×` 标记展示，不绘制冗余 Order Block 框。
   - **两大高确定性核心买卖点模型（直接复用现有 FVG / IFVG 状态机）**：
     - **ICT 2022 模型（Sweep → MSS + 位移 FVG → 回踩确认）**：扫荡外部流动性后出现 MSS 并在位移腿内形成同向 FVG，价格回踩该 FVG 且满足折价/溢价区（50%）约束并收出顺势确认 K 线时触发 `2022` 信号。
     - **Sweep + IFVG 反转模型**：扫荡流动性后反向收盘强力穿透对侧有效 FVG 翻转为 IFVG，强位移当根即时触发或首次回踩 IFVG 企稳不破时触发 `IFVG` 信号；同根同向与 2022 共振时自动升级为 `2022+IFVG`。
   - **动态 DOL 交易计划 & Killzone 时段过滤**：
     - 止损锚定流动性扫荡极点 / 回踩极值外加 ATR 缓冲；目标位（DOL）优先指向对侧未扫荡的外部流动性池（`DOL前高`/`DOL前低`），次选对侧未回补 FVG 边缘（`DOL缺口`），兜底位移等距测算（要求 `>= 1.5R`）。
     - 新增可选 **Killzone 时段过滤**（默认关闭），开启后仅在伦敦盘（07:00–10:00 UTC）与纽约盘（12:00–15:30 / 18:00–20:30 UTC）窗口内触发信号。
   - **缓存与防重叠**：新增 `SmcCache` 帧缓存，且与 PA 信号共用同一根 K 线同侧胶囊防重叠槽位。

2. **重构复用 FVG / IFVG 扫描并增加缓存（`src/chart/fvg.rs`）**
   - 抽离 `scan_fvgs_all` 供 FVG 绘制与 ICT/SMC 信号引擎共享同一套 FVG / IFVG 定义（补充 `start_idx` / `created_idx` / `end_idx` 因果索引）。
   - 新增 `FvgCache` 帧缓存，避免每帧重绘重复扫描 K 线。

3. **统一并优化策略盈亏比框交互（`src/chart/trade_plan.rs`、`src/chart/price_action.rs`、`src/chart/mod.rs`）**
   - PA 与 ICT/SMC 共用只读 `SignalTradePlan` 组件，彻底消除重复绘制代码。
   - **不可删除 / 不可拖拽**：独立于手动画线 `selected_id`，按 `Delete` / `Backspace` 不会删除，也不触发编辑弹窗。
   - **未选中精简 + 右上角常驻策略角标**：未选中时仅展示柔和无边框红绿色块、入场虚线及右上角小巧常驻策略角标（如 `PA · 20GB`、`ICT · 2022`、`ICT · IFVG`、`ICT · 共振`）。
   - **点击选中展开详情**：点击框体（支持鼠标点击及 Android 触控点击）高亮柔和边框并展开完整入场/止盈/止损价、涨跌幅百分比、目标依据与动态盈亏比（自动避让右上角角标避免重叠），再次点击、点空白或按 `Esc` 收起。

4. **配置持久化与指标菜单集成（`src/model.rs`、`src/app.rs`）**
   - `AppConfig` 新增 `smc: SmcConfig`（`#[serde(default)]` 兼容历史配置文件）。
   - 顶部「指标」下拉菜单新增 **ICT / SMC 信号** 手风琴分区，提供一键「同时显示 FVG / IFVG 缺口」快捷联动按钮，以及模型开关、BOS/MSS/Sweep 显示开关、折价/溢价过滤、Killzone 时段过滤、DOL 交易计划开关、三档 ATR 灵敏度及最大显示数量设置。

## 受影响模块

- `src/chart/smc.rs`（新增）
- `src/chart/trade_plan.rs`（新增）
- `src/chart/fvg.rs`
- `src/chart/price_action.rs`
- `src/chart/mod.rs`
- `src/model.rs`
- `src/app.rs`

## 验证结果

- `cargo fmt --all -- --check`：通过
- `cargo clippy --all-targets -- -D warnings`：零警告通过
- `cargo test --all-targets`：全部 52 项单元测试通过（含新增 ICT 2022、Sweep+IFVG、Killzone 窗口过滤及盈亏比框命中测试）

## PC / Android 适配说明

- **PC（Windows / macOS）**：鼠标悬停策略盈亏比框自动切换手型光标提示可点击展开详情，深浅双主题统一从 `ThemePalette` 取色。
- **Android（横屏 / 竖屏）**：策略盈亏比框点击命中区在触控模式（`touch_ui`）下自动放宽，点击即可切换详情展开/收起，无需悬停；顶部「指标」弹窗沿用自适应宽高滚动容器，纯 Rust 跨平台逻辑无新增系统依赖。

## 版本发布记录

- **2026-12-28 15:42 (+08:00)**：将项目版本号统一升级至 `1.2.6`（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`），推送并打标签 `v1.2.6` 触发 Release 发布。
