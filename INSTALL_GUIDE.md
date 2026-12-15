# Marble Face Unlock HAL — Easy Setup Guide

Welcome! This zip contains a custom **Face Unlock HAL** built in Rust for **Redmi Note 12 Turbo / POCO F5 (`marble`)** running ColorOS ports (tested on ColorOS / Android 17 in **SELinux Enforcing** mode).

---

## What Does It Do?

- **Ultra-fast Frame #1 unlock (~0.28–0.50 s total)**: Uses Megvii Face++ directly via its native C API + direct NV21 camera frames (4 ms detection, 53–71 ms full match + anti-spoof, 127 ms cold startup).
- **Strong photo & selfie protection**: Megvii's `fmp` anti-spoof blocks phone-screen selfies (99.9%+ attack score) while unlocking real faces on Frame #1 (0.1–3.7% attack score).
- **Zero library conflicts**: Only depends on stock `libc`, `libm`, `libdl`, and `liblog` — no `libc++_shared.so` or `libOpenCL.so` needed.
- **Eye-open check**: Respects the *"Require eyes to be open"* toggle in Face Settings.
- **Backup face support**: Lets you register a second (backup) face in Settings.
- **Safe for fingerprint**: Runs on sensor ID `1` so fingerprint (sensor ID `0`) is never touched.

---

## What's Inside This Zip?

```text
marble-face-hal-rom.zip
├── INSTALL_GUIDE.md              <- You are reading this!
├── system_ext/
│   ├── bin/marble-face-hal       <- The Face Unlock program (Rust binary)
│   ├── etc/init/marble-face-hal.rc  <- Tells Android to start it at boot
│   └── lib64/marble_face/        <- Megvii Face++ libs (3 .so files) + model_file + panorama_mgb
├── vendor/
│   └── etc/vintf/manifest/
│       └── android.hardware.biometrics.face-service.marble.xml  <- Registers Face HAL with Android
├── selinux/
│   └── marble_face_hal.cil       <- SELinux Enforcing permissions
├── src/ + Cargo.toml             <- Full Rust source code (if you want to edit/rebuild)
└── install_to_rom.sh             <- Auto-installer script for unpacked ROMs
```

> **Why are some files in `system_ext` instead of `vendor`?**
> Android blocks programs inside `/vendor` from using system camera libraries (`libcamera2ndk.so`, `libmediandk.so`). Putting the program in `system_ext` lets it open the front camera cleanly with zero hacks, while `vendor` only holds the tiny registration XML and SELinux rules.

---

## How to Install Into Your Unpacked ROM

### Option 1 — Automatic (Easiest)
If you have your unpacked ROM in `Projects/Unpacked` (with `system_ext/` and `vendor/` folders inside):

1. Unzip this archive.
2. Copy the `system_ext/` and `vendor/` folders straight into your unpacked ROM folder (`Projects/Unpacked/`), merging with existing folders.
   - Make sure `system_ext/bin/marble-face-hal` has executable permission (`chmod 0755`).
3. **Add SELinux rules (only needed once per `vendor` image)**:
   - Open `Projects/Unpacked/vendor/etc/selinux/vendor_file_contexts` and add this line at the bottom (if it's not already there):
     ```text
     /data/vendor/face(/.*)?    u:object_r:face_vendor_data_file:s0
     ```
   - Open `Projects/Unpacked/vendor/etc/selinux/vendor_sepolicy.cil` and paste everything from `selinux/marble_face_hal.cil` at the bottom.
4. Run your porting tool's **`fix_context_config.sh`** so permissions and SELinux labels are updated before repacking.
5. Repack **`system_ext.img`** and **`vendor.img`**, then flash (or test via DSU)!

### Option 2 — For Future ROM Updates (e.g., 17.0.1 → 17.0.2)
If you use `PortingTools/replace/`:
- Drop `system_ext/` and `vendor/` from this zip into `PortingTools/replace/`.
- Whenever you port a new ROM update, `PortingTools` copies them in automatically!
- As long as you keep your patched `vendor` image, you don't need to re-add the SELinux rules, and your saved face data (`/data/vendor/face/st_templates.bin`) stays intact across dirty flashes.

---

## How to Check If It's Working (Using ADB)

Plug your phone into your PC and run:

```bash
# 1. Check that the Face HAL is running
adb shell ps -AZ | grep marble-face-hal

# 2. Check that Android sees the Face service (should say "found")
adb shell service check android.hardware.biometrics.face.IFace/default

# 3. Watch live face unlock logs & speed
adb logcat -s MarbleFaceHal:*
```

---

## Quick Troubleshooting

- **Stuck on "Failed to add face data" in Enforcing mode?**
  Double-check that you pasted **all** lines from `selinux/marble_face_hal.cil` into `vendor/etc/selinux/vendor_sepolicy.cil` and repacked `vendor.img`.
- **Doesn't start at boot?**
  Make sure `system_ext/bin/marble-face-hal` is `0755` (`rwxr-xr-x`) and that you ran `fix_context_config.sh` before repacking `system_ext.img`.
- **"Add backup face" doesn't show up yet?**
  Reboot once after flashing so Android's `FaceService` reloads `maxEnrollmentsPerUser = 2`.

---

## Want to Edit & Rebuild the Rust Code?

```bash
rustup target add aarch64-linux-android
cargo build --release --target aarch64-linux-android
```

Your new binary will be at `target/aarch64-linux-android/release/marble-face-hal`.
