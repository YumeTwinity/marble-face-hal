use std::os::raw::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::binder_ffi::*;
use crate::camera::FrontCamera;
use crate::recognizer::{AuthOutcome, FaceRecognizer};
use crate::{log_e, log_i, log_w};

pub const IFACE_DESC: &str = "android.hardware.biometrics.face.IFace";
pub const ISESSION_DESC: &str = "android.hardware.biometrics.face.ISession";
pub const ISESSION_CB_DESC: &str = "android.hardware.biometrics.face.ISessionCallback";
pub const ICANCEL_DESC: &str = "android.hardware.biometrics.common.ICancellationSignal";

pub const FACE_VERSION: i32 = 5;
pub const FACE_HASH: &str = "e6029311951274040efcf19821646c9166f30810";

pub const COMMON_VERSION: i32 = 4;
pub const COMMON_HASH: &str = "8a6cd86630181a4df6f20056259ec200ffe39209";

const TX_GET_INTERFACE_VERSION: u32 = 16777215;
const TX_GET_INTERFACE_HASH: u32 = 16777214;

// IFace transactions
const IFACE_GET_SENSOR_PROPS: u32 = 1;
const IFACE_CREATE_SESSION: u32 = 2;

// ISession transactions
const SESS_GENERATE_CHALLENGE: u32 = 1;
const SESS_REVOKE_CHALLENGE: u32 = 2;
const SESS_GET_ENROLLMENT_CONFIG: u32 = 3;
const SESS_ENROLL: u32 = 4;
const SESS_AUTHENTICATE: u32 = 5;
const SESS_DETECT_INTERACTION: u32 = 6;
const SESS_ENUMERATE_ENROLLMENTS: u32 = 7;
const SESS_REMOVE_ENROLLMENTS: u32 = 8;
const SESS_GET_FEATURES: u32 = 9;
const SESS_SET_FEATURE: u32 = 10;
const SESS_GET_AUTHENTICATOR_ID: u32 = 11;
const SESS_INVALIDATE_AUTHENTICATOR_ID: u32 = 12;
const SESS_RESET_LOCKOUT: u32 = 13;
const SESS_CLOSE: u32 = 14;
const SESS_AUTHENTICATE_WITH_CONTEXT: u32 = 15;
const SESS_ENROLL_WITH_CONTEXT: u32 = 16;
const SESS_DETECT_INTERACTION_WITH_CONTEXT: u32 = 17;
const SESS_ON_CONTEXT_CHANGED: u32 = 18;
const SESS_ENROLL_WITH_OPTIONS: u32 = 19;

// ISessionCallback transactions
const CB_ON_CHALLENGE_GENERATED: u32 = 1;
const CB_ON_CHALLENGE_REVOKED: u32 = 2;
const CB_ON_AUTHENTICATION_FRAME: u32 = 3;
const CB_ON_ENROLLMENT_FRAME: u32 = 4;
const CB_ON_ERROR: u32 = 5;
const CB_ON_ENROLLMENT_PROGRESS: u32 = 6;
const CB_ON_AUTHENTICATION_SUCCEEDED: u32 = 7;
const CB_ON_AUTHENTICATION_FAILED: u32 = 8;
const CB_ON_LOCKOUT_CLEARED: u32 = 11;
const CB_ON_INTERACTION_DETECTED: u32 = 12;
const CB_ON_ENROLLMENTS_ENUMERATED: u32 = 13;
const CB_ON_FEATURES_RETRIEVED: u32 = 14;
const CB_ON_FEATURE_SET: u32 = 15;
const CB_ON_ENROLLMENTS_REMOVED: u32 = 16;
const CB_ON_AUTHENTICATOR_ID_RETRIEVED: u32 = 17;
const CB_ON_AUTHENTICATOR_ID_INVALIDATED: u32 = 18;
const CB_ON_SESSION_CLOSED: u32 = 19;

// Face Error codes
const ERR_UNABLE_TO_PROCESS: i8 = 2;
const ERR_TIMEOUT: i8 = 3;
const ERR_CANCELED: i8 = 5;

// AcquiredInfo codes
const ACQ_GOOD: i8 = 1;
const ACQ_NOT_DETECTED: i8 = 12;
const ACQ_FIRST_FRAME_RECEIVED: i8 = 24;

// EnrollmentStage codes
const STAGE_FIRST_FRAME_RECEIVED: i8 = 1;
const STAGE_HOLDING_STILL_IN_CENTER: i8 = 3;
const STAGE_ENROLLMENT_FINISHED: i8 = 6;

struct ClassPtr(*mut AIBinder_Class);
unsafe impl Send for ClassPtr {}
unsafe impl Sync for ClassPtr {}

static IFACE_CLASS: OnceLock<ClassPtr> = OnceLock::new();
static ISESSION_CLASS: OnceLock<ClassPtr> = OnceLock::new();
static ISESSION_CB_CLASS: OnceLock<ClassPtr> = OnceLock::new();
static ICANCEL_CLASS: OnceLock<ClassPtr> = OnceLock::new();

unsafe extern "C" fn cb_noop_create(args: *mut c_void) -> *mut c_void { args }
unsafe extern "C" fn cb_noop_destroy(_user_data: *mut c_void) {}
unsafe extern "C" fn cb_noop_transact(
    _b: *mut AIBinder,
    _c: transaction_code_t,
    _i: *const AParcel,
    _o: *mut AParcel,
) -> binder_status_t {
    STATUS_UNKNOWN_TRANSACTION
}

pub struct HalState {
    pub recognizer: Mutex<FaceRecognizer>,
    pub camera_lock: Mutex<()>,
    pub auth_id: AtomicI64,
    pub next_challenge: AtomicI64,
}

impl HalState {
    pub fn new(rec: FaceRecognizer) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as i64)
            .unwrap_or(0x1337_cafe)
            | 1;
        Self {
            recognizer: Mutex::new(rec),
            camera_lock: Mutex::new(()),
            auth_id: AtomicI64::new(seed),
            next_challenge: AtomicI64::new(seed ^ 0x5a5a_1234),
        }
    }
}

struct FaceServiceData {
    state: Arc<HalState>,
}

struct SessionData {
    state: Arc<HalState>,
    user_id: i32,
    cb: StrongBinder,
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

struct CancelData {
    flag: Arc<AtomicBool>,
}

// ---------- Callback helpers ----------

fn cb_on_error(cb: &StrongBinder, error: i8, vendor_code: i32) {
    cb.transact_oneway(CB_ON_ERROR, |p| unsafe {
        AParcel_writeByte(p, error);
        AParcel_writeInt32(p, vendor_code);
    });
}

fn cb_on_enrollment_frame(cb: &StrongBinder, stage: i8, acquired_info: i8) {
    cb.transact_oneway(CB_ON_ENROLLMENT_FRAME, |p| unsafe {
        AParcel_writeInt32(p, 1); // non-null EnrollmentFrame
        write_parcelable(p, |ef| {
            AParcel_writeInt32(ef, 0); // cell = null
            AParcel_writeByte(ef, stage);
            AParcel_writeInt32(ef, 1); // data (BaseFrame) non-null
            write_parcelable(ef, |bf| {
                AParcel_writeByte(bf, acquired_info);
                AParcel_writeInt32(bf, 0); // vendorCode
                AParcel_writeFloat(bf, 0.0); // pan
                AParcel_writeFloat(bf, 0.0); // tilt
                AParcel_writeFloat(bf, 0.0); // distance
                AParcel_writeBool(bf, false); // isCancellable
            });
        });
    });
}

fn cb_on_auth_frame(cb: &StrongBinder, acquired_info: i8) {
    cb.transact_oneway(CB_ON_AUTHENTICATION_FRAME, |p| unsafe {
        AParcel_writeInt32(p, 1); // non-null AuthenticationFrame
        write_parcelable(p, |af| {
            AParcel_writeInt32(af, 1); // data (BaseFrame) non-null
            write_parcelable(af, |bf| {
                AParcel_writeByte(bf, acquired_info);
                AParcel_writeInt32(bf, 0);
                AParcel_writeFloat(bf, 0.0);
                AParcel_writeFloat(bf, 0.0);
                AParcel_writeFloat(bf, 0.0);
                AParcel_writeBool(bf, false);
            });
        });
    });
}

fn cb_on_enrollment_progress(cb: &StrongBinder, enrollment_id: i32, remaining: i32) {
    cb.transact_oneway(CB_ON_ENROLLMENT_PROGRESS, |p| unsafe {
        AParcel_writeInt32(p, enrollment_id);
        AParcel_writeInt32(p, remaining);
    });
}

fn cb_on_auth_succeeded(
    cb: &StrongBinder,
    enrollment_id: i32,
    challenge: i64,
    user_id: i64,
    auth_id: i64,
) {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let mac = [0i8; 32];
    cb.transact_oneway(CB_ON_AUTHENTICATION_SUCCEEDED, |p| unsafe {
        AParcel_writeInt32(p, enrollment_id);
        AParcel_writeInt32(p, 1); // non-null HardwareAuthToken
        write_parcelable(p, |hat| {
            AParcel_writeInt64(hat, challenge);
            AParcel_writeInt64(hat, user_id);
            AParcel_writeInt64(hat, auth_id);
            AParcel_writeInt32(hat, 4); // HardwareAuthenticatorType::FACE = 4
            AParcel_writeInt32(hat, 1); // non-null Timestamp
            write_parcelable(hat, |ts| {
                AParcel_writeInt64(ts, now_ms);
            });
            AParcel_writeByteArray(hat, mac.as_ptr(), mac.len() as i32);
        });
    });
}

// ---------- ICancellationSignal ----------

unsafe extern "C" fn cancel_on_create(args: *mut c_void) -> *mut c_void {
    args
}

unsafe extern "C" fn cancel_on_destroy(user_data: *mut c_void) {
    if !user_data.is_null() {
        drop(Box::from_raw(user_data as *mut CancelData));
    }
}

unsafe extern "C" fn cancel_on_transact(
    binder: *mut AIBinder,
    code: transaction_code_t,
    _in_p: *const AParcel,
    out_p: *mut AParcel,
) -> binder_status_t {
    let data = &*(AIBinder_getUserData(binder) as *const CancelData);
    match code {
        1 => {
            log_i!("ICancellationSignal::cancel()");
            data.flag.store(true, Ordering::SeqCst);
            STATUS_OK
        }
        TX_GET_INTERFACE_VERSION => {
            write_ok(out_p);
            AParcel_writeInt32(out_p, COMMON_VERSION);
            STATUS_OK
        }
        TX_GET_INTERFACE_HASH => {
            write_ok(out_p);
            write_str(out_p, COMMON_HASH);
            STATUS_OK
        }
        _ => STATUS_UNKNOWN_TRANSACTION,
    }
}

unsafe fn new_cancel_binder(flag: Arc<AtomicBool>) -> *mut AIBinder {
    let clazz = ICANCEL_CLASS.get().unwrap().0;
    let boxed = Box::into_raw(Box::new(CancelData { flag })) as *mut c_void;
    let b = AIBinder_new(clazz, boxed);
    AIBinder_markVintfStability(b);
    b
}

// ---------- Enrollment & Authentication workers ----------

struct SendWindow(*mut ANativeWindow);
unsafe impl Send for SendWindow {}

fn start_enrollment(session: &SessionData, preview_window: *mut ANativeWindow) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut guard = session.active_cancel.lock().unwrap();
        if let Some(prev) = guard.take() {
            prev.store(true, Ordering::SeqCst);
        }
        *guard = Some(cancel.clone());
    }

    let state = session.state.clone();
    let cb = session.cb.clone();
    let user_id = session.user_id;
    let cflag = cancel.clone();
    let swin = SendWindow(preview_window);

    thread::spawn(move || {
        let swin = swin;
        log_i!("Enrollment started for user {} (preview={})", user_id, !swin.0.is_null());
        let _cam_guard = state.camera_lock.lock().unwrap();
        let cam = match FrontCamera::open(swin.0) {
            Ok(c) => c,
            Err(e) => {
                log_e!("Enroll camera open failed: {}", e);
                cb_on_error(&cb, ERR_UNABLE_TO_PROCESS, 0);
                return;
            }
        };

        {
            let rec = state.recognizer.lock().unwrap();
            rec.prepare();
        }

        let mut last_seq = 0u64;
        let mut sent_first = false;
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut enrolled_id: Option<i32> = None;

        while enrolled_id.is_none() {
            if cflag.load(Ordering::SeqCst) {
                log_i!("Enrollment canceled");
                state.recognizer.lock().unwrap().reset();
                cb_on_error(&cb, ERR_CANCELED, 0);
                return;
            }
            if Instant::now() >= deadline {
                log_w!("Enrollment timed out");
                state.recognizer.lock().unwrap().reset();
                cb_on_error(&cb, ERR_TIMEOUT, 0);
                return;
            }
            let Some(frame) = cam.next_frame(&mut last_seq, Duration::from_millis(80)) else {
                continue;
            };
            let t0 = Instant::now();
            if !sent_first {
                sent_first = true;
                cb_on_enrollment_frame(&cb, STAGE_FIRST_FRAME_RECEIVED, ACQ_FIRST_FRAME_RECEIVED);
            }

            let res = {
                let mut rec = state.recognizer.lock().unwrap();
                rec.enroll_frame(user_id, &frame)
            };
            match res {
                Ok(eid) => {
                    log_i!(
                        "Enroll frame #{} SUCCEEDED in {}ms -> id={}",
                        last_seq,
                        t0.elapsed().as_millis(),
                        eid
                    );
                    cb_on_enrollment_frame(&cb, STAGE_HOLDING_STILL_IN_CENTER, ACQ_GOOD);
                    cb_on_enrollment_progress(&cb, 0, 4);
                    cb_on_enrollment_frame(&cb, STAGE_ENROLLMENT_FINISHED, ACQ_GOOD);
                    enrolled_id = Some(eid);
                }
                Err(rc) => {
                    log_i!(
                        "Enroll frame #{} processed in {}ms (rc={})",
                        last_seq,
                        t0.elapsed().as_millis(),
                        rc
                    );
                    cb_on_enrollment_frame(&cb, STAGE_HOLDING_STILL_IN_CENTER, ACQ_NOT_DETECTED);
                }
            }
        }

        state.recognizer.lock().unwrap().reset();
        let enrollment_id = enrolled_id.unwrap();
        log_i!("Enrollment succeeded: user={} id={}", user_id, enrollment_id);
        for rem in [3, 2, 1] {
            cb_on_enrollment_progress(&cb, 0, rem);
        }
        cb_on_enrollment_progress(&cb, enrollment_id, 0);
    });

    cancel
}

fn start_authentication(session: &SessionData, operation_id: i64) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut guard = session.active_cancel.lock().unwrap();
        if let Some(prev) = guard.take() {
            prev.store(true, Ordering::SeqCst);
        }
        *guard = Some(cancel.clone());
    }

    let state = session.state.clone();
    let cb = session.cb.clone();
    let user_id = session.user_id;
    let cflag = cancel.clone();

    thread::spawn(move || {
        log_i!("Authentication started for user {} op={}", user_id, operation_id);
        let has_enrolled = {
            let rec = state.recognizer.lock().unwrap();
            let ok = !rec.list_enrollments(user_id).is_empty();
            if ok {
                rec.prepare();
            }
            ok
        };
        if !has_enrolled {
            log_w!("No enrolled face for user {}", user_id);
            cb_on_error(&cb, ERR_UNABLE_TO_PROCESS, 0);
            return;
        }

        let _cam_guard = state.camera_lock.lock().unwrap();
        let cam = match FrontCamera::open(ptr::null_mut()) {
            Ok(c) => c,
            Err(e) => {
                log_e!("Auth camera open failed: {}", e);
                state.recognizer.lock().unwrap().reset();
                cb_on_error(&cb, ERR_UNABLE_TO_PROCESS, 0);
                return;
            }
        };

        let auth_t0 = Instant::now();
        let mut last_seq = 0u64;
        let mut sent_first = false;
        let mut non_match_faces = 0u32;
        let deadline = Instant::now() + Duration::from_secs(5);

        while Instant::now() < deadline {
            if cflag.load(Ordering::SeqCst) {
                log_i!("Authentication canceled");
                state.recognizer.lock().unwrap().reset();
                cb_on_error(&cb, ERR_CANCELED, 0);
                return;
            }
            let Some(frame) = cam.next_frame(&mut last_seq, Duration::from_millis(80)) else {
                continue;
            };
            if !sent_first {
                sent_first = true;
                log_i!("First auth frame #{} arrived at +{}ms", last_seq, auth_t0.elapsed().as_millis());
                cb_on_auth_frame(&cb, ACQ_FIRST_FRAME_RECEIVED);
            }

            let t0 = Instant::now();
            let check = {
                let rec = state.recognizer.lock().unwrap();
                rec.auth_frame(user_id, &frame)
            };

            match check {
                AuthOutcome::Match(enrollment_id, scores) => {
                    log_i!(
                        "Authentication SUCCEEDED in {}ms (total {}ms): user={} id={} scores={:?}",
                        t0.elapsed().as_millis(),
                        auth_t0.elapsed().as_millis(),
                        user_id,
                        enrollment_id,
                        &scores[..6]
                    );
                    state.recognizer.lock().unwrap().reset();
                    let auth_id = state.auth_id.load(Ordering::SeqCst);
                    cb_on_auth_succeeded(&cb, enrollment_id, operation_id, user_id as i64, auth_id);
                    return;
                }
                AuthOutcome::NoMatch(rc, scores) => {
                    log_i!(
                        "Auth frame #{} rejected in {}ms: rc={} scores={:?}",
                        last_seq,
                        t0.elapsed().as_millis(),
                        rc,
                        &scores[..6]
                    );
                    // rc == 11 (MG_UNLOCK_COMPARE_FAIL) or 12 (MG_UNLOCK_KEEP): face detected
                    // but didn't match or spoof/liveness failed; keep scanning like Danda/PE
                    // unless repeated explicit mismatch after AE settles.
                    if rc == 11 && auth_t0.elapsed() >= Duration::from_millis(300) {
                        non_match_faces += 1;
                        cb_on_auth_frame(&cb, ACQ_GOOD);
                        if non_match_faces >= 10 {
                            log_w!("Authentication FAILED after {} mismatches", non_match_faces);
                            state.recognizer.lock().unwrap().reset();
                            cb.transact_oneway(CB_ON_AUTHENTICATION_FAILED, |_| {});
                            return;
                        }
                    } else {
                        cb_on_auth_frame(&cb, ACQ_NOT_DETECTED);
                    }
                }
            }
        }

        log_w!("Authentication timed out");
        state.recognizer.lock().unwrap().reset();
        cb_on_error(&cb, ERR_TIMEOUT, 0);
    });

    cancel
}

// ---------- ISession ----------

unsafe extern "C" fn session_on_create(args: *mut c_void) -> *mut c_void {
    args
}

unsafe extern "C" fn session_on_destroy(user_data: *mut c_void) {
    if !user_data.is_null() {
        drop(Box::from_raw(user_data as *mut SessionData));
    }
}

unsafe extern "C" fn session_on_transact(
    binder: *mut AIBinder,
    code: transaction_code_t,
    in_p: *const AParcel,
    out_p: *mut AParcel,
) -> binder_status_t {
    let sess = &*(AIBinder_getUserData(binder) as *const SessionData);
    match code {
        SESS_GENERATE_CHALLENGE => {
            let ch = sess.state.next_challenge.fetch_add(1, Ordering::SeqCst);
            log_i!("ISession::generateChallenge() -> {}", ch);
            let cb = sess.cb.clone();
            cb.transact_oneway(CB_ON_CHALLENGE_GENERATED, |p| {
                AParcel_writeInt64(p, ch);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_REVOKE_CHALLENGE => {
            let ch = read_i64(in_p);
            log_i!("ISession::revokeChallenge({})", ch);
            let cb = sess.cb.clone();
            cb.transact_oneway(CB_ON_CHALLENGE_REVOKED, |p| {
                AParcel_writeInt64(p, ch);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_GET_ENROLLMENT_CONFIG => {
            let _etype = read_i8(in_p);
            write_ok(out_p);
            AParcel_writeInt32(out_p, 0); // empty EnrollmentStageConfig[]
            STATUS_OK
        }
        SESS_ENROLL | SESS_ENROLL_WITH_CONTEXT | SESS_ENROLL_WITH_OPTIONS => {
            log_i!("ISession::enroll tx_code={}", code);
            let mut preview_win: *mut ANativeWindow = ptr::null_mut();
            if code == SESS_ENROLL_WITH_OPTIONS {
                let non_null = read_i32(in_p);
                if non_null != 0 {
                    let _size = read_i32(in_p);
                    let _ = skip_nullable_parcelable(in_p); // hardwareAuthToken
                    let _etype = read_i8(in_p); // enrollmentType
                    let _feats = read_i8_array(in_p); // features
                    let _ = skip_nullable_parcelable(in_p); // nativeHandlePreview
                    let surf_non_null = read_i32(in_p);
                    if surf_non_null != 0 {
                        let rc = ANativeWindow_readFromParcel(in_p, &mut preview_win);
                        log_i!("ANativeWindow_readFromParcel rc={} win={:?}", rc, preview_win);
                    }
                }
            }
            let flag = start_enrollment(sess, preview_win);
            let cancel_binder = new_cancel_binder(flag);
            write_ok(out_p);
            AParcel_writeStrongBinder(out_p, cancel_binder);
            AIBinder_decStrong(cancel_binder);
            STATUS_OK
        }
        SESS_AUTHENTICATE | SESS_AUTHENTICATE_WITH_CONTEXT => {
            let op_id = read_i64(in_p);
            let flag = start_authentication(sess, op_id);
            let cancel_binder = new_cancel_binder(flag);
            write_ok(out_p);
            AParcel_writeStrongBinder(out_p, cancel_binder);
            AIBinder_decStrong(cancel_binder);
            STATUS_OK
        }
        SESS_DETECT_INTERACTION | SESS_DETECT_INTERACTION_WITH_CONTEXT => {
            let flag = Arc::new(AtomicBool::new(false));
            let cb = sess.cb.clone();
            cb.transact_oneway(CB_ON_INTERACTION_DETECTED, |_| {});
            let cancel_binder = new_cancel_binder(flag);
            write_ok(out_p);
            AParcel_writeStrongBinder(out_p, cancel_binder);
            AIBinder_decStrong(cancel_binder);
            STATUS_OK
        }
        SESS_ENUMERATE_ENROLLMENTS => {
            let ids = sess.state.recognizer.lock().unwrap().list_enrollments(sess.user_id);
            log_i!("ISession::enumerateEnrollments(user={}) -> {:?}", sess.user_id, ids);
            sess.cb.transact_oneway(CB_ON_ENROLLMENTS_ENUMERATED, |p| {
                AParcel_writeInt32Array(p, ids.as_ptr(), ids.len() as i32);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_REMOVE_ENROLLMENTS => {
            let ids = read_i32_array(in_p);
            let removed = sess
                .state
                .recognizer
                .lock()
                .unwrap()
                .remove_enrollments(sess.user_id, &ids);
            log_i!("ISession::removeEnrollments({:?}) -> {:?}", ids, removed);
            sess.cb.transact_oneway(CB_ON_ENROLLMENTS_REMOVED, |p| {
                AParcel_writeInt32Array(p, removed.as_ptr(), removed.len() as i32);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_GET_FEATURES => {
            let req_attn = sess.state.recognizer.lock().unwrap().require_attention;
            let feats: Vec<i8> = if req_attn { vec![0] } else { vec![] }; // Feature::REQUIRE_ATTENTION = 0
            sess.cb.transact_oneway(CB_ON_FEATURES_RETRIEVED, |p| {
                AParcel_writeByteArray(p, feats.as_ptr(), feats.len() as i32);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_SET_FEATURE => {
            let _ = skip_nullable_parcelable(in_p);
            let feature = read_i8(in_p);
            let enabled = read_bool(in_p);
            if feature == 0 {
                sess.state.recognizer.lock().unwrap().set_require_attention(enabled);
            }
            sess.cb.transact_oneway(CB_ON_FEATURE_SET, |p| {
                AParcel_writeByte(p, feature);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_GET_AUTHENTICATOR_ID => {
            let aid = sess.state.auth_id.load(Ordering::SeqCst);
            sess.cb.transact_oneway(CB_ON_AUTHENTICATOR_ID_RETRIEVED, |p| {
                AParcel_writeInt64(p, aid);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_INVALIDATE_AUTHENTICATOR_ID => {
            let new_aid = sess.state.auth_id.fetch_add(1, Ordering::SeqCst) + 1;
            sess.cb.transact_oneway(CB_ON_AUTHENTICATOR_ID_INVALIDATED, |p| {
                AParcel_writeInt64(p, new_aid);
            });
            write_ok(out_p);
            STATUS_OK
        }
        SESS_RESET_LOCKOUT => {
            sess.cb.transact_oneway(CB_ON_LOCKOUT_CLEARED, |_| {});
            write_ok(out_p);
            STATUS_OK
        }
        SESS_CLOSE => {
            log_i!("ISession::close(user={})", sess.user_id);
            if let Some(prev) = sess.active_cancel.lock().unwrap().take() {
                prev.store(true, Ordering::SeqCst);
            }
            sess.cb.transact_oneway(CB_ON_SESSION_CLOSED, |_| {});
            write_ok(out_p);
            STATUS_OK
        }
        SESS_ON_CONTEXT_CHANGED => {
            write_ok(out_p);
            STATUS_OK
        }
        TX_GET_INTERFACE_VERSION => {
            write_ok(out_p);
            AParcel_writeInt32(out_p, FACE_VERSION);
            STATUS_OK
        }
        TX_GET_INTERFACE_HASH => {
            write_ok(out_p);
            write_str(out_p, FACE_HASH);
            STATUS_OK
        }
        _ => STATUS_UNKNOWN_TRANSACTION,
    }
}

// ---------- IFace ----------

unsafe extern "C" fn iface_on_create(args: *mut c_void) -> *mut c_void {
    args
}

unsafe extern "C" fn iface_on_destroy(user_data: *mut c_void) {
    if !user_data.is_null() {
        drop(Box::from_raw(user_data as *mut FaceServiceData));
    }
}

unsafe extern "C" fn iface_on_transact(
    binder: *mut AIBinder,
    code: transaction_code_t,
    in_p: *const AParcel,
    out_p: *mut AParcel,
) -> binder_status_t {
    let svc = &*(AIBinder_getUserData(binder) as *const FaceServiceData);
    match code {
        IFACE_GET_SENSOR_PROPS => {
            log_i!("IFace::getSensorProps()");
            write_ok(out_p);
            AParcel_writeInt32(out_p, 1); // SensorProps[1]
            AParcel_writeInt32(out_p, 1); // non-null SensorProps[0]
            write_parcelable(out_p, |sp| {
                // CommonProps commonProps (non-null)
                AParcel_writeInt32(sp, 1);
                write_parcelable(sp, |cp| {
                    AParcel_writeInt32(cp, 1); // sensorId = 1 (0 is fingerprint)
                    AParcel_writeByte(cp, 0); // SensorStrength::CONVENIENCE = 0
                    AParcel_writeInt32(cp, 2); // maxEnrollmentsPerUser = 2 (primary + backup face)
                    AParcel_writeInt32(cp, 0); // componentInfo = []
                });
                AParcel_writeByte(sp, 1); // FaceSensorType::RGB = 1
                AParcel_writeBool(sp, true); // halControlsPreview = true
                AParcel_writeInt32(sp, 0); // previewDisplayId = 0
                AParcel_writeInt32(sp, 640); // enrollPreviewWidth
                AParcel_writeInt32(sp, 480); // enrollPreviewHeight
                AParcel_writeFloat(sp, 0.0); // enrollTranslationX
                AParcel_writeFloat(sp, 0.0); // enrollTranslationY
                AParcel_writeFloat(sp, 1.0); // enrollPreviewScale
                AParcel_writeBool(sp, false); // supportsDetectInteraction = false
            });
            STATUS_OK
        }
        IFACE_CREATE_SESSION => {
            let sensor_id = read_i32(in_p);
            let user_id = read_i32(in_p);
            let mut cb_raw: *mut AIBinder = ptr::null_mut();
            AParcel_readStrongBinder(in_p, &mut cb_raw);
            log_i!("IFace::createSession(sensor={}, user={})", sensor_id, user_id);
            if !cb_raw.is_null() {
                let cb_cls = ISESSION_CB_CLASS.get().unwrap().0;
                AIBinder_associateClass(cb_raw, cb_cls);
            }
            let Some(cb) = StrongBinder::from_raw(cb_raw) else {
                log_e!("createSession called with null callback");
                return -22; // STATUS_BAD_VALUE
            };
            let sdata = Box::into_raw(Box::new(SessionData {
                state: svc.state.clone(),
                user_id,
                cb,
                active_cancel: Mutex::new(None),
            })) as *mut c_void;
            let sclass = ISESSION_CLASS.get().unwrap().0;
            let sbinder = AIBinder_new(sclass, sdata);
            AIBinder_markVintfStability(sbinder);
            write_ok(out_p);
            AParcel_writeStrongBinder(out_p, sbinder);
            AIBinder_decStrong(sbinder);
            STATUS_OK
        }
        TX_GET_INTERFACE_VERSION => {
            write_ok(out_p);
            AParcel_writeInt32(out_p, FACE_VERSION);
            STATUS_OK
        }
        TX_GET_INTERFACE_HASH => {
            write_ok(out_p);
            write_str(out_p, FACE_HASH);
            STATUS_OK
        }
        _ => STATUS_UNKNOWN_TRANSACTION,
    }
}

pub fn register_face_service(state: Arc<HalState>) -> Result<(), String> {
    unsafe {
        let iface_cls = define_class(IFACE_DESC, iface_on_create, iface_on_destroy, iface_on_transact);
        let sess_cls = define_class(ISESSION_DESC, session_on_create, session_on_destroy, session_on_transact);
        let cb_cls = define_class(ISESSION_CB_DESC, cb_noop_create, cb_noop_destroy, cb_noop_transact);
        let cancel_cls = define_class(ICANCEL_DESC, cancel_on_create, cancel_on_destroy, cancel_on_transact);

        if iface_cls.is_null() || sess_cls.is_null() || cb_cls.is_null() || cancel_cls.is_null() {
            return Err("AIBinder_Class_define failed".into());
        }

        let _ = IFACE_CLASS.set(ClassPtr(iface_cls));
        let _ = ISESSION_CLASS.set(ClassPtr(sess_cls));
        let _ = ISESSION_CB_CLASS.set(ClassPtr(cb_cls));
        let _ = ICANCEL_CLASS.set(ClassPtr(cancel_cls));

        let data = Box::into_raw(Box::new(FaceServiceData { state })) as *mut c_void;
        let binder = AIBinder_new(iface_cls, data);
        if binder.is_null() {
            return Err("AIBinder_new failed".into());
        }
        AIBinder_markVintfStability(binder);

        let instance = format!("{}/default", IFACE_DESC);
        let st = add_service(binder, &instance);
        AIBinder_decStrong(binder);
        if st != STATUS_OK {
            return Err(format!("AServiceManager_addService({}) failed: {}", instance, st));
        }
        log_i!("Registered AIDL service: {}", instance);
        Ok(())
    }
}
