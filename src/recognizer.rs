use std::ffi::{c_char, c_int, c_void, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;

use crate::camera::Nv21Frame;
use crate::{log_e, log_i};

const RTLD_NOW: c_int = 2;
const RTLD_GLOBAL: c_int = 0x100;

const MG_CONFIG_SIZE: usize = 0xe0;
const MG_FEATURE_SIZE: usize = 10000;
const MG_IMAGE_SIZE: usize = 40000;

// Exact LiteConfig byte offsets verified from libMegviiUnlock-jni-1.2.so
const CFG_OFF_COMP_DEVICE_TYPE: usize = 0x00;
const CFG_OFF_FACE_COMPARE_CB: usize = 0x50;
const CFG_OFF_EYE_OCCLUSION: usize = 0x5c;
const CFG_OFF_LIGHT: usize = 0x64;
const CFG_OFF_EYE_STATUS: usize = 0x68;
const CFG_OFF_BLURNESS: usize = 0x6c;
const CFG_OFF_COMPARE_BLURNESS: usize = 0x70;
const CFG_OFF_FACE_INTACT: usize = 0x74;
const CFG_OFF_YAW_LEFT: usize = 0x88;
const CFG_OFF_YAW_RIGHT: usize = 0x8c;
const CFG_OFF_PITCH_TOP: usize = 0x90;
const CFG_OFF_PITCH_DOWN: usize = 0x94;
const CFG_OFF_CMP_YAW_LEFT: usize = 0x98;
const CFG_OFF_CMP_YAW_RIGHT: usize = 0x9c;
const CFG_OFF_CMP_PITCH_TOP: usize = 0xa0;
const CFG_OFF_CMP_PITCH_DOWN: usize = 0xa4;
const CFG_OFF_BIG_CPU_CORE: usize = 0xa8;
const CFG_OFF_COMPARE_TYPE: usize = 0xc0;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

// libFaceDetectCA.so
type FnInitMockTee = unsafe extern "C" fn(*const c_char) -> c_int;
type FnAddFeature = unsafe extern "C" fn(*const u8, *mut c_int) -> c_int;
type FnRemoveFeature = unsafe extern "C" fn(c_int) -> c_int;
type FnGetFeatureCount = unsafe extern "C" fn() -> c_int;
type FnCaRelease = unsafe extern "C" fn() -> c_int;

// libMegviiUnlock.so
type FnInitDefaultConfig = unsafe extern "C" fn(*mut u8, u32, u32, u32, u32);
type FnMgInitHandle = unsafe extern "C" fn(*mut *mut c_void, *const c_char) -> c_int;
type FnMgInitAllWithPath =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, *const c_char) -> c_int;
type FnMgRelease = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnMgPrepare = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnMgPrepareWithPower = unsafe extern "C" fn(*mut c_void, u8) -> c_int;
type FnMgReset = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnMgCompare = unsafe extern "C" fn(
    *mut c_void,
    *const u8,
    c_int,
    c_int,
    c_int,
    c_int,
    c_int,
    *mut [c_int; 20],
) -> c_int;
type FnMgSaveFeature = unsafe extern "C" fn(
    *mut c_void,
    *const u8,
    c_int,
    c_int,
    c_int,
    c_int,
    *mut u8,
    *mut u8,
) -> c_int;
type FnMgSetDetectArea = unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int, c_int) -> c_int;
type FnMgSetLogLevel = unsafe extern "C" fn(c_int) -> c_int;
type FnMgSetConfig = unsafe extern "C" fn(*mut c_void, *const u8) -> c_int;

unsafe fn dlerr_str() -> String {
    let e = dlerror();
    if e.is_null() {
        "unknown dlopen error".to_string()
    } else {
        std::ffi::CStr::from_ptr(e).to_string_lossy().into_owned()
    }
}

unsafe fn load_sym<T>(lib: *mut c_void, name: &str) -> Result<T, String> {
    let cname = CString::new(name).unwrap();
    let ptr = dlsym(lib, cname.as_ptr());
    if ptr.is_null() {
        return Err(format!("dlsym({}) failed: {}", name, dlerr_str()));
    }
    Ok(std::mem::transmute_copy(&ptr))
}

#[inline]
fn read_i32(buf: &[u8], off: usize) -> i32 {
    i32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

#[inline]
fn write_i32(buf: &mut [u8], off: usize, v: i32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

#[inline]
fn read_f32(buf: &[u8], off: usize) -> f32 {
    f32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

#[inline]
fn write_ptr(buf: &mut [u8], off: usize, p: *const c_void) {
    buf[off..off + 8].copy_from_slice(&(p as usize as u64).to_le_bytes());
}

struct MegviiApi {
    _megface: *mut c_void,
    _ca: *mut c_void,
    _unlock: *mut c_void,
    handle: *mut c_void,
    face_compare_cb: *const c_void,

    add_feature: FnAddFeature,
    remove_feature: FnRemoveFeature,
    get_feature_count: FnGetFeatureCount,
    ca_release: FnCaRelease,

    init_default_config: FnInitDefaultConfig,
    mg_release: FnMgRelease,
    mg_prepare: FnMgPrepare,
    mg_prepare_with_power: FnMgPrepareWithPower,
    mg_reset: FnMgReset,
    mg_compare: FnMgCompare,
    mg_save_feature: FnMgSaveFeature,
    mg_set_detect_area: FnMgSetDetectArea,
    mg_set_config: FnMgSetConfig,
}

unsafe impl Send for MegviiApi {}

impl Drop for MegviiApi {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                let _ = (self.ca_release)();
                let _ = (self.mg_release)(self.handle);
                self.handle = ptr::null_mut();
            }
        }
    }
}

impl MegviiApi {
    fn init(lib_dir: &Path, store_dir: &Path, require_attention: bool) -> Result<Self, String> {
        let lib_dir_str = lib_dir.to_string_lossy();
        let store_dir_str = store_dir.to_string_lossy();
        log_i!("Loading Megvii Face++ Engine from {}...", lib_dir_str);

        unsafe {
            let load_lib = |name: &str| -> Result<*mut c_void, String> {
                let path = CString::new(format!("{}/{}", lib_dir_str, name)).unwrap();
                let h = dlopen(path.as_ptr(), RTLD_NOW | RTLD_GLOBAL);
                if h.is_null() {
                    Err(format!("dlopen {} failed: {}", name, dlerr_str()))
                } else {
                    Ok(h)
                }
            };

            let megface = load_lib("libmegface.so")?;
            let ca = load_lib("libFaceDetectCA.so")?;
            let unlock = load_lib("libMegviiUnlock.so")?;

            let init_mock_tee: FnInitMockTee = load_sym(ca, "initMockTeeHandler")?;
            let add_feature: FnAddFeature = load_sym(ca, "addFeature")?;
            let remove_feature: FnRemoveFeature = load_sym(ca, "removeFeature")?;
            let get_feature_count: FnGetFeatureCount = load_sym(ca, "getFeatureCount")?;
            let ca_release: FnCaRelease = load_sym(ca, "release")?;
            let face_compare_cb: *const c_void = load_sym(ca, "FaceCompare")?;

            let init_default_config: FnInitDefaultConfig =
                load_sym(unlock, "_mg_face_unlock_init_default_config")?;

            let vtable_ptr: *const *const c_void = load_sym(unlock, "mg_unlock")?;
            let internal_ptr: *const *const c_void = load_sym(unlock, "mg_unlock_internal")?;

            let slot = |idx: usize| -> *const c_void { *vtable_ptr.add(idx) };
            let islot = |idx: usize| -> *const c_void { *internal_ptr.add(idx) };

            let mg_init_handle: FnMgInitHandle = std::mem::transmute_copy(&slot(0));
            let mg_init_all_with_path: FnMgInitAllWithPath = std::mem::transmute_copy(&slot(2));
            let mg_release: FnMgRelease = std::mem::transmute_copy(&slot(8));
            let mg_prepare: FnMgPrepare = std::mem::transmute_copy(&slot(9));
            let mg_reset: FnMgReset = std::mem::transmute_copy(&slot(10));
            let mg_compare: FnMgCompare = std::mem::transmute_copy(&slot(11));
            let mg_save_feature: FnMgSaveFeature = std::mem::transmute_copy(&slot(12));
            let mg_set_detect_area: FnMgSetDetectArea = std::mem::transmute_copy(&slot(14));
            let mg_set_log_level: FnMgSetLogLevel = std::mem::transmute_copy(&slot(19));
            let _ = mg_set_log_level(0);

            let mg_set_config: FnMgSetConfig = std::mem::transmute_copy(&islot(1));
            let mg_prepare_with_power: FnMgPrepareWithPower = std::mem::transmute_copy(&islot(2));

            let c_store = CString::new(store_dir_str.as_ref()).unwrap();
            let rc_tee = init_mock_tee(c_store.as_ptr());
            log_i!("Megvii initMockTeeHandler({}) rc={}", store_dir_str, rc_tee);

            let mut handle: *mut c_void = ptr::null_mut();
            let rc_h = mg_init_handle(&mut handle, c_store.as_ptr());
            if rc_h != 0 || handle.is_null() {
                return Err(format!("mg_init_handle failed: rc={}", rc_h));
            }

            let api = Self {
                _megface: megface,
                _ca: ca,
                _unlock: unlock,
                handle,
                face_compare_cb,
                add_feature,
                remove_feature,
                get_feature_count,
                ca_release,
                init_default_config,
                mg_release,
                mg_prepare,
                mg_prepare_with_power,
                mg_reset,
                mg_compare,
                mg_save_feature,
                mg_set_detect_area,
                mg_set_config,
            };

            api.apply_config(require_attention, true);

            let model_path = CString::new(format!("{}/model_file", lib_dir_str)).unwrap();
            let pano_path = CString::new(format!("{}/panorama_mgb", lib_dir_str)).unwrap();
            let empty_str = CString::new("").unwrap();
            let rc_init = mg_init_all_with_path(
                api.handle,
                model_path.as_ptr(),
                pano_path.as_ptr(),
                empty_str.as_ptr(),
            );
            if rc_init != 0 {
                return Err(format!("mg_init_all_with_path failed: rc={}", rc_init));
            }

            // Full portrait frame detection area (640x480 rotated 270 -> 480x640)
            let rc_area = (api.mg_set_detect_area)(api.handle, 0, 0, 480, 640);
            let feat_cnt = (api.get_feature_count)();
            log_i!(
                "Megvii Face++ engine ready (detect_area rc={}, stored_features={})",
                rc_area,
                feat_cnt
            );

            Ok(api)
        }
    }

    fn apply_config(&self, require_attention: bool, log_defaults: bool) {
        unsafe {
            let mut cfg = [0u8; MG_CONFIG_SIZE];
            (self.init_default_config)(cfg.as_mut_ptr(), MG_CONFIG_SIZE as u32, 2, 0, 70);

            if log_defaults {
                log_i!(
                    "Megvii default cfg: dev={} bigCore={} eyeStatus={} eyeOcc={} light={} blur={} cmpBlur={} intact={} cmpType={} yaw=[{:.1},{:.1}] pitch=[{:.1},{:.1}] cmpYaw=[{:.1},{:.1}] cmpPitch=[{:.1},{:.1}]",
                    read_i32(&cfg, CFG_OFF_COMP_DEVICE_TYPE),
                    read_i32(&cfg, CFG_OFF_BIG_CPU_CORE),
                    read_i32(&cfg, CFG_OFF_EYE_STATUS),
                    read_i32(&cfg, CFG_OFF_EYE_OCCLUSION),
                    read_i32(&cfg, CFG_OFF_LIGHT),
                    read_i32(&cfg, CFG_OFF_BLURNESS),
                    read_i32(&cfg, CFG_OFF_COMPARE_BLURNESS),
                    read_i32(&cfg, CFG_OFF_FACE_INTACT),
                    read_i32(&cfg, CFG_OFF_COMPARE_TYPE),
                    read_f32(&cfg, CFG_OFF_YAW_LEFT),
                    read_f32(&cfg, CFG_OFF_YAW_RIGHT),
                    read_f32(&cfg, CFG_OFF_PITCH_TOP),
                    read_f32(&cfg, CFG_OFF_PITCH_DOWN),
                    read_f32(&cfg, CFG_OFF_CMP_YAW_LEFT),
                    read_f32(&cfg, CFG_OFF_CMP_YAW_RIGHT),
                    read_f32(&cfg, CFG_OFF_CMP_PITCH_TOP),
                    read_f32(&cfg, CFG_OFF_CMP_PITCH_DOWN),
                );
            }

            // Wire libFaceDetectCA::FaceCompare callback (mandatory for matching)
            write_ptr(&mut cfg, CFG_OFF_FACE_COMPARE_CB, self.face_compare_cb);
            // Use big CPU cores on Snapdragon 7+ Gen 2 for fastest inference
            write_i32(&mut cfg, CFG_OFF_BIG_CPU_CORE, 4);
            // Map ColorOS "Require eyes to be open" toggle to Megvii eyeStatus
            write_i32(&mut cfg, CFG_OFF_EYE_STATUS, if require_attention { 1 } else { 0 });
            // Allow dim/dark rooms without premature "too dark" rejection
            write_i32(&mut cfg, CFG_OFF_LIGHT, 0);
            // Keep Megvii default compareType (0 = MG_UNLOCK_COMPARE_ALL, uses model_file;
            // 1 = MG_UNLOCK_COMPARE_LIVE requires a non-empty panorama_mgb and returns rc=16 otherwise)
            write_i32(&mut cfg, CFG_OFF_COMPARE_TYPE, 0);
            // Note: Megvii factory defaults already allow cmpYaw=[-45, 45] & cmpPitch=[-45, 45]
            // (negative = top/left, positive = down/right). Keep those wide ±45° defaults.

            let rc = (self.mg_set_config)(self.handle, cfg.as_ptr());
            log_i!(
                "Megvii config applied (rc={}, require_attention={})",
                rc,
                require_attention
            );
        }
    }

    fn prepare(&self) {
        unsafe {
            let rc = (self.mg_prepare_with_power)(self.handle, 2); // HIGH power
            if rc != 0 {
                let _ = (self.mg_prepare)(self.handle);
            }
        }
    }

    fn reset(&self) {
        unsafe {
            let _ = (self.mg_reset)(self.handle);
        }
    }

    fn save_feature(&self, frame: &Nv21Frame) -> Result<i32, i32> {
        unsafe {
            let mut feat_buf = vec![0u8; MG_FEATURE_SIZE];
            let mut img_buf = vec![0u8; MG_IMAGE_SIZE];
            // Front camera sensor orientation 270 -> Megvii expects 90 (first-try 0.999998 conf)
            let mg_angle = (360 - frame.angle).rem_euclid(360);
            let rc = (self.mg_save_feature)(
                self.handle,
                frame.data.as_ptr(),
                frame.width as c_int,
                frame.height as c_int,
                mg_angle as c_int,
                -1,
                feat_buf.as_mut_ptr(),
                img_buf.as_mut_ptr(),
            );
            if rc != 0 {
                return Err(rc);
            }
            let mut megvii_id: c_int = 0;
            let rc_add = (self.add_feature)(feat_buf.as_ptr(), &mut megvii_id);
            if rc_add != 0 {
                log_e!("Megvii addFeature failed: rc={}", rc_add);
                return Err(rc_add);
            }
            log_i!("Megvii save_feature + addFeature OK: megvii_id={}", megvii_id);
            Ok(megvii_id)
        }
    }

    fn compare(&self, frame: &Nv21Frame) -> (i32, [i32; 20]) {
        unsafe {
            let mut scores = [0i32; 20];
            let mg_angle = (360 - frame.angle).rem_euclid(360);
            let rc = (self.mg_compare)(
                self.handle,
                frame.data.as_ptr(),
                frame.width as c_int,
                frame.height as c_int,
                mg_angle as c_int,
                -1,
                -1,
                &mut scores,
            );
            (rc, scores)
        }
    }

    fn remove_feature(&self, megvii_id: i32) {
        unsafe {
            let rc = (self.remove_feature)(megvii_id);
            log_i!("Megvii removeFeature({}) -> rc={}", megvii_id, rc);
        }
    }
}

#[derive(Clone)]
pub struct EnrolledFace {
    pub user_id: i32,
    pub enrollment_id: i32,
    pub megvii_id: i32,
}

pub enum AuthOutcome {
    Match(i32, [i32; 20]),
    NoMatch(i32, [i32; 20]),
}

pub struct FaceRecognizer {
    api: MegviiApi,
    pub enrolled: Vec<EnrolledFace>,
    pub require_attention: bool,
    pub require_diversity: bool,
    meta_path: PathBuf,
    features_path: PathBuf,
}

impl FaceRecognizer {
    pub fn load(lib_dir: &Path, store_dir: &Path) -> Result<Self, String> {
        let _ = fs::create_dir_all(store_dir);

        let meta_path = store_dir.join("megvii_meta.bin");
        let features_path = store_dir.join("features.bin");

        let mut require_attention = true;
        let mut require_diversity = false;
        if let Ok(bytes) = fs::read(&features_path) {
            if bytes.len() >= 2 {
                require_attention = bytes[0] != 0;
                require_diversity = bytes[1] != 0;
            }
        }

        let api = MegviiApi::init(lib_dir, store_dir, require_attention)?;

        let mut rec = Self {
            api,
            enrolled: Vec::new(),
            require_attention,
            require_diversity,
            meta_path,
            features_path,
        };
        rec.load_meta();
        log_i!(
            "FaceRecognizer (Megvii) ready ({} enrolled templates, require_attention={})",
            rec.enrolled.len(),
            rec.require_attention
        );
        Ok(rec)
    }

    pub fn prepare(&self) {
        self.api.prepare();
    }

    pub fn reset(&self) {
        self.api.reset();
    }

    pub fn enroll_frame(&mut self, user_id: i32, frame: &Nv21Frame) -> Result<i32, i32> {
        let megvii_id = self.api.save_feature(frame)?;
        let next_id = self
            .enrolled
            .iter()
            .filter(|f| f.user_id == user_id)
            .map(|f| f.enrollment_id)
            .max()
            .unwrap_or(0)
            + 1;
        self.enrolled.push(EnrolledFace {
            user_id,
            enrollment_id: next_id,
            megvii_id,
        });
        self.save_meta();
        Ok(next_id)
    }

    pub fn auth_frame(&self, user_id: i32, frame: &Nv21Frame) -> AuthOutcome {
        let (rc, scores) = self.api.compare(frame);
        if rc == 0 {
            let eid = self
                .enrolled
                .iter()
                .find(|f| f.user_id == user_id)
                .map(|f| f.enrollment_id)
                .unwrap_or(1);
            AuthOutcome::Match(eid, scores)
        } else {
            AuthOutcome::NoMatch(rc, scores)
        }
    }

    pub fn list_enrollments(&self, user_id: i32) -> Vec<i32> {
        self.enrolled
            .iter()
            .filter(|f| f.user_id == user_id)
            .map(|f| f.enrollment_id)
            .collect()
    }

    pub fn remove_enrollments(&mut self, user_id: i32, ids: &[i32]) -> Vec<i32> {
        let mut removed = Vec::new();
        self.enrolled.retain(|f| {
            if f.user_id == user_id && ids.contains(&f.enrollment_id) {
                self.api.remove_feature(f.megvii_id);
                removed.push(f.enrollment_id);
                false
            } else {
                true
            }
        });
        if !removed.is_empty() {
            self.save_meta();
        }
        removed
    }

    pub fn set_require_attention(&mut self, enabled: bool) {
        self.require_attention = enabled;
        self.save_features();
        log_i!("REQUIRE_ATTENTION set to {}", enabled);
    }

    pub fn save_features(&self) {
        let data = [
            if self.require_attention { 1u8 } else { 0u8 },
            if self.require_diversity { 1u8 } else { 0u8 },
        ];
        let _ = fs::write(&self.features_path, &data);
        self.api.apply_config(self.require_attention, false);
    }

    fn load_meta(&mut self) {
        let bytes = match fs::read(&self.meta_path) {
            Ok(b) => b,
            Err(_) => return,
        };
        if bytes.len() < 4 {
            return;
        }
        let count = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let mut off = 4;
        for _ in 0..count {
            if off + 12 > bytes.len() {
                break;
            }
            let user_id = i32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
            let enrollment_id = i32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap());
            let megvii_id = i32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap());
            off += 12;
            self.enrolled.push(EnrolledFace {
                user_id,
                enrollment_id,
                megvii_id,
            });
        }
    }

    fn save_meta(&self) {
        let mut buf = Vec::with_capacity(4 + self.enrolled.len() * 12);
        buf.extend_from_slice(&(self.enrolled.len() as u32).to_le_bytes());
        for f in &self.enrolled {
            buf.extend_from_slice(&f.user_id.to_le_bytes());
            buf.extend_from_slice(&f.enrollment_id.to_le_bytes());
            buf.extend_from_slice(&f.megvii_id.to_le_bytes());
        }
        let tmp = self.meta_path.with_extension("tmp");
        if fs::write(&tmp, &buf).is_ok() {
            let _ = fs::rename(&tmp, &self.meta_path);
        }
    }
}
