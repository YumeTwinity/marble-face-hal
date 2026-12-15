# marble-face-hal

Rust Android AIDL V5 Face Unlock HAL (`android.hardware.biometrics.face.IFace/default`) for Redmi Note 12 Turbo / POCO F5 (`marble`). Built for ColorOS / Oplus ports and tested on ColorOS Android 17 (SDK 37) with SELinux Enforcing.

Calls Megvii Face++ (`libMegviiUnlock.so` + `libFaceDetectCA.so` + `libmegface.so`) directly through its C vtable (`mg_unlock`) with raw NV21 frames from Camera2 NDK. No Java app, no JNI wrapper, no Xposed, and no `framework.jar` patches.

## What works

- Native AIDL V5 (`IFace`, `ISession`, `ISessionCallback`, `ICancellationSignal`) directly over `libbinder_ndk.so`, zero external Rust crates (~361 KB stripped binary)
- Direct Camera2 NDK `YUV_420_888` -> NV21 copy (`~0.25 ms/frame`) with `angle=90` first-try detection (`~4 ms`), `53-71 ms` full Frame #1 match + anti-spoof, `~280-500 ms` total unlock including camera open, `~127 ms` cold HAL startup
- Runs on big CPU cores (`bigCpuCore=4`), no `libc++_shared.so`, no `libOpenCL.so`, no TFLite
- Built-in Megvii `fmp` anti-spoof (blocks phone screen selfies while unlocking real faces on Frame #1)
- Wide `+/-45` deg pitch/yaw tolerance, `[15, 30]` FPS + `FAST` noise reduction for dark rooms
- ColorOS "Require eyes to be open" toggle (`eyeStatus`), backup face support (`maxEnrollmentsPerUser=2`, `sensorId=1`), and live `ANativeWindow` enroll preview
- SELinux Enforcing (`u:r:hal_face_oplus:s0`), CIL rules included

## Layout

```text
src/
  main.rs          entry point & binder threadpool
  aidl_face.rs     IFace / ISession / ICancellationSignal AIDL V5
  binder_ffi.rs    libbinder_ndk + libnativewindow FFI
  camera.rs        Camera2 NDK 640x480 -> NV21
  recognizer.rs    Megvii C vtable wrapper + template metadata
  log.rs           logcat (tag: MarbleFaceHal)
  crt.rs           aarch64 _start -> __libc_init shim
megvii_libs/       libmegface.so, libMegviiUnlock.so, libFaceDetectCA.so, model_file, panorama_mgb
sysroot/           NDK stub libs + rust-lld linker wrapper
rom_overlay/       init rc, VINTF manifest, marble_face_hal.cil
install_to_rom.sh  copies everything into an unpacked ROM
```

## Build

Needs Rust with the Android aarch64 target (`rustup target add aarch64-linux-android`), `rust-lld` (or `ld.lld`), and Python 3:

```bash
cargo build --release --target aarch64-linux-android
```

Binary outputs to `target/aarch64-linux-android/release/marble-face-hal`.

## Install into an unpacked ROM

```bash
./install_to_rom.sh /path/to/unpacked_rom
```

Then update `fs_config` / `file_contexts` (e.g. `fix_context_config.sh`) and repack `system_ext.img` (and `vendor.img` on first install).

Files installed:
- `system_ext/bin/marble-face-hal` (`0755`)
- `system_ext/lib64/marble_face/{libmegface.so, libMegviiUnlock.so, libFaceDetectCA.so, model_file, panorama_mgb}` (`0644`)
- `system_ext/etc/init/marble-face-hal.rc` (`0644`)
- `vendor/etc/vintf/manifest/android.hardware.biometrics.face-service.marble.xml` (`0644`)
- `/data/vendor/face(/.*)?` context + `rom_overlay/marble_face_hal.cil` appended to `vendor/etc/selinux/`

## Checking on device

```bash
adb shell ps -AZ | grep marble-face-hal
adb shell service check android.hardware.biometrics.face.IFace/default
adb shell dumpsys face
adb logcat -s MarbleFaceHal:*
```

## Catching SELinux denials (Enforcing)

If camera open, enroll, or template saving fails on another ROM base in Enforcing mode, grab the `avc: denied` lines while reproducing:

```bash
# Check dmesg for hal_face_oplus denials
adb shell "su -c 'dmesg | grep -E \"avc:.*hal_face_oplus|hal_face_oplus.*avc\"'"

# Stream live denials while enrolling/unlocking
adb shell "su -c 'dmesg -w | grep \"avc: denied\"'"

# Some ROMs also log auditd messages to logcat
adb logcat -d | grep -E "avc:.*hal_face_oplus"
```

Convert each denial (`scontext`, `tcontext`, `tclass`, `perm`) into a CIL rule in `vendor/etc/selinux/vendor_sepolicy.cil`:

```lisp
(allow hal_face_oplus <target_type> (<class> (<perm>)))
```

For platform types on SDK 32+ vendor images, add the version suffix (e.g. `_32_0`) to match `rom_overlay/marble_face_hal.cil`.

## Credits

- **YumeTwinity** - Rust AIDL V5 HAL, Camera2 NDK NV21 pipeline, ColorOS port & SELinux policy
- [null-dev/UniversalAuth](https://github.com/null-dev/UniversalAuth) & PixelExperience - Megvii backend reference
- [Danda420/FaceUnlock-camera2](https://github.com/Danda420/FaceUnlock-camera2) - Camera2 NV21 & sensor orientation reference
- Motorola / Megvii - Face++ native libs & model
