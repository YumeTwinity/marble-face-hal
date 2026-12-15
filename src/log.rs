use std::ffi::CString;
use std::os::raw::{c_char, c_int};

const ANDROID_LOG_INFO: c_int = 4;
const ANDROID_LOG_WARN: c_int = 5;
const ANDROID_LOG_ERROR: c_int = 6;

#[link(name = "log")]
extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

fn log_write(prio: c_int, msg: &str) {
    let tag = b"MarbleFaceHal\0";
    if let Ok(cmsg) = CString::new(msg.replace('\0', " ")) {
        unsafe {
            __android_log_write(prio, tag.as_ptr() as *const c_char, cmsg.as_ptr());
        }
    }
}

pub fn info(msg: &str) {
    log_write(ANDROID_LOG_INFO, msg);
}

pub fn warn(msg: &str) {
    log_write(ANDROID_LOG_WARN, msg);
}

pub fn error(msg: &str) {
    log_write(ANDROID_LOG_ERROR, msg);
}

#[macro_export]
macro_rules! log_i {
    ($($arg:tt)*) => { $crate::log::info(&format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_w {
    ($($arg:tt)*) => { $crate::log::warn(&format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_e {
    ($($arg:tt)*) => { $crate::log::error(&format!($($arg)*)) };
}
