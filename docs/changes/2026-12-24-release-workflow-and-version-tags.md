# 2026-12-24 发布工作流统一与版本标签兼容优化

- **时间**：2026-12-24 10:57 (+08:00)

## 改动内容

1. **统一 Release 自动构建与上传流程**
   - 将版本化 Android APK（`My-Rust-TV-android-arm64.apk`）构建任务合并进 `.github/workflows/release.yml`，与 Windows 构建并行执行，由统一的 `release` 任务一并计算 `SHA256SUMS.txt` 并发布/更新 GitHub Release，消除原双 workflow 并发写入同一 Release 的竞态问题。
   - `.github/workflows/android.yml` 精简为仅负责 `main` 分支（及手动触发）的 `android-latest` 滚动测试版构建与发布。
2. **新增 PC 端独立免解压单文件 `.exe` 产物**
   - Windows x64 / x86 构建额外输出并上传独立单文件可执行程序 `My-Rust-TV-windows-x64.exe` 与 `My-Rust-TV-windows-x86.exe`（与原有 `-setup.exe` 安装包、`.zip` 绿色包一并发布并计入 `SHA256SUMS.txt`）。
3. **兼容大小写 `v*` / `V*` 版本标签**
   - `.github/workflows/release.yml` 同时监听 `v*` 与 `V*` tag，并在校验 `Cargo.toml` 版本时兼容剥离 `v` / `V` 前缀。
   - `src/updater.rs` 的 `parse_semver` 同步支持 `v` 与 `V` 前缀解析，并补充对应单元测试。
4. **修复阻塞发版 CI 的既有格式与 Clippy 问题**
   - 合并 `src/theme.rs` 中 `underline_tab` 重复的 `if / else if` 分支（修复 `clippy::if-same-then-else`）。
   - 执行 `cargo fmt --all` 修正 `src/app.rs` 与 `src/chart/ema.rs` 既有格式差异，确保 Release CI 检查直接通过。

## 受影响模块

- `.github/workflows/release.yml`
- `.github/workflows/android.yml`
- `src/updater.rs`
- `src/theme.rs`、`src/app.rs`、`src/chart/ema.rs`（发版 CI 检查修复）

## PC / Android 适配说明

- **PC（Windows）**：发版同时产出安装版（`*-setup.exe`）、免解压单文件版（`My-Rust-TV-windows-*.exe`）与绿色压缩包（`*.zip`）；桌面端内置更新检查兼容 `v*` 与 `V*` Release 标签。
- **Android**：`main` 分支继续自动滚动更新 `android-latest` 测试版；推送 `v*` / `V*` 标签时由 `release.yml` 使用同一套 NDK/Keystore 签名流程构建正式版 `My-Rust-TV-android-arm64.apk` 并统一归档至该版本 Release。

## 后续注意事项

- 发版前需确保根目录 `Cargo.toml` 的 `version` 与推送的 `vX.Y.Z` / `VX.Y.Z` 标签版本号一致（建议同步更新 `android/rust/Cargo.toml`）。

## 后续小改动记录

- **2026-12-24 11:01 (+08:00)**：将项目版本号统一升级至 `1.0.2`（`Cargo.toml`、`Cargo.lock`、`android/rust/Cargo.toml`、`android/app/build.gradle`、`installer/my-rust-tv.iss`、`scripts/install-desktop.sh`），准备发布 `v1.0.2` / `V1.0.2`。
