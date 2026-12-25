# 2026-12-26 移除做多做空盈亏图边框 & 优化 PA 推荐信号与动态盈亏比

- **时间**：2026-12-26 00:35 (+08:00)

## 改动内容

1. **移除做多 / 做空盈亏图矩形边框（`src/chart/render.rs`）**
   - 移除 `DrawingKind::PositionBox` 绘制止盈 / 止损色块时的 `rect_stroke` 描边，仅保留柔和半透明填充色块与入场参考线，整体视觉更干净通透（PA 交易计划色块本身亦无边框）。

2. **优化 PA 推荐做多 / 做空信号与动态盈亏比计算（`src/chart/price_action.rs`、`src/chart/mod.rs`、`src/app.rs`）**
   - **移除手动固定盈亏比**：删除 `PaRiskReward`（`1:1.5 / 1:2 / 1:3`）枚举及 `PriceActionConfig.risk_reward` 字段；旧版 `config.json` 含该字段时仍可通过 `#[serde(default)]` 无损反序列化兼容。
   - **结构驱动的动态目标位与盈亏比（零未来函数）**：
     - 因果采集最多 4 个最近确认的反向结构波段位（做多找上方 `Swing High`，做空找下方 `Swing Low`），使用固定大小数组零堆分配保存。
     - **20GB（20 根均线缺口）**：优先锚定前高 / 前低（`prior_extreme`）作为目标位；若前高 / 前低距离过近（`< 1.2R`），顺次切换至前阻 / 前撑或一倍等距测算（`Measured Move`）。
     - **BP（突破回调）**：优先尊重前方近距阻力 / 支撑位，否则取回踩 / 突破腿一倍等距测算目标。
     - **H2 / H2·E / L2 / L2·E**：优先锚定回调前波段极值（`leg_extreme`），若前方存在更近的有效阻力 / 支撑或前极值距离不足，则自动切换至前阻 / 前撑或回调等距测算。
     - 盈亏比 `rr_ratio` 根据最终目标价与结构止损实时自动推导，并约束在 `[1.2R, 4.0R]` 合理区间（超出上限封顶 `4.0R`，不足下限则过滤不推荐）。
   - **推荐信号质量过滤与共振升级**：
     - 新增信号 K 线质量校验（`is_plan_signal_bar_ok`）：按 `PaSensitivity`（宽松 / 标准 / 严格）过滤超大耗竭巨阳/巨阴、弱势收盘及止损风险过大的追高/杀跌信号，避免低质量噪声覆盖既有有效计划。
     - 统一封装 `try_update_candidate`，同根 K 线同向信号共振（如 `H2+BP`、`20GB+H2`、`20GB+BP`）自动合并并升级为高置信度 `[强]` 标识，同时在合理缓冲下保留更紧结构止损。
   - **图表标签与菜单同步**：
     - 图表目标标签自动展示目标依据与动态盈亏比（如 `TP 前高 2.5R · 163.1`、`TP 等距 1.4R · 134.6`、`已止盈 2.5R`），强共振入场标签附带 `[强]` 标识（避开潜在缺字的特殊符号）。
     - 顶部 `PA` 下拉菜单移除手动 `1:1.5 / 1:2 / 1:3` 按钮，改为简短提示「盈亏比按前高/前低/等距自动计算」。

3. **单元测试**
   - 更新 `test_latest_trade_plan_generated_for_h2_and_tracks_target_hit` 验证动态等距目标与盈亏比计算。
   - 新增 `test_dynamic_rr_rejects_weak_signal_and_targets_prior_extreme_for_20gb` 与 `test_dynamic_rr_caps_extreme_targets_and_rejects_low_rr`。

## 受影响模块

- `src/chart/render.rs`
- `src/chart/price_action.rs`
- `src/chart/mod.rs`
- `src/app.rs`

## PC / Android 适配说明

- **PC（Windows / macOS）**：移除盈亏盒边框与手动盈亏比按钮后界面更简洁；PA 设置弹窗悬停说明同步更新，深浅双主题均从 `ThemePalette` 取色。
- **Android（横屏 / 竖屏）**：PA 菜单更紧凑精简，标签避免使用可能缺字的特殊符号并沿用边界防裁剪绘制；改动均为纯 Rust + 跨平台 `egui`，无新增依赖或平台专有接口。

## 版本发布记录

- **2026-12-26 00:40 (+08:00)**：将项目版本号统一升级至 `1.2.3`（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`），推送并打标签 `v1.2.3` 触发 Release 发布。
