# 2026-12-31 阿布 PA 策略深化、信号原因查看、术语搜索输入修复与划线体验全面优化（v1.3.1）

- **时间**：2026-12-31 17:15 (+08:00)

## 改动内容

### 1. 优化 PA（价格行为）策略引擎并支持查看每个信号原因（依据 Al Brooks 课程）
- **阿布核心框架增强（`src/chart/price_action.rs`、`src/app.rs`、`src/model.rs`）**：
  - **市场周期与背景识别**：新增因果市场周期分类（紧通道 `TightChannel` / 宽通道 `BroadChannel` / 交易区间 `TradingRange` / 铁丝网 `Barbwire`）与高潮放量/均线乖离检测；在铁丝网纠结区自动拦截低胜率顺势追单计划。
  - **顺势回调扩展**：在 `H1/H2`、`L1/L2` 基础上新增 **H3 / L3 楔形牛熊旗**、**双底牛旗 / 双顶熊旗（Double Flag）** 识别以及突破跟随 K 线（Follow-Through）评估，并将质量加分反馈至动态盈亏比计划。
  - **经典反转形态引擎（`PriceActionConfig.show_reversals`，默认开启，`#[serde(default)]` 向下兼容）**：因果识别 **主要趋势反转（HL/LH MTR）**、**双底 / 双顶（DB / DT）**、**三推楔形反转（W3）** 与 **80% 区间假突破反转（FBO）**，按阿布交易者方程（Trader's Equation）对反转计划强制要求动态盈亏比 `>= 1.8R`（顺势计划 `>= 1.2R`）。
  - **每个信号点均附带结构化原因（`Arc<SignalReason>`）**：为 PA（H1/H2/H3/L1/L2/L3、BO/BP、20GB 蓄势/回踩/确认、MTR/DB/DT/W3/FBO）与 ICT/SMC（2022、IFVG、共振）的全部信号胶囊及交易计划生成包含「市场背景、触发逻辑、信号 K 线评估、风控与目标」的四段式中文解析，并关联对应 PA 术语 ID。
- **盈亏比框右上角 `!` 感叹号按钮与原因浮窗（`src/chart/trade_plan.rs`、`src/chart/mod.rs`、`src/chart/smc.rs`）**：
  - 点击选中 PA 或 ICT/SMC 信号盈亏比框后，右上角显示矢量绘制的圆形 `!` 感叹号按钮（使用主题强调色 `accent`，自动避让策略角标与 TP/SL 标签）；点击 `!` 弹出原因卡片，再次点击、点空白或按 `Esc` 收起。
  - 同时支持直接点击图表上任意单个 PA / ICT 信号胶囊弹出对应信号原因卡片，且卡片内置「查看对应术语解析 →」按钮一键跳转至 PA 术语速查详情。

### 2. 修复查询 PA 术语时输入框无法输入的问题
- **根本原因与修复（`src/theme.rs`、`src/glossary.rs`、`src/app.rs`）**：
  - **外框 padding 吞点击**：原 `tv_input_field` 将内边距写在 `Frame::inner_margin` 导致实际可点击 `TextEdit` 高度仅占外框一半，点击圆角框上下/边缘无法聚焦甚至失焦；重构为 `TextEdit::margin(...)` + `Frame::inner_margin(Margin::ZERO)` + `.min_size(Vec2::new(0.0, 28.0))`，使整个圆角输入框 100% 区域均可稳定聚焦。
  - **弹窗首帧 `sizing_pass` 丢焦点**：窄屏/竖屏 Modal 模式下 `egui::Window::anchor` 首帧为 `sizing_pass`，原先过早清空 `focus_search` 导致自动聚焦失效；改为 `if state.focus_search && !ui.is_sizing_pass()` 并在渲染 `TextEdit` 后调用实际 `input_resp.request_focus()`（同步修复品种搜索框同源问题）。
  - **容器布局与快捷键完善**：新增 `tv_pasteable_input_field_with_response` 返回真实 `TextEdit` `Response` 并统一使用 `Layout::top_down(Align::Min)`；桌面端侧栏新增非输入焦点态 `Esc` 关闭，且不干扰中文输入法（IME）候选取消。
  - 新增自动化回归测试 `test_glossary_search_input_focus_hitbox_modal_and_ime`，覆盖桌面侧栏自动聚焦、边缘点击 + 中文 IME `Preedit/Commit` 以及 Modal 首帧 `sizing_pass` 焦点保留。

### 3. 全面优化划线功能交互与视觉反馈
- **几何、磁吸与命中精度（`src/drawing.rs`）**：
  - **矩形升级 4 角控制点**：支持拖拽四个角独立调整矩形边界；钳制仓位盒右侧时间手柄避免向左拖穿反转。
  - **多 K 线 OHLC 磁吸**：`snap_to_ohlc` 升级为在光标像素容差内扫描附近多根 K 线的 OHLC（O(log N) 二分定位 + 邻域上限保护），缩放较小时也能精准吸附邻近影线高低点。
  - **命中优先级防遮挡**：按 `控制点(4) > 水平线/趋势线(3) > 矩形边框/仓位盒入场线(2) > 区域内部(1)` 优先拾取（已选中画线的控制点最高优先），彻底解决矩形/仓位盒内部线条无法选中的痛点。
  - 新增 `DrawingStore::duplicate` 复制能力并接入撤销/重做栈。
- **操作流与悬浮工具栏（`src/chart/mod.rs`、`src/chart/render.rs`、`src/chart/popup.rs`、`src/app.rs`、`src/theme.rs`）**：
  - **桌面端一步直拖 & 双击属性**：未选中状态下直接拖拽水平线、趋势线、矩形边框或仓位盒入场线即可自动选中并拖动（区域内部仍保持拖拽平移画布防误触）；双击画线直接打开属性弹窗，双击空白重置视图。
  - **水平线增强**：武装水平线工具时提供桌面端实时虚线 + 价格轴预览；拖拽水平线主体时同样支持 OHLC 磁吸。
  - **两点画线防误触**：将趋势线 / 矩形 / 测距尺拖动提交阈值提升至 `16px`（桌面）/ `22px`（触控），消除轻点抖动误画极短线段的问题。
  - **连续画线（保持绘图模式）**：左侧绘图栏新增「保持绘图模式」开关图标（`draw_stay_drawing_icon`），开启后画完一条继续保留当前工具，右键或 `Esc` 一键退出。
  - **样式记忆 & 实时反馈**：会话内自动记忆用户偏好的线条颜色/线宽/虚实线样式；新增悬停柔光高亮、绘制/拖拽期间涨跌幅与 K 线数实时浮标、选中仓位盒右轴 Entry/TP/SL 价标。
  - **PC / Android 统一选中画线悬浮工具栏**：选中任意画线后在画布底部居中展示紧凑圆角快捷栏（6 色预设、细/中/粗线宽循环、实线/虚线、工具专属开关「射线/延长/中轴/下单」、复制、锁定、属性、删除、关闭），并自动与 K 线回放控制条错位防重叠。

## 受影响模块

- `src/chart/price_action.rs`
- `src/chart/trade_plan.rs`
- `src/chart/smc.rs`
- `src/chart/mod.rs`
- `src/chart/render.rs`
- `src/chart/popup.rs`
- `src/drawing.rs`
- `src/glossary.rs`
- `src/theme.rs`
- `src/app.rs`
- `src/model.rs`

## 验证结果

- `cargo fmt --all -- --check`：通过
- `cargo clippy --all-targets -- -D warnings`：零警告通过
- `cargo test --all-targets`：全部 **67** 项单元测试通过（新增 PA 术语输入聚焦/热区/IME/Modal 回归测试、H3/铁丝网/MTR/Wedge/FBO 策略与原因测试、矩形四角手柄/多蜡烛磁吸/命中优先级/复制测试、盈亏比框 `!` 按钮命中测试）

## PC / Android 适配说明

- **PC（Windows / macOS）**：
  - 鼠标悬停盈亏比框 `!` 按钮、信号胶囊及画线自动切换语义光标（手型 / 抓手 / 移动），支持一步直拖、双击属性、滚轮缩放及连续画线模式；深浅双主题所有新增组件均从 `ThemePalette` 取色。
- **Android（横屏 / 竖屏）**：
  - 盈亏比框 `!` 按钮、信号胶囊与画线控制点在触控模式（`touch_ui`）下均自动放宽点击命中区，保留单指上提防遮挡偏移线与先点选后拖拽防误触策略；
  - 术语搜索框保留 `tv_pasteable_input_field_with_response` 粘贴按钮并修正容器布局与 Modal 焦点问题；选中画线悬浮工具栏在窄屏下自动启用横向滚动避免裁切；
  - 注：本机仅安装 `x86_64-pc-windows-gnu` 目标（未安装 `aarch64-linux-android` 交叉工具链），已人工逐项核验 `src/theme.rs`、`src/glossary.rs`、`src/drawing.rs`、`src/chart/mod.rs`、`src/app.rs` 中全部 `#[cfg(target_os = "android")]` 条件编译分支语法与类型一致性。

## 版本发布记录

- **2026-12-31 17:24 (+08:00)**：将项目版本号统一升级至 `1.3.1`（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`），推送至 `main` 并打标签 `v1.3.1` 触发 GitHub Actions Release 发布。
