#![allow(non_camel_case_types, dead_code)]

use std::ffi::CString;
use std::os::raw::{c_char, c_void};
use std::ptr;

pub enum AIBinder {}
pub enum AIBinder_Class {}
pub enum AParcel {}
pub enum AStatus {}
pub enum ANativeWindow {}

pub type binder_status_t = i32;
pub type transaction_code_t = u32;
pub type binder_flags_t = u32;

pub const STATUS_OK: binder_status_t = 0;
pub const STATUS_UNKNOWN_TRANSACTION: binder_status_t = -2;
pub const FLAG_ONEWAY: binder_flags_t = 0x01;
pub const FIRST_CALL_TRANSACTION: transaction_code_t = 0x00000001;

pub type AIBinder_Class_onCreate = unsafe extern "C" fn(args: *mut c_void) -> *mut c_void;
pub type AIBinder_Class_onDestroy = unsafe extern "C" fn(user_data: *mut c_void);
pub type AIBinder_Class_onTransact = unsafe extern "C" fn(
    binder: *mut AIBinder,
    code: transaction_code_t,
    in_parcel: *const AParcel,
    out_parcel: *mut AParcel,
) -> binder_status_t;

pub type AParcel_int32ArrayAllocator = unsafe extern "C" fn(
    array_data: *mut c_void,
    length: i32,
    out_buffer: *mut *mut i32,
) -> bool;

pub type AParcel_byteArrayAllocator = unsafe extern "C" fn(
    array_data: *mut c_void,
    length: i32,
    out_buffer: *mut *mut i8,
) -> bool;

#[link(name = "binder_ndk")]
extern "C" {
    pub fn AIBinder_Class_define(
        interface_descriptor: *const c_char,
        on_create: AIBinder_Class_onCreate,
        on_destroy: AIBinder_Class_onDestroy,
        on_transact: AIBinder_Class_onTransact,
    ) -> *mut AIBinder_Class;

    pub fn AIBinder_new(clazz: *const AIBinder_Class, args: *mut c_void) -> *mut AIBinder;
    pub fn AIBinder_associateClass(binder: *mut AIBinder, clazz: *const AIBinder_Class) -> bool;
    pub fn AIBinder_getUserData(binder: *mut AIBinder) -> *mut c_void;
    pub fn AIBinder_incStrong(binder: *mut AIBinder);
    pub fn AIBinder_decStrong(binder: *mut AIBinder);
    pub fn AIBinder_markVintfStability(binder: *mut AIBinder);

    pub fn AIBinder_prepareTransaction(
        binder: *mut AIBinder,
        in_parcel: *mut *mut AParcel,
    ) -> binder_status_t;

    pub fn AIBinder_transact(
        binder: *mut AIBinder,
        code: transaction_code_t,
        in_parcel: *mut *mut AParcel,
        out_parcel: *mut *mut AParcel,
        flags: binder_flags_t,
    ) -> binder_status_t;

    pub fn AServiceManager_addService(
        binder: *mut AIBinder,
        instance: *const c_char,
    ) -> binder_status_t;

    pub fn ABinderProcess_setThreadPoolMaxThreadCount(num_threads: u32) -> bool;
    pub fn ABinderProcess_startThreadPool();
    pub fn ABinderProcess_joinThreadPool();

    pub fn AStatus_newOk() -> *mut AStatus;
    pub fn AStatus_delete(status: *mut AStatus);
    pub fn AParcel_writeStatusHeader(parcel: *mut AParcel, status: *const AStatus)
        -> binder_status_t;

    pub fn AParcel_delete(parcel: *mut AParcel);
    pub fn AParcel_getDataPosition(parcel: *const AParcel) -> i32;
    pub fn AParcel_setDataPosition(parcel: *const AParcel, position: i32) -> binder_status_t;

    pub fn AParcel_writeInt32(parcel: *mut AParcel, value: i32) -> binder_status_t;
    pub fn AParcel_readInt32(parcel: *const AParcel, value: *mut i32) -> binder_status_t;

    pub fn AParcel_writeInt64(parcel: *mut AParcel, value: i64) -> binder_status_t;
    pub fn AParcel_readInt64(parcel: *const AParcel, value: *mut i64) -> binder_status_t;

    pub fn AParcel_writeFloat(parcel: *mut AParcel, value: f32) -> binder_status_t;
    pub fn AParcel_readFloat(parcel: *const AParcel, value: *mut f32) -> binder_status_t;

    pub fn AParcel_writeByte(parcel: *mut AParcel, value: i8) -> binder_status_t;
    pub fn AParcel_readByte(parcel: *const AParcel, value: *mut i8) -> binder_status_t;

    pub fn AParcel_writeBool(parcel: *mut AParcel, value: bool) -> binder_status_t;
    pub fn AParcel_readBool(parcel: *const AParcel, value: *mut bool) -> binder_status_t;

    pub fn AParcel_writeString(
        parcel: *mut AParcel,
        string: *const c_char,
        length: i32,
    ) -> binder_status_t;

    pub fn AParcel_writeByteArray(
        parcel: *mut AParcel,
        array_data: *const i8,
        length: i32,
    ) -> binder_status_t;

    pub fn AParcel_readByteArray(
        parcel: *const AParcel,
        array_data: *mut c_void,
        allocator: AParcel_byteArrayAllocator,
    ) -> binder_status_t;

    pub fn AParcel_writeInt32Array(
        parcel: *mut AParcel,
        array_data: *const i32,
        length: i32,
    ) -> binder_status_t;

    pub fn AParcel_readInt32Array(
        parcel: *const AParcel,
        array_data: *mut c_void,
        allocator: AParcel_int32ArrayAllocator,
    ) -> binder_status_t;

    pub fn AParcel_writeStrongBinder(
        parcel: *mut AParcel,
        binder: *mut AIBinder,
    ) -> binder_status_t;

    pub fn AParcel_readStrongBinder(
        parcel: *const AParcel,
        binder: *mut *mut AIBinder,
    ) -> binder_status_t;
}

#[link(name = "nativewindow")]
extern "C" {
    pub fn ANativeWindow_readFromParcel(
        parcel: *const AParcel,
        out_window: *mut *mut ANativeWindow,
    ) -> i32;
    pub fn ANativeWindow_release(window: *mut ANativeWindow);
}

/// Safe wrapper around an owned strong `AIBinder*` reference.
pub struct StrongBinder {
    ptr: *mut AIBinder,
}

unsafe impl Send for StrongBinder {}
unsafe impl Sync for StrongBinder {}

impl StrongBinder {
    /// Takes ownership of an already-referenced `AIBinder*` (does NOT increment refcount).
    pub unsafe fn from_raw(ptr: *mut AIBinder) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            Some(Self { ptr })
        }
    }

    pub fn as_ptr(&self) -> *mut AIBinder {
        self.ptr
    }

    pub fn transact_oneway<F>(&self, code: transaction_code_t, write_args: F) -> binder_status_t
    where
        F: FnOnce(*mut AParcel),
    {
        unsafe {
            let mut in_p: *mut AParcel = ptr::null_mut();
            let mut out_p: *mut AParcel = ptr::null_mut();
            let st = AIBinder_prepareTransaction(self.ptr, &mut in_p);
            if st != STATUS_OK || in_p.is_null() {
                return st;
            }
            write_args(in_p);
            let res = AIBinder_transact(self.ptr, code, &mut in_p, &mut out_p, FLAG_ONEWAY);
            if !out_p.is_null() {
                AParcel_delete(out_p);
            }
            res
        }
    }
}

impl Clone for StrongBinder {
    fn clone(&self) -> Self {
        unsafe {
            AIBinder_incStrong(self.ptr);
        }
        Self { ptr: self.ptr }
    }
}

impl Drop for StrongBinder {
    fn drop(&mut self) {
        unsafe {
            if !self.ptr.is_null() {
                AIBinder_decStrong(self.ptr);
            }
        }
    }
}

pub unsafe fn write_ok(out: *mut AParcel) {
    let st = AStatus_newOk();
    AParcel_writeStatusHeader(out, st);
    AStatus_delete(st);
}

pub unsafe fn write_str(p: *mut AParcel, s: &str) {
    AParcel_writeString(p, s.as_ptr() as *const c_char, s.len() as i32);
}

/// Writes a stable AIDL parcelable with its 4-byte total size header.
pub unsafe fn write_parcelable<F: FnOnce(*mut AParcel)>(p: *mut AParcel, body: F) {
    let start = AParcel_getDataPosition(p);
    AParcel_writeInt32(p, 0);
    body(p);
    let end = AParcel_getDataPosition(p);
    AParcel_setDataPosition(p, start);
    AParcel_writeInt32(p, end - start);
    AParcel_setDataPosition(p, end);
}

/// Skips a nullable stable AIDL parcelable in `in_parcel`.
pub unsafe fn skip_nullable_parcelable(p: *const AParcel) -> bool {
    let mut non_null: i32 = 0;
    if AParcel_readInt32(p, &mut non_null) != STATUS_OK {
        return false;
    }
    if non_null == 0 {
        return true;
    }
    let start = AParcel_getDataPosition(p);
    let mut size: i32 = 0;
    if AParcel_readInt32(p, &mut size) != STATUS_OK || size < 4 {
        return false;
    }
    AParcel_setDataPosition(p, start + size) == STATUS_OK
}

pub unsafe fn read_i32(p: *const AParcel) -> i32 {
    let mut v = 0i32;
    AParcel_readInt32(p, &mut v);
    v
}

pub unsafe fn read_i64(p: *const AParcel) -> i64 {
    let mut v = 0i64;
    AParcel_readInt64(p, &mut v);
    v
}

pub unsafe fn read_i8(p: *const AParcel) -> i8 {
    let mut v = 0i8;
    AParcel_readByte(p, &mut v);
    v
}

pub unsafe fn read_bool(p: *const AParcel) -> bool {
    let mut v = false;
    AParcel_readBool(p, &mut v);
    v
}

unsafe extern "C" fn alloc_i32_vec(
    array_data: *mut c_void,
    length: i32,
    out_buffer: *mut *mut i32,
) -> bool {
    if length < 0 {
        return true;
    }
    let vec = &mut *(array_data as *mut Vec<i32>);
    vec.resize(length as usize, 0);
    *out_buffer = vec.as_mut_ptr();
    true
}

pub unsafe fn read_i32_array(p: *const AParcel) -> Vec<i32> {
    let mut vec = Vec::new();
    AParcel_readInt32Array(p, &mut vec as *mut Vec<i32> as *mut c_void, alloc_i32_vec);
    vec
}

unsafe extern "C" fn alloc_i8_vec(
    array_data: *mut c_void,
    length: i32,
    out_buffer: *mut *mut i8,
) -> bool {
    if length < 0 {
        return true;
    }
    let vec = &mut *(array_data as *mut Vec<i8>);
    vec.resize(length as usize, 0);
    *out_buffer = vec.as_mut_ptr();
    true
}

pub unsafe fn read_i8_array(p: *const AParcel) -> Vec<i8> {
    let mut vec = Vec::new();
    AParcel_readByteArray(p, &mut vec as *mut Vec<i8> as *mut c_void, alloc_i8_vec);
    vec
}

pub unsafe fn add_service(binder: *mut AIBinder, name: &str) -> binder_status_t {
    let cname = CString::new(name).unwrap();
    AServiceManager_addService(binder, cname.as_ptr())
}

pub unsafe fn define_class(
    descriptor: &str,
    on_create: AIBinder_Class_onCreate,
    on_destroy: AIBinder_Class_onDestroy,
    on_transact: AIBinder_Class_onTransact,
) -> *mut AIBinder_Class {
    let cdesc = CString::new(descriptor).unwrap();
    AIBinder_Class_define(cdesc.as_ptr(), on_create, on_destroy, on_transact)
}
