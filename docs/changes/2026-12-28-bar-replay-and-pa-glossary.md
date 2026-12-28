# 2026-12-28 K 线回放复盘与 Price Action 术语速查（v1.3.0）

- **时间**：2026-12-28 16:00 (+08:00)

## 改动内容

1. **新增 K 线回放功能（Bar Replay）**
   - 顶部工具栏新增「回放」入口，支持进入选点预览模式（强调色竖直截断虚线 + 右侧暗色蒙层 + 顶部操作横幅）或一键随机历史起点盲测。
   - **零未来函数泄漏**：回放激活期间直接向 `render_chart` 传入截断切片 `&candles[..=cursor_idx]`，确保 EMA20 及所有既有指标（PA、FVG、ICT/SMC）严格基于当前已回放 K 线计算。
   - **游标防漂移**：同时记录 `cursor_idx` 与 `cursor_ts_ms`，当用户向左拖拽加载更早历史 K 线（`prepend`）时自动二分对齐游标。
   - **独立内存画布**：完整复用左侧 7 种画线工具（指针、水平线、趋势线、矩形、做多/做空盈亏比框、测距尺）、OHLC 磁吸、撤销/重做、右键编辑与移动端触控操作条；画线隔离在独立 `DrawingStore::new_empty()` 中，退出回放自动恢复实盘画线，不污染 `drawings.json`。
   - **EMA20 自动联动与 PA 对答案闭环**：进入回放自动保存原 `EmaConfig` 并确保启用 EMA20；底部悬浮控制条支持重选起点、逐根步进/回退（`←`/`→`，`Shift` 一次 5 根）、自动播放/暂停（`Space`）、`0.5x~8x` 倍速循环、交互进度条拖拽跳转、快捷 `EMA` / `PA` 开关及随机起点。
   - **实盘安全隔离**：回放期间自动收起并禁用实盘交易面板，隐藏实盘持仓/挂单线；切换币种或周期时自动安全退出回放并恢复原配置；退出回放后无缝恢复实时行情。
2. **新增 Price Action 术语速查（Al Brooks & 方方土体系）**
   - 新增纯本地静态词库（68 个精选词条），涵盖 7 大分类：市场周期、K 线信号、数 K 回调、反转形态、缺口测量、仓位数学、方方土口诀。
   - 每条词条结构化展示英文全称、缩写徽标、中文标准译名、方方土常用叫法/别名、核心定义、详细原理解析、图表识别特征（结合 K 线与 EMA20）、实战要点与新手避坑，以及可点击跳转的关联术语链（支持浏览历史返回）。
   - 支持中/英/缩写/别名/正文多关键词实时模糊搜索与分类筛选，并复用 `tv_pasteable_input_field` 保证 Android 端可粘贴关键词。
   - 桌面端停靠右侧抽屉（宽 `360px`）与图表同屏对照，支持 `Ctrl+G` / `Cmd+G` 快捷键；与实盘交易面板互斥展开，保证主图视野充裕。
3. **版本升级至 `1.3.0`**
   - 同步更新 `Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh` 至 `1.3.0`，并推送标签 `v1.3.0` 触发 Release 发布。

## 受影响模块

- `src/replay.rs`（新增）：回放状态机、游标防漂移、随机起点、自动播放与悬浮控制条
- `src/glossary.rs`（新增）：68 条中英术语词库、多关键词排序搜索与响应式抽屉/弹层 UI
- `src/drawing.rs`：新增 `DrawingStore::new_empty()` 避免内存画布 ID 冲突
- `src/chart/ema.rs`：新增 `EmaConfig::ensure_ema20_enabled()` 及单元测试
- `src/chart/render.rs`：`draw_ohlc_hud` 回放态增加「回放」徽标
- `src/chart/mod.rs`：支持选起点截断预览蒙层、回放右轴标签（移除无效每秒倒计时重绘）并透出 `plot_rect` / `touch_bottom_bar_visible`
- `src/theme.rs`：新增回放、术语书本、播放/暂停、步进、剪刀选点、随机洗牌矢量图标
- `src/app.rs`、`src/lib.rs`：注册模块、接入顶部入口/快捷键、画布路由与数据流隔离
- `Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`

## PC / Android 适配说明

- **PC（Windows / macOS）**：顶部工具栏展示图标 + 「回放」/「术语」文字按钮；术语面板以右侧停靠抽屉同屏显示；完整支持 `Ctrl+G`/`Cmd+G`、`Space`、`←`/`→`、`Shift+←/→`、`Esc` 等快捷键。
- **Android（横/竖屏）**：窄屏/竖屏顶部栏自动收束为紧凑图标按钮；术语面板自动切换为带遮罩居中弹窗并复用 `tv_pasteable_input_field` 支持粘贴；回放控制条自动隐藏时间戳与进度滑块保持触控清晰，并在底部弹出选中画线快捷条时自动上移避让。

## 验证结果

- `cargo fmt --all -- --check`：通过
- `cargo clippy --all-targets -- -D warnings`：通过（零警告）
- `cargo test --all-targets`：60 passed, 0 failed（含新增 `replay` 5 项、`glossary` 2 项、`ema::test_ensure_ema20_enabled` 1 项单元测试）
