# AGENTS.md

**English** | [中文](AGENTS_ZH.md)

This file defines the development and collaboration guidelines for the **My-Rust-TV** repository. All AI agents must follow these conventions before making changes.

## Project Overview

**My-Rust-TV** is a lightweight **Binance USD-M Perpetual Futures** charting, drawing, and trading client built with Rust and `eframe`/`egui`, supporting both **Desktop (Windows / macOS)** and **Mobile (Android `arm64-v8a`, landscape)**.

### Core Structure

- `src/app.rs`: Main application state, top bar, left drawing rail, symbol search/settings/about modals, and toast notifications
- `src/theme.rs`: `ThemePalette` (Dark / Light themes), `apply_egui_theme`, shared UI widgets, and vector icon painters
- `src/chart/`: Candlestick chart rendering, mouse/keyboard & touch interaction (`touch_ui`), popups, and technical indicators (EMA, FVG/IFVG)
- `src/trade_panel.rs`: Order ticket panel, positions/orders bottom drawer, and trading forms
- `src/trading/` & `src/binance.rs`: Binance REST / WebSocket clients, proxy support, trading protocol, and platform credential storage
- `src/clipboard.rs` / `src/updater.rs` / `src/model.rs` / `src/drawing.rs` / `src/transform.rs`: Clipboard bridge, update checker, config/data models, drawing persistence, and coordinate transforms
- `android/`: Native Android shell (`MainActivity.java`, landscape `AndroidManifest.xml`) and Rust `cdylib` bridge crate (`android/rust/`)

---

## Core Development Principles

### 1. Always Account for Both Desktop (PC) and Mobile (Android)

- **Conditional compilation & platform capabilities**: Whenever changing dependencies, networking/TLS, secure storage, clipboard, windowing, or update logic, verify both `#[cfg(target_os = "android")]` and `#[cfg(not(target_os = "android"))]` (as well as `windows` / `macos`) branches so all platforms compile cleanly and behave consistently.
- **Dual input models (mouse/keyboard & touch)**:
  - **Desktop**: Keep keyboard shortcuts, hover states/tooltips, scroll-wheel and trackpad zoom/pan smooth and complete.
  - **Mobile (Android landscape)**: Never hide core actions behind hover; account for `touch_ui` / `touch_mode` with touch-friendly hit targets, drag handles, and magnet radii; consider soft-keyboard behavior (`adjustResize`) and mobile clipboard pasting (prefer reusing `tv_pasteable_input_field`).
- **Responsive layout across viewports**: Desktop windows (default `1440×860`, min `900×560`) and phone landscape screens differ significantly. Size and constrain top bars, side panels, drawers, modals, and forms using `ctx.screen_rect()` with compact fallbacks to prevent overflow, chart occlusion, or clipped text.
- **Platform-accurate copy**: Differentiate user-facing copy for Windows, macOS, and Android when referencing credential stores, data paths, update flows, or controls.

### 2. Keep Code Concise Without Compromising Functionality or Performance

- **Minimal changes & anti-over-engineering**: Modify only the files and lines required for the current task. Do not refactor unrelated logic or introduce unnecessary abstractions, wrapper types, or redundant state synchronization for single-use cases.
- **Prefer reuse & straightforward logic**: Choose the simplest, clearest implementation. Reuse or consolidate common buttons, inputs, tabs, and icons in `src/theme.rs` instead of duplicating UI boilerplate.
- **Protect immediate-mode performance**: `egui` redraws every frame. Never trade away performance on hot paths (especially `src/chart/render.rs` and per-frame `update`) by introducing extra heap allocations, clones, full scans, or blocking main-thread IO. Keep network requests and disk writes asynchronous or debounced.
- **Self-review diff**: Before finishing, review the diff to remove unused imports, dead code, and redundant defensive checks.

### 3. UX-First Styling: Clean, Rounded, Refined, Restrained, Well-Laid-Out

- **User experience first**: The candlestick chart is always the visual centerpiece. Keep auxiliary panels, overlays, and toasts lightweight and unobtrusive; ensure immediate, consistent visual feedback across hover, selected, focused, disabled, loading, and error states.
- **Clean & rounded**: Maintain crisp visual clarity with soft, harmonious corner radii and subtle borders/shadows across cards, buttons, inputs, popups, and modals. Avoid harsh edges or visual clutter.
- **Refined aesthetic & restrained color usage**:
  - Always pull colors from `ThemePalette` and ensure legible contrast and cohesion in both **Dark and Light themes**. Avoid scattering arbitrary hardcoded colors in business code.
  - Stick to low-saturation neutral surfaces with a single primary emphasis color (`accent`). Reserve semantic colors (`bull`, `bear`, `warning`) strictly for market data, position direction, and critical risk prompts to prevent visual fatigue.
- **Well-balanced layout**: Keep hierarchy, grouping, alignment, whitespace, and spacing consistent. Avoid cramped clusters or awkward empty gaps on both desktop and Android landscape screens.

### 4. Right-Sized Verification (Avoid Over-Validating)

- **Docs / plain text / comment-only changes**: Skip build, Clippy, and test checks.
- **Small changes** (copy tweaks, minor local styling adjustments, obvious single-point edits): Skip full verification; run minimal checks (e.g., `cargo check`) only when needed, or skip if clearly safe.
- **Standard feature, logic, or cross-platform changes**: Run full `fmt` / `clippy` / `test` verification as appropriate.

### 5. Maintain Markdown Change Records (in Chinese)

- **Major features / significant changes**: Create a dedicated Markdown document under `docs/changes/` named `YYYY-MM-DD-<short-slug>.md` (e.g., `2026-04-20-ema-indicator.md`).
- **Small changes / routine tweaks**: Do not create a separate file; **append** an entry to the end of the most recent major change document (e.g., under a `## 后续小改动记录` section) with the date/time and a concise summary. If `docs/changes/` has no documents yet, create the initial file using the format above.
- **Language & content**: **Write all change record documents in Chinese.** Clearly record the **date/time**, added features or modifications, affected modules, PC / Android adaptation details, and any follow-up notes concisely for easy traceability.

---

## Verification & Commit Conventions

For regular code changes, use the following checks (aligned with `.github/workflows/ci.yml`); for docs and small edits, follow Principle 4:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

- When modifying `#[cfg(target_os = "android")]` code, dependencies, or `android/`, also verify Android compilation locally if the `aarch64-linux-android` target is installed, or explicitly note the Android-side impact in your summary.
- Write Git commit messages in **Chinese** (conventional prefixes such as `feat:`, `fix:`, `refactor:`, `style:`, `docs:` are welcome).
- Keep `AGENTS.md` and `AGENTS_ZH.md` in sync whenever repository guidelines are updated.
