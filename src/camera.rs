#![allow(non_camel_case_types, dead_code)]

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::ptr;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

static CACHED_FRONT_CAM: OnceLock<(String, i32)> = OnceLock::new();

use crate::binder_ffi::{ANativeWindow, ANativeWindow_release};
use crate::{log_e, log_i, log_w};

pub enum ACameraManager {}
pub enum ACameraDevice {}
pub enum ACameraMetadata {}
pub enum ACameraCaptureSession {}
pub enum ACaptureSessionOutputContainer {}
pub enum ACaptureSessionOutput {}
pub enum ACameraOutputTarget {}
pub enum ACaptureRequest {}
pub enum AImageReader {}
pub enum AImage {}

pub type camera_status_t = i32;
pub type media_status_t = i32;

const ACAMERA_OK: camera_status_t = 0;
const AMEDIA_OK: media_status_t = 0;
const AIMAGE_FORMAT_YUV_420_888: i32 = 0x23;
const TEMPLATE_PREVIEW: i32 = 1;

// Android Camera Metadata tag IDs
const ACAMERA_LENS_FACING: u32 = 524293; // 0x80005
const ACAMERA_SENSOR_ORIENTATION: u32 = 917506; // 0xE0002
// Fast-preview capture request tags (from Android NDK NdkCameraMetadataTags.h)
const ACAMERA_CONTROL_AE_TARGET_FPS_RANGE: u32 = 0x00010007;
const ACAMERA_CONTROL_AF_MODE: u32 = 0x0001000A;
const ACAMERA_NOISE_REDUCTION_MODE: u32 = 0x000A0000;
const ACAMERA_LENS_FACING_FRONT: u8 = 0;

#[repr(C)]
pub struct ACameraIdList {
    pub num_cameras: c_int,
    pub camera_ids: *mut *const c_char,
}

#[repr(C)]
pub union ACameraMetadata_const_entry_data {
    pub u8_ptr: *const u8,
    pub i32_ptr: *const i32,
    pub f_ptr: *const f32,
    pub i64_ptr: *const i64,
    pub d_ptr: *const f64,
}

#[repr(C)]
pub struct ACameraMetadata_const_entry {
    pub tag: u32,
    pub data_type: u8,
    pub count: u32,
    pub data: ACameraMetadata_const_entry_data,
}

#[repr(C)]
pub struct ACameraDevice_StateCallbacks {
    pub context: *mut c_void,
    pub on_disconnected: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraDevice)>,
    pub on_error: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraDevice, c_int)>,
}

#[repr(C)]
pub struct ACameraCaptureSession_stateCallbacks {
    pub context: *mut c_void,
    pub on_closed: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
    pub on_ready: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
    pub on_active: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
}

#[repr(C)]
pub struct AImageReader_ImageListener {
    pub context: *mut c_void,
    pub on_image_available: Option<unsafe extern "C" fn(*mut c_void, *mut AImageReader)>,
}

#[link(name = "camera2ndk")]
extern "C" {
    fn ACameraManager_create() -> *mut ACameraManager;
    fn ACameraManager_delete(manager: *mut ACameraManager);
    fn ACameraManager_getCameraIdList(
        manager: *mut ACameraManager,
        list: *mut *mut ACameraIdList,
    ) -> camera_status_t;
    fn ACameraManager_deleteCameraIdList(list: *mut ACameraIdList);
    fn ACameraManager_getCameraCharacteristics(
        manager: *mut ACameraManager,
        camera_id: *const c_char,
        characteristics: *mut *mut ACameraMetadata,
    ) -> camera_status_t;
    fn ACameraMetadata_getConstEntry(
        metadata: *const ACameraMetadata,
        tag: u32,
        entry: *mut ACameraMetadata_const_entry,
    ) -> camera_status_t;
    fn ACameraMetadata_free(metadata: *mut ACameraMetadata);
    fn ACameraManager_openCamera(
        manager: *mut ACameraManager,
        camera_id: *const c_char,
        callbacks: *mut ACameraDevice_StateCallbacks,
        device: *mut *mut ACameraDevice,
    ) -> camera_status_t;
    fn ACameraDevice_close(device: *mut ACameraDevice) -> camera_status_t;
    fn ACameraDevice_createCaptureRequest(
        device: *const ACameraDevice,
        template_id: c_int,
        request: *mut *mut ACaptureRequest,
    ) -> camera_status_t;
    fn ACaptureRequest_free(request: *mut ACaptureRequest);
    fn ACameraOutputTarget_create(
        window: *mut ANativeWindow,
        output: *mut *mut ACameraOutputTarget,
    ) -> camera_status_t;
    fn ACameraOutputTarget_free(output: *mut ACameraOutputTarget);
    fn ACaptureRequest_addTarget(
        request: *mut ACaptureRequest,
        output: *const ACameraOutputTarget,
    ) -> camera_status_t;
    fn ACaptureRequest_setEntry_u8(
        request: *mut ACaptureRequest,
        tag: u32,
        count: u32,
        data: *const u8,
    ) -> camera_status_t;
    fn ACaptureRequest_setEntry_i32(
        request: *mut ACaptureRequest,
        tag: u32,
        count: u32,
        data: *const i32,
    ) -> camera_status_t;
    fn ACaptureSessionOutputContainer_create(
        container: *mut *mut ACaptureSessionOutputContainer,
    ) -> camera_status_t;
    fn ACaptureSessionOutputContainer_free(container: *mut ACaptureSessionOutputContainer);
    fn ACaptureSessionOutput_create(
        window: *mut ANativeWindow,
        output: *mut *mut ACaptureSessionOutput,
    ) -> camera_status_t;
    fn ACaptureSessionOutput_free(output: *mut ACaptureSessionOutput);
    fn ACaptureSessionOutputContainer_add(
        container: *mut ACaptureSessionOutputContainer,
        output: *const ACaptureSessionOutput,
    ) -> camera_status_t;
    fn ACameraDevice_createCaptureSession(
        device: *mut ACameraDevice,
        outputs: *const ACaptureSessionOutputContainer,
        callbacks: *const ACameraCaptureSession_stateCallbacks,
        session: *mut *mut ACameraCaptureSession,
    ) -> camera_status_t;
    fn ACameraCaptureSession_setRepeatingRequest(
        session: *mut ACameraCaptureSession,
        callbacks: *mut c_void,
        num_requests: c_int,
        requests: *mut *mut ACaptureRequest,
        capture_sequence_id: *mut c_int,
    ) -> camera_status_t;
    fn ACameraCaptureSession_stopRepeating(session: *mut ACameraCaptureSession) -> camera_status_t;
    fn ACameraCaptureSession_close(session: *mut ACameraCaptureSession);
}

#[link(name = "mediandk")]
extern "C" {
    fn AImageReader_new(
        width: i32,
        height: i32,
        format: i32,
        max_images: i32,
        reader: *mut *mut AImageReader,
    ) -> media_status_t;
    fn AImageReader_delete(reader: *mut AImageReader);
    fn AImageReader_getWindow(
        reader: *mut AImageReader,
        window: *mut *mut ANativeWindow,
    ) -> media_status_t;
    fn AImageReader_setImageListener(
        reader: *mut AImageReader,
        listener: *mut AImageReader_ImageListener,
    ) -> media_status_t;
    fn AImageReader_acquireLatestImage(
        reader: *mut AImageReader,
        image: *mut *mut AImage,
    ) -> media_status_t;
    fn AImage_delete(image: *mut AImage);
    fn AImage_getWidth(image: *const AImage, width: *mut i32) -> media_status_t;
    fn AImage_getHeight(image: *const AImage, height: *mut i32) -> media_status_t;
    fn AImage_getPlaneData(
        image: *const AImage,
        plane_idx: c_int,
        data: *mut *mut u8,
        data_length: *mut c_int,
    ) -> media_status_t;
    fn AImage_getPlaneRowStride(
        image: *const AImage,
        plane_idx: c_int,
        row_stride: *mut i32,
    ) -> media_status_t;
    fn AImage_getPlanePixelStride(
        image: *const AImage,
        plane_idx: c_int,
        pixel_stride: *mut i32,
    ) -> media_status_t;
}

pub struct Nv21Frame {
    pub width: usize,
    pub height: usize,
    pub angle: i32,
    pub data: Vec<u8>, // NV21 (Y plane + interleaved VU plane), length = width * height * 3 / 2
}

struct FrameSlot {
    orientation: i32,
    latest: Mutex<(u64, Option<Nv21Frame>)>,
    cvar: Condvar,
}

unsafe extern "C" fn on_camera_disconnected(_ctx: *mut c_void, _dev: *mut ACameraDevice) {
    log_w!("Front camera disconnected");
}

unsafe extern "C" fn on_camera_error(_ctx: *mut c_void, _dev: *mut ACameraDevice, err: c_int) {
    log_e!("Front camera error: {}", err);
}

unsafe extern "C" fn on_image_available(ctx: *mut c_void, reader: *mut AImageReader) {
    if ctx.is_null() || reader.is_null() {
        return;
    }
    let slot = &*(ctx as *const FrameSlot);
    let mut img: *mut AImage = ptr::null_mut();
    if AImageReader_acquireLatestImage(reader, &mut img) != AMEDIA_OK || img.is_null() {
        return;
    }

    // Skip YUV->BGR conversion if the worker hasn't consumed the previous frame yet (keeps enroll UI 60fps smooth)
    {
        let guard = slot.latest.lock().unwrap();
        if guard.1.is_some() {
            AImage_delete(img);
            return;
        }
    }

    let frame = yuv420_to_nv21(img, slot.orientation);
    AImage_delete(img);

    if let Some(nv21) = frame {
        let mut guard = slot.latest.lock().unwrap();
        guard.0 += 1;
        guard.1 = Some(nv21);
        slot.cvar.notify_all();
    }
}

unsafe fn yuv420_to_nv21(img: *const AImage, orientation: i32) -> Option<Nv21Frame> {
    let mut w = 0i32;
    let mut h = 0i32;
    if AImage_getWidth(img, &mut w) != AMEDIA_OK || AImage_getHeight(img, &mut h) != AMEDIA_OK {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || (w & 1) != 0 || (h & 1) != 0 {
        return None;
    }

    let mut y_ptr = ptr::null_mut();
    let mut u_ptr = ptr::null_mut();
    let mut v_ptr = ptr::null_mut();
    let mut y_len = 0;
    let mut u_len = 0;
    let mut v_len = 0;
    let mut y_row = 0;
    let mut u_row = 0;
    let mut v_row = 0;
    let mut u_pix = 0;
    let mut v_pix = 0;

    if AImage_getPlaneData(img, 0, &mut y_ptr, &mut y_len) != AMEDIA_OK
        || AImage_getPlaneData(img, 1, &mut u_ptr, &mut u_len) != AMEDIA_OK
        || AImage_getPlaneData(img, 2, &mut v_ptr, &mut v_len) != AMEDIA_OK
    {
        return None;
    }
    AImage_getPlaneRowStride(img, 0, &mut y_row);
    AImage_getPlaneRowStride(img, 1, &mut u_row);
    AImage_getPlaneRowStride(img, 2, &mut v_row);
    AImage_getPlanePixelStride(img, 1, &mut u_pix);
    AImage_getPlanePixelStride(img, 2, &mut v_pix);

    let (y_row, u_row, v_row) = (y_row as usize, u_row as usize, v_row as usize);
    let (u_pix, v_pix) = (u_pix as usize, v_pix as usize);
    let (y_len, u_len, v_len) = (y_len as usize, u_len as usize, v_len as usize);

    let uv_h = h / 2;
    let uv_w = w / 2;
    let max_y = (h - 1) * y_row + (w - 1);
    let max_u = (uv_h - 1) * u_row + (uv_w - 1) * u_pix;
    let max_v = (uv_h - 1) * v_row + (uv_w - 1) * v_pix;
    if max_y >= y_len || max_u >= u_len || max_v >= v_len {
        return None;
    }

    let y_size = w * h;
    let mut out = vec![0u8; y_size + y_size / 2];
    let dst_ptr = out.as_mut_ptr();

    // 1. Copy Y plane (single memcpy when tightly packed)
    if y_row == w {
        ptr::copy_nonoverlapping(y_ptr, dst_ptr, y_size);
    } else {
        for r in 0..h {
            ptr::copy_nonoverlapping(y_ptr.add(r * y_row), dst_ptr.add(r * w), w);
        }
    }

    // 2. Copy interleaved VU plane (NV21)
    let vu_dst = dst_ptr.add(y_size);
    let is_native_nv21 = v_pix == 2
        && u_pix == 2
        && v_row == u_row
        && (v_ptr as usize).wrapping_add(1) == (u_ptr as usize);

    if is_native_nv21 {
        // Fast path on Qualcomm Camera2: V and U are already interleaved VU...VU
        for r in 0..uv_h {
            let src_off = r * v_row;
            if src_off + w <= v_len {
                ptr::copy_nonoverlapping(v_ptr.add(src_off), vu_dst.add(r * w), w);
            } else {
                // Last byte of VU pair is in u_ptr when v_len ends at the last V byte
                ptr::copy_nonoverlapping(v_ptr.add(src_off), vu_dst.add(r * w), w - 1);
                *vu_dst.add(r * w + w - 1) = *u_ptr.add(src_off + w - 2);
            }
        }
    } else {
        for r in 0..uv_h {
            let v_base = r * v_row;
            let u_base = r * u_row;
            let d_base = r * w;
            for c in 0..uv_w {
                *vu_dst.add(d_base + c * 2) = *v_ptr.add(v_base + c * v_pix);
                *vu_dst.add(d_base + c * 2 + 1) = *u_ptr.add(u_base + c * u_pix);
            }
        }
    }

    Some(Nv21Frame {
        width: w,
        height: h,
        angle: orientation,
        data: out,
    })
}

pub struct FrontCamera {
    manager: *mut ACameraManager,
    device: *mut ACameraDevice,
    session: *mut ACameraCaptureSession,
    request: *mut ACaptureRequest,
    target: *mut ACameraOutputTarget,
    preview_target: *mut ACameraOutputTarget,
    output: *mut ACaptureSessionOutput,
    preview_output: *mut ACaptureSessionOutput,
    preview_window: *mut ANativeWindow,
    container: *mut ACaptureSessionOutputContainer,
    reader: *mut AImageReader,
    slot: Arc<FrameSlot>,
    _listener: Box<AImageReader_ImageListener>,
    _dev_cb: Box<ACameraDevice_StateCallbacks>,
    _sess_cb: Box<ACameraCaptureSession_stateCallbacks>,
}

struct SendCameraManager(*mut ACameraManager);
unsafe impl Send for SendCameraManager {}
unsafe impl Sync for SendCameraManager {}

static GLOBAL_CAM_MANAGER: OnceLock<SendCameraManager> = OnceLock::new();

unsafe fn get_camera_manager() -> Result<*mut ACameraManager, String> {
    if let Some(m) = GLOBAL_CAM_MANAGER.get() {
        return Ok(m.0);
    }
    let mgr = ACameraManager_create();
    if mgr.is_null() {
        return Err("ACameraManager_create failed".into());
    }
    let _ = GLOBAL_CAM_MANAGER.set(SendCameraManager(mgr));
    Ok(GLOBAL_CAM_MANAGER.get().unwrap().0)
}

impl FrontCamera {
    pub fn open(preview_window: *mut ANativeWindow) -> Result<Self, String> {
        let t_open = std::time::Instant::now();
        unsafe {
            let manager = get_camera_manager()?;

            let (cam_id, orientation) = if let Some(cached) = CACHED_FRONT_CAM.get() {
                cached.clone()
            } else {
                let mut id_list: *mut ACameraIdList = ptr::null_mut();
                if ACameraManager_getCameraIdList(manager, &mut id_list) != ACAMERA_OK
                    || id_list.is_null()
                {
                    if !preview_window.is_null() {
                        ANativeWindow_release(preview_window);
                    }
                    return Err("ACameraManager_getCameraIdList failed".into());
                }

                let mut front_id: Option<String> = None;
                let mut orient: i32 = 270;
                let n = (*id_list).num_cameras;
                for i in 0..n {
                    let cid_ptr = *(*id_list).camera_ids.offset(i as isize);
                    let mut meta: *mut ACameraMetadata = ptr::null_mut();
                    if ACameraManager_getCameraCharacteristics(manager, cid_ptr, &mut meta)
                        == ACAMERA_OK
                        && !meta.is_null()
                    {
                        let mut entry: ACameraMetadata_const_entry = std::mem::zeroed();
                        if ACameraMetadata_getConstEntry(meta, ACAMERA_LENS_FACING, &mut entry)
                            == ACAMERA_OK
                            && entry.count > 0
                            && !entry.data.u8_ptr.is_null()
                        {
                            let facing = *entry.data.u8_ptr;
                            if facing == ACAMERA_LENS_FACING_FRONT {
                                front_id = Some(CStr::from_ptr(cid_ptr).to_string_lossy().into_owned());
                                let mut oentry: ACameraMetadata_const_entry = std::mem::zeroed();
                                if ACameraMetadata_getConstEntry(
                                    meta,
                                    ACAMERA_SENSOR_ORIENTATION,
                                    &mut oentry,
                                ) == ACAMERA_OK
                                    && oentry.count > 0
                                    && !oentry.data.i32_ptr.is_null()
                                {
                                    orient = *oentry.data.i32_ptr;
                                }
                                ACameraMetadata_free(meta);
                                break;
                            }
                        }
                        ACameraMetadata_free(meta);
                    }
                }
                ACameraManager_deleteCameraIdList(id_list);

                let id = match front_id {
                    Some(id) => id,
                    None => {
                        if !preview_window.is_null() {
                            ANativeWindow_release(preview_window);
                        }
                        return Err("No front camera found".into());
                    }
                };
                let _ = CACHED_FRONT_CAM.set((id.clone(), orient));
                (id, orient)
            };
            log_i!("Opening front camera id={} orientation={}", cam_id, orientation);

            let slot = Arc::new(FrameSlot {
                orientation,
                latest: Mutex::new((0, None)),
                cvar: Condvar::new(),
            });

            let mut reader: *mut AImageReader = ptr::null_mut();
            if AImageReader_new(640, 480, AIMAGE_FORMAT_YUV_420_888, 3, &mut reader) != AMEDIA_OK
                || reader.is_null()
            {
                if !preview_window.is_null() {
                    ANativeWindow_release(preview_window);
                }
                return Err("AImageReader_new failed".into());
            }

            let mut listener = Box::new(AImageReader_ImageListener {
                context: Arc::as_ptr(&slot) as *mut c_void,
                on_image_available: Some(on_image_available),
            });
            AImageReader_setImageListener(reader, &mut *listener);

            let mut window: *mut ANativeWindow = ptr::null_mut();
            if AImageReader_getWindow(reader, &mut window) != AMEDIA_OK || window.is_null() {
                AImageReader_delete(reader);
                if !preview_window.is_null() {
                    ANativeWindow_release(preview_window);
                }
                return Err("AImageReader_getWindow failed".into());
            }

            let mut dev_cb = Box::new(ACameraDevice_StateCallbacks {
                context: ptr::null_mut(),
                on_disconnected: Some(on_camera_disconnected),
                on_error: Some(on_camera_error),
            });
            let c_cam_id = std::ffi::CString::new(cam_id).unwrap();
            let mut device: *mut ACameraDevice = ptr::null_mut();
            let st = ACameraManager_openCamera(manager, c_cam_id.as_ptr(), &mut *dev_cb, &mut device);
            if st != ACAMERA_OK || device.is_null() {
                AImageReader_delete(reader);
                if !preview_window.is_null() {
                    ANativeWindow_release(preview_window);
                }
                return Err(format!("ACameraManager_openCamera failed: {}", st));
            }

            let mut container: *mut ACaptureSessionOutputContainer = ptr::null_mut();
            ACaptureSessionOutputContainer_create(&mut container);
            let mut output: *mut ACaptureSessionOutput = ptr::null_mut();
            ACaptureSessionOutput_create(window, &mut output);
            ACaptureSessionOutputContainer_add(container, output);

            let mut preview_output: *mut ACaptureSessionOutput = ptr::null_mut();
            if !preview_window.is_null() {
                let st = ACaptureSessionOutput_create(preview_window, &mut preview_output);
                if st == ACAMERA_OK && !preview_output.is_null() {
                    ACaptureSessionOutputContainer_add(container, preview_output);
                    log_i!("Added previewSurface to capture session!");
                } else {
                    log_w!("ACaptureSessionOutput_create(preview) failed: {}", st);
                    preview_output = ptr::null_mut();
                }
            }

            let sess_cb = Box::new(ACameraCaptureSession_stateCallbacks {
                context: ptr::null_mut(),
                on_closed: None,
                on_ready: None,
                on_active: None,
            });
            let mut session: *mut ACameraCaptureSession = ptr::null_mut();
            let st = ACameraDevice_createCaptureSession(device, container, &*sess_cb, &mut session);
            if st != ACAMERA_OK || session.is_null() {
                if !preview_output.is_null() {
                    ACaptureSessionOutput_free(preview_output);
                }
                ACaptureSessionOutput_free(output);
                ACaptureSessionOutputContainer_free(container);
                ACameraDevice_close(device);
                AImageReader_delete(reader);
                if !preview_window.is_null() {
                    ANativeWindow_release(preview_window);
                }
                return Err(format!("ACameraDevice_createCaptureSession failed: {}", st));
            }

            let mut request: *mut ACaptureRequest = ptr::null_mut();
            ACameraDevice_createCaptureRequest(device, TEMPLATE_PREVIEW, &mut request);
            // Skip AF (fixed-focus front cam); use FAST noise reduction (1) and [15, 30] FPS
            // so bright light stays 30fps while dark rooms can lengthen exposure cleanly without grain.
            let af_off: u8 = 0;
            let nr_fast: u8 = 1;
            let fps: [i32; 2] = [15, 30];
            let _ = ACaptureRequest_setEntry_u8(request, ACAMERA_CONTROL_AF_MODE, 1, &af_off);
            let _ = ACaptureRequest_setEntry_u8(request, ACAMERA_NOISE_REDUCTION_MODE, 1, &nr_fast);
            let _ = ACaptureRequest_setEntry_i32(
                request,
                ACAMERA_CONTROL_AE_TARGET_FPS_RANGE,
                2,
                fps.as_ptr(),
            );
            let mut target: *mut ACameraOutputTarget = ptr::null_mut();
            ACameraOutputTarget_create(window, &mut target);
            ACaptureRequest_addTarget(request, target);

            let mut preview_target: *mut ACameraOutputTarget = ptr::null_mut();
            if !preview_window.is_null() && !preview_output.is_null() {
                if ACameraOutputTarget_create(preview_window, &mut preview_target) == ACAMERA_OK
                    && !preview_target.is_null()
                {
                    ACaptureRequest_addTarget(request, preview_target);
                    log_i!("Added previewSurface target to repeating request!");
                }
            }

            let mut req_arr = [request];
            let st = ACameraCaptureSession_setRepeatingRequest(
                session,
                ptr::null_mut(),
                1,
                req_arr.as_mut_ptr(),
                ptr::null_mut(),
            );
            if st != ACAMERA_OK {
                log_e!("setRepeatingRequest failed: {}", st);
            }
            log_i!("Front camera ready in {}ms", t_open.elapsed().as_millis());

            Ok(Self {
                manager: ptr::null_mut(), // global cached manager, never deleted on Drop
                device,
                session,
                request,
                target,
                preview_target,
                output,
                preview_output,
                preview_window,
                container,
                reader,
                slot,
                _listener: listener,
                _dev_cb: dev_cb,
                _sess_cb: sess_cb,
            })
        }
    }

    pub fn next_frame(&self, last_seq: &mut u64, timeout: Duration) -> Option<Nv21Frame> {
        let mut guard = self.slot.latest.lock().unwrap();
        if guard.0 == *last_seq {
            let (g, _) = self.slot.cvar.wait_timeout(guard, timeout).unwrap();
            guard = g;
        }
        if guard.0 > *last_seq {
            *last_seq = guard.0;
            guard.1.take()
        } else {
            None
        }
    }
}

impl Drop for FrontCamera {
    fn drop(&mut self) {
        unsafe {
            if !self.session.is_null() {
                let _ = ACameraCaptureSession_stopRepeating(self.session);
                ACameraCaptureSession_close(self.session);
            }
            if !self.request.is_null() {
                ACaptureRequest_free(self.request);
            }
            if !self.preview_target.is_null() {
                ACameraOutputTarget_free(self.preview_target);
            }
            if !self.target.is_null() {
                ACameraOutputTarget_free(self.target);
            }
            if !self.preview_output.is_null() {
                ACaptureSessionOutput_free(self.preview_output);
            }
            if !self.output.is_null() {
                ACaptureSessionOutput_free(self.output);
            }
            if !self.container.is_null() {
                ACaptureSessionOutputContainer_free(self.container);
            }
            if !self.device.is_null() {
                let _ = ACameraDevice_close(self.device);
            }
            if !self.reader.is_null() {
                AImageReader_delete(self.reader);
            }
            if !self.manager.is_null() {
                ACameraManager_delete(self.manager);
            }
            if !self.preview_window.is_null() {
                ANativeWindow_release(self.preview_window);
            }
            log_i!("Front camera closed");
        }
    }
}
