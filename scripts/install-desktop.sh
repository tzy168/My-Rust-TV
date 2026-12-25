#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "Error: This script is for macOS only. On Windows, use scripts/install-desktop.ps1." >&2
    exit 1
fi

SKIP_BUILD=0
LAUNCH=0
ARCH="auto"

usage() {
    cat <<'EOF'
Usage: bash ./scripts/install-desktop.sh [options]

Build My-Rust-TV for macOS (Apple Silicon / Intel), bundle My-Rust-TV.app,
install it into Applications, and create a Desktop icon shortcut.

Options:
  --arch <auto|arm64|x64|universal>  Target architecture (default: auto)
  --skip-build                       Skip cargo build and package existing binary
  --launch                           Launch My-Rust-TV after installation
  -h, --help                         Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        --launch)
            LAUNCH=1
            shift
            ;;
        --arch)
            if [[ $# -lt 2 ]]; then
                echo "Error: --arch requires a value (auto|arm64|x64|universal)." >&2
                exit 1
            fi
            ARCH="$2"
            shift 2
            ;;
        --arch=*)
            ARCH="${1#*=}"
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Error: Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

case "$ARCH" in
    auto|arm64|x64|universal) ;;
    aarch64) ARCH="arm64" ;;
    x86_64|intel) ARCH="x64" ;;
    *)
        echo "Error: Unsupported --arch value '$ARCH' (expected: auto, arm64, x64, universal)." >&2
        exit 1
        ;;
esac

for extra_bin in "$HOME/.cargo/bin" "/opt/homebrew/bin" "/usr/local/bin"; do
    if [[ -d "$extra_bin" && ":$PATH:" != *":$extra_bin:"* ]]; then
        export PATH="$extra_bin:$PATH"
    fi
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
APP_NAME="My-Rust-TV"
BIN_NAME="my-rust-tv"
BUNDLE_ID="com.myrusttv.app"
APP_VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "$REPO_ROOT/Cargo.toml")"
APP_VERSION="${APP_VERSION:-1.2.2}"

detect_native_arch() {
    local machine
    machine="$(uname -m)"
    if [[ "$machine" == "arm64" ]] || [[ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" == "1" ]]; then
        echo "arm64"
    elif [[ "$machine" == "x86_64" ]]; then
        echo "x64"
    else
        echo "Error: Unsupported macOS architecture: $machine" >&2
        exit 1
    fi
}

if [[ "$ARCH" == "auto" ]]; then
    ARCH="$(detect_native_arch)"
fi

HOST_TARGET=""
if command -v rustc >/dev/null 2>&1; then
    HOST_TARGET="$(rustc -vV | awk '/^host:/{print $2}')"
fi

ensure_build_tools() {
    if ! xcode-select -p >/dev/null 2>&1; then
        echo "Error: Xcode Command Line Tools not found. Run: xcode-select --install" >&2
        exit 1
    fi
    if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
        echo "Error: Rust toolchain not found. Install it first: https://rustup.rs/" >&2
        exit 1
    fi
}

ensure_rust_target() {
    local target="$1"
    if [[ "$target" == "$HOST_TARGET" ]]; then
        return 0
    fi
    if command -v rustup >/dev/null 2>&1; then
        if ! rustup target list --installed | grep -qx "$target"; then
            echo "Adding Rust target $target..."
            rustup target add "$target"
        fi
    else
        echo "Error: Target $target differs from host ($HOST_TARGET) and rustup was not found." >&2
        echo "Install rustup from https://rustup.rs/ or use --arch matching your host." >&2
        exit 1
    fi
}

target_bin_path() {
    local target="$1"
    if [[ "$SKIP_BUILD" -eq 1 && -f "$REPO_ROOT/target/$target/release/$BIN_NAME" ]]; then
        echo "$REPO_ROOT/target/$target/release/$BIN_NAME"
    elif [[ "$target" == "$HOST_TARGET" ]]; then
        echo "$REPO_ROOT/target/release/$BIN_NAME"
    else
        echo "$REPO_ROOT/target/$target/release/$BIN_NAME"
    fi
}

build_target() {
    local target="$1"
    ensure_rust_target "$target"
    if [[ "$target" == "$HOST_TARGET" ]]; then
        (cd "$REPO_ROOT" && MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}" cargo build --release)
    else
        (cd "$REPO_ROOT" && MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}" cargo build --release --target "$target")
    fi
}

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

if [[ "$SKIP_BUILD" -eq 0 ]]; then
    ensure_build_tools
    echo "[1/3] Building release binary (arch: $ARCH)..."
    case "$ARCH" in
        arm64)
            build_target "aarch64-apple-darwin"
            ;;
        x64)
            build_target "x86_64-apple-darwin"
            ;;
        universal)
            build_target "aarch64-apple-darwin"
            build_target "x86_64-apple-darwin"
            ;;
    esac
else
    echo "[1/3] Skipping cargo build (arch: $ARCH)..."
fi

case "$ARCH" in
    arm64)
        BUILT_BIN="$(target_bin_path "aarch64-apple-darwin")"
        ;;
    x64)
        BUILT_BIN="$(target_bin_path "x86_64-apple-darwin")"
        ;;
    universal)
        ARM_BIN="$(target_bin_path "aarch64-apple-darwin")"
        X64_BIN="$(target_bin_path "x86_64-apple-darwin")"
        if [[ ! -f "$ARM_BIN" || ! -f "$X64_BIN" ]]; then
            echo "Error: Universal binary requires both arm64 ($ARM_BIN) and x64 ($X64_BIN) builds." >&2
            exit 1
        fi
        BUILT_BIN="$TMP_DIR/$BIN_NAME"
        lipo -create "$ARM_BIN" "$X64_BIN" -output "$BUILT_BIN"
        ;;
esac

if [[ ! -f "$BUILT_BIN" ]]; then
    echo "Error: Release binary not found: $BUILT_BIN" >&2
    exit 1
fi

build_app_icon() {
    local out_icns="$1"
    local icon_src="$TMP_DIR/icon_base.png"

    if [[ -f "$REPO_ROOT/assets/icon.ico" ]] && xcode-select -p >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
        python3 - "$REPO_ROOT/assets/icon.ico" "$icon_src" <<'PY' || true
import struct, sys

ico_path, out_path = sys.argv[1], sys.argv[2]
with open(ico_path, "rb") as f:
    data = f.read()

if len(data) < 6:
    sys.exit(1)

_, ico_type, count = struct.unpack_from("<HHH", data, 0)
if ico_type != 1:
    sys.exit(1)

best_png = None
best_area = -1
for i in range(count):
    off = 6 + i * 16
    if off + 16 > len(data):
        break
    w, h, _, _, _, _, size, img_off = struct.unpack_from("<BBBBHHII", data, off)
    chunk = data[img_off:img_off + size]
    if chunk.startswith(b"\x89PNG\r\n\x1a\n"):
        area = (w or 256) * (h or 256)
        if area > best_area:
            best_area = area
            best_png = chunk

if best_png:
    with open(out_path, "wb") as f:
        f.write(best_png)
PY
    fi

    if [[ ! -s "$icon_src" && -f "$REPO_ROOT/assets/icon.png" ]]; then
        cp "$REPO_ROOT/assets/icon.png" "$icon_src"
    fi

    if [[ -s "$icon_src" ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
        local iconset_dir="$TMP_DIR/AppIcon.iconset"
        mkdir -p "$iconset_dir"
        for spec in \
            "16 icon_16x16.png" \
            "32 icon_16x16@2x.png" \
            "32 icon_32x32.png" \
            "64 icon_32x32@2x.png" \
            "128 icon_128x128.png" \
            "256 icon_128x128@2x.png" \
            "256 icon_256x256.png" \
            "512 icon_256x256@2x.png" \
            "512 icon_512x512.png" \
            "1024 icon_512x512@2x.png"; do
            local size="${spec%% *}"
            local name="${spec#* }"
            sips -z "$size" "$size" "$icon_src" --out "$iconset_dir/$name" >/dev/null
        done
        iconutil -c icns "$iconset_dir" -o "$out_icns"
    fi
}

if [[ -w "/Applications" ]]; then
    INSTALL_DIR="/Applications"
else
    INSTALL_DIR="$HOME/Applications"
    mkdir -p "$INSTALL_DIR"
fi
INSTALL_APP="$INSTALL_DIR/${APP_NAME}.app"

echo "[2/3] Bundling and installing to $INSTALL_APP ..."
STAGE_APP="$TMP_DIR/${APP_NAME}.app"
mkdir -p "$STAGE_APP/Contents/MacOS" "$STAGE_APP/Contents/Resources"

cp "$BUILT_BIN" "$STAGE_APP/Contents/MacOS/$BIN_NAME"
chmod +x "$STAGE_APP/Contents/MacOS/$BIN_NAME"

build_app_icon "$STAGE_APP/Contents/Resources/AppIcon.icns"

cat > "$STAGE_APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleDisplayName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleVersion</key>
    <string>${APP_VERSION}</string>
    <key>CFBundleShortVersionString</key>
    <string>${APP_VERSION}</string>
    <key>CFBundleExecutable</key>
    <string>${BIN_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

if pgrep -x "$BIN_NAME" >/dev/null 2>&1; then
    echo "Stopping running $APP_NAME instance before updating..."
    pkill -x "$BIN_NAME" || true
    sleep 0.4
    if pgrep -x "$BIN_NAME" >/dev/null 2>&1; then
        pkill -9 -x "$BIN_NAME" || true
        sleep 0.2
    fi
fi

rm -rf "$INSTALL_APP"
mv "$STAGE_APP" "$INSTALL_APP"
xattr -cr "$INSTALL_APP" 2>/dev/null || true

if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$INSTALL_APP" >/dev/null
fi

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [[ -x "$LSREGISTER" ]]; then
    "$LSREGISTER" -f "$INSTALL_APP" >/dev/null 2>&1 || true
fi

echo "[3/3] Creating Desktop icon shortcut..."
DESKTOP_DIR="$HOME/Desktop"
DESKTOP_LINK="$DESKTOP_DIR/${APP_NAME}.app"
mkdir -p "$DESKTOP_DIR"
if [[ -L "$DESKTOP_LINK" ]]; then
    rm -f "$DESKTOP_LINK"
elif [[ -e "$DESKTOP_LINK" ]]; then
    rm -rf "$DESKTOP_LINK"
fi
ln -s "$INSTALL_APP" "$DESKTOP_LINK"

echo "Installed! Double-click '${APP_NAME}' on your Desktop (or in $INSTALL_DIR) to launch."

if [[ "$LAUNCH" -eq 1 ]]; then
    open "$INSTALL_APP"
fi
