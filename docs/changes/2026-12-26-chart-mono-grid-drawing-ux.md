# 2026-12-26 黑白 K 线配色、背景网格开关、无边框矩形、盈亏比选中显示与画线交互优化（v1.2.4）

- **时间**：2026-12-26 11:21 (+08:00)

## 改动内容

1. **多空盈亏比盒仅在选中时显示具体信息（`src/chart/render.rs`）**
   - 将 `DrawingKind::PositionBox` 的详情标签（方向 / `R:R` / TP / SL / 建议仓位）及 `calc_position_metrics` 计算移入 `if selected` 分支。
   - 未选中时仅展示干净的止盈 / 止损色块与入场参考线，降低多图叠加时的视觉噪声与每帧排版开销。

2. **矩形画线工具移除边框（`src/chart/render.rs`）**
   - 移除 `DrawingKind::Rectangle` 的 `rect_stroke` 描边，仅保留柔和半透明填充、可选 50% 中轴线与备注文字，与无边框做多 / 做空盈亏盒风格统一。

3. **K 线黑白配色切换与背景网格开关（`src/theme.rs`、`src/model.rs`、`src/chart/render.rs`、`src/chart/mod.rs`、`src/app.rs`）**
   - 新增 `CandleColorScheme`（`Color` / `Monochrome`）与 `CandleColors`，在 `ThemePalette::candle_colors` 中统一适配深浅双主题：
     - **白天主题 + 黑白**：经典白阳（炭黑描边，保证白底清晰）黑阴，成交量与实时价徽章同步为高对比灰阶。
     - **夜晚主题 + 黑白**：亮白阳线、冷灰阴线，成交量与实时价徽章同步为高对比灰阶；实时价徽章文字改用 `contrast_fg` 自适应深浅色，避免白底白字。
   - `AppConfig` 新增 `candle_color_scheme`（默认 `Color`）与 `show_grid`（默认 `true`），通过 `#[serde(default)]` 兼容旧版 `config.json`。
   - `draw_price_grid_and_axis` 与 `draw_time_grid_and_axis` 支持按 `show_grid` 开关绘制背景网格线（价格 / 时间坐标轴刻度始终保留）。
   - 在顶部「指标 → 图表显示」与「设置 → 图表与外观」两处均提供黑白 K 线配色与背景网格开关。

4. **优化画线画图工具交互，对齐 TradingView 按住拖放体验（`src/chart/mod.rs`）**
   - 使用 `primary_pressed` / `primary_released` 统一接管非指针工具的绘制手势：
     - **按住拖放（默认直觉）**：选中工具后在图表按下即刻确立起点并实时预览，松开即完成绘制并切回指针模式（同时选中新建图形）。
     - **兼容点击两点法**：轻点起点（移动距离小于阈值）后，趋势线 / 矩形 / 测距尺自动进入等待第二点模式，再次点击完成绘制。
     - **水平线与多空盈亏比**：支持单击快速放置默认尺寸，也支持按住拖动实时调整水平线价格或仓位盒宽度 / 止盈止损比例。
   - 非指针工具悬停绘图区时切换为 `Crosshair` 十字准星；绘制过程中右键取消当前工具并返回指针；`multi_touch` 时自动取消未完成的单指拖放避免误画。

5. **版本发布至 v1.2.4**
   - 统一更新 `Cargo.toml`、`Cargo.lock`（`my-rust-tv`）、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh` 至 `1.2.4`。

## 受影响模块

- `src/theme.rs`
- `src/model.rs`
- `src/chart/render.rs`
- `src/chart/mod.rs`
- `src/app.rs`
- 版本配置文件（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`）

## PC / Android 适配说明

- **PC（Windows / macOS）**：全面支持按住拖放与点击两点画线、十字准星提示与右键取消；设置面板与指标菜单双入口操作一致。
- **Android（横屏 / 竖屏）**：继续保留触控抬升偏移（`TOUCH_LIFT_Y`）与更宽松的拖放判定阈值（`10px` vs 桌面 `6px`），双指捏合缩放/平移自动取消未完成的绘制；顶栏不新增按钮，开关收纳入现有「指标」菜单与「设置」面板，竖屏不拥挤。改动均为纯 Rust + 跨平台 `egui`，无新增依赖或平台专有接口。
