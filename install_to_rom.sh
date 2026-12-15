#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
UNPACKED="${1:-}"

if [ -z "$UNPACKED" ]; then
    echo "Usage: $0 /path/to/unpacked_rom"
    echo "Example: $0 ./Projects/Unpacked"
    exit 1
fi

BIN="$SCRIPT_DIR/target/aarch64-linux-android/release/marble-face-hal"
if [ ! -f "$BIN" ]; then
    echo "Binary not found: $BIN"
    echo "Build first with: cargo build --release --target aarch64-linux-android"
    exit 1
fi

if [ ! -d "$UNPACKED/system_ext" ] || [ ! -d "$UNPACKED/vendor" ]; then
    echo "Unpacked ROM directory must contain system_ext/ and vendor/: $UNPACKED"
    exit 1
fi

echo "==> Installing marble-face-hal binary into $UNPACKED/system_ext/bin/"
install -Dm0755 "$BIN" "$UNPACKED/system_ext/bin/marble-face-hal"

echo "==> Installing Megvii Face++ libraries & model into $UNPACKED/system_ext/lib64/marble_face/"
mkdir -p "$UNPACKED/system_ext/lib64/marble_face"
rm -rf "$UNPACKED/system_ext/lib64/marble_face"/*
for f in libmegface.so libMegviiUnlock.so libFaceDetectCA.so model_file panorama_mgb; do
    install -Dm0644 "$SCRIPT_DIR/megvii_libs/$f" "$UNPACKED/system_ext/lib64/marble_face/$f"
done

echo "==> Installing init rc into $UNPACKED/system_ext/etc/init/"
install -Dm0644 "$SCRIPT_DIR/rom_overlay/system_ext/etc/init/marble-face-hal.rc" \
    "$UNPACKED/system_ext/etc/init/marble-face-hal.rc"

echo "==> Installing VINTF manifest into $UNPACKED/vendor/etc/vintf/manifest/"
VINTF_DIR="$UNPACKED/vendor/etc/vintf/manifest"
mkdir -p "$VINTF_DIR"
for old_xml in "$VINTF_DIR"/android.hardware.biometrics.face-service*.xml; do
    [ -f "$old_xml" ] || continue
    if [ "$(basename "$old_xml")" != "android.hardware.biometrics.face-service.marble.xml" ]; then
        echo "    [WARN] Removing conflicting face VINTF manifest: $(basename "$old_xml")"
        rm -f "$old_xml"
    fi
done
install -Dm0644 "$SCRIPT_DIR/rom_overlay/vendor/etc/vintf/manifest/android.hardware.biometrics.face-service.marble.xml" \
    "$VINTF_DIR/android.hardware.biometrics.face-service.marble.xml"

VFC="$UNPACKED/vendor/etc/selinux/vendor_file_contexts"
if [ -f "$VFC" ]; then
    echo "==> Updating vendor_file_contexts (/data/vendor/face)"
    if ! grep -q '^/data/vendor/face(/.*)?' "$VFC"; then
        printf '\n/data/vendor/face(/.*)?                                                          u:object_r:face_vendor_data_file:s0\n' >> "$VFC"
    fi
else
    echo "    [SKIP] $VFC not found"
fi

VCIL="$UNPACKED/vendor/etc/selinux/vendor_sepolicy.cil"
if [ -f "$VCIL" ]; then
    echo "==> Updating vendor_sepolicy.cil"
    if ! grep -q '; Marble Rust Face Unlock HAL (AIDL V5)' "$VCIL"; then
        printf '\n' >> "$VCIL"
        cat "$SCRIPT_DIR/rom_overlay/marble_face_hal.cil" >> "$VCIL"
    fi
else
    echo "    [SKIP] $VCIL not found"
fi

echo "==> Done! Update fs_config/file_contexts (e.g. fix_context_config.sh) and repack system_ext.img & vendor.img."
