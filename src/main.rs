mod aidl_face;
mod binder_ffi;
mod camera;
mod crt;
mod log;
mod recognizer;

use std::path::Path;
use std::sync::Arc;

use aidl_face::{register_face_service, HalState};
use binder_ffi::{ABinderProcess_joinThreadPool, ABinderProcess_setThreadPoolMaxThreadCount, ABinderProcess_startThreadPool};
use recognizer::FaceRecognizer;

fn main() {
    log_i!("Starting Marble Rust Face Unlock HAL (AIDL V5)...");

    let lib_dir_env = std::env::var("MARBLE_FACE_LIB_DIR")
        .unwrap_or_else(|_| "/system_ext/lib64/marble_face".to_string());
    let lib_dir = Path::new(&lib_dir_env);
    let store_dir = Path::new("/data/vendor/face");

    let rec = match FaceRecognizer::load(lib_dir, store_dir) {
        Ok(r) => r,
        Err(e) => {
            log_e!("Failed to initialize FaceRecognizer: {}", e);
            std::process::exit(1);
        }
    };

    unsafe {
        ABinderProcess_setThreadPoolMaxThreadCount(4);
        ABinderProcess_startThreadPool();
    }

    let state = Arc::new(HalState::new(rec));
    if let Err(e) = register_face_service(state) {
        log_e!("Failed to register IFace/default: {}", e);
        std::process::exit(1);
    }

    log_i!("Marble Face HAL running and ready.");
    unsafe {
        ABinderProcess_joinThreadPool();
    }
}
