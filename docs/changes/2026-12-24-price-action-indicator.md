# 2026-12-24 新增 Al Brooks Price Action 指标（H1/H2、L1/L2 与突破回调 BO/BP）

- **时间**：2026-12-24 15:48 (+08:00)

## 改动内容

1. **新增 Al Brooks Price Action 核心识别与渲染模块（`src/chart/price_action.rs`）**
   - **EMA20 趋势背景过滤（默认开启）**：复用 `ema::compute_ema(candles, 20)` 与 Wilder `ATR(14)`，基于近 10 根收盘相对 EMA20 的占比及 EMA20 斜率判定多/空趋势方向，面向 `5m / 15m / 1h` 周期过滤逆势噪声。
   - **H1 / H2 & L1 / L2 逐根回调计数状态机**：支持顺势两腿回调识别（无未来函数），当 `H2 / L2` 回踩贴近 EMA20 时自动标注 `H2·E` / `L2·E` 突出提示；次要信号 `H1 / L1` 采用轻量化呈现并在低缩放倍率下自动隐藏。
   - **突破回调（BO / BP）结构识别**：基于因果 Swing High/Low（左 5 根 + 右 2 根）检测强趋势 K 线有效突破，追踪回踩测试突破位/EMA20 后的顺势恢复确认 `BP`；假突破自动剔除，支持展示待回踩的活跃突破参考虚线。
   - **热路径零重复计算与视觉防重叠**：新增 `PriceActionCache` 按 K 线首尾及配置快照缓存计算结果，缩放拖拽画布时零重算开销；同 K 线同侧多信号（如 `H2` 与 `BP` 重合）自动垂直错位排布；明暗双主题均从 `ThemePalette` 派生高对比配色。
2. **接入图表管线、配置持久化与顶部工具栏 UI**
   - `src/chart/mod.rs`：接入 `PriceActionCache` 与 `draw_price_action` 渲染层。
   - `src/model.rs`：`AppConfig` 新增 `pa: PriceActionConfig`（带 `#[serde(default)]` 向后兼容旧配置文件）。
   - `src/app.rs`：顶部工具栏在 `EMA` 右侧新增 `PA` 药丸开关与参数下拉菜单，支持子结构独立开关、ATR 过滤强度（宽松/标准/严格）、最大显示数量设置，并在开启 EMA20 过滤但未展示 EMA20 时提供「同时显示 EMA20 均线」一键联动按钮。
3. **单元测试覆盖**
   - 新增 5 项 `price_action` 单元测试（多头 `H1/H2`、空头 `L1/L2`、突破回调 `BO/BP`、假突破过滤、结果缓存复用）及 `AppConfig` 向后兼容断言。

## 受影响模块

- `src/chart/price_action.rs`（新增）
- `src/chart/mod.rs`
- `src/model.rs`
- `src/app.rs`

## PC / Android 适配说明

- **PC（Windows / macOS）**：顶部工具栏 `PA` 按钮与下拉菜单支持完整悬停提示与点击交互，标签渲染与图表缩放/平移平滑同步。
- **Android（横屏）**：沿用紧凑 `pill_button("PA")` + 下拉弹窗，所有核心配置均可通过点击/触摸直接操作，不依赖 hover；本次改动不涉及平台特定 API 或新依赖，仅使用跨平台 `egui` 绘制与纯 Rust 计算逻辑。

## 后续注意事项

- 二期可在 `src/chart/price_action.rs` 复用同一套 ATR 自适应 Swing 引擎，继续扩展双顶/双底（DT/DB）与楔形三推反转（Wedge 1-2-3）结构。

## 后续小改动记录

- **2026-12-24 15:54 (+08:00)**：修复空心 K 线比实心 K 线偏宽的问题（`src/chart/render.rs`）。`egui 0.29` 的 `rect_stroke` 默认居中描边会向外扩张半个线宽；现统一空心边框线宽为 `1.0px` 并向内收缩 `0.5px` 绘制，同时将空心最小实体高度阈值调整为 `3.0px`，确保空心阳线外轮廓与实心 K 线严格等宽等高且内部留白清晰。
- **2026-12-24 15:57 (+08:00)**：将项目版本号统一升级至 `1.1.0`（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`），发布 `v1.1.0`。
- **2026-12-24 16:20 (+08:00)**：在 `PA` 指标中新增最新主信号（`H2 / H2·E / L2 / L2·E / BP`）的**参考入场 / 止损 / 目标位（Entry / SL / TP）可视化叠加层**（`src/chart/price_action.rs`、`src/chart/mod.rs`、`src/app.rs`）：自动基于回调/回踩结构极值留 `0.15 * ATR` 缓冲生成止损位、按可选盈亏比（`1:1.5 / 1:2 / 1:3`）计算目标位，并实时追踪是否已止盈或已止损，支持在 `PA` 下拉菜单中一键开关。
- **2026-12-24 16:22 (+08:00)**：将项目版本号统一升级至 `1.1.1`（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`），发布 `v1.1.1`。
