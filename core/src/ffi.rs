//! C ABI 实现（UB-FFI-1）。所有入口捕获 panic，错误经 last_error 暴露。
use std::ffi::{CStr, CString};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::error::{Result, UbError};
use crate::results::EventSink;
use crate::scheduler::{SchedulerState, now_iso8601};
use crate::{db, hwinfo, report, ABI_VERSION, UB_VERSION};

pub struct UbHandle {
    db: Arc<Mutex<rusqlite::Connection>>,
    state: Arc<Mutex<SchedulerState>>,
    sink: Mutex<EventSink>,
    device: Mutex<Option<Value>>,
    last_error: Mutex<String>,
}

fn ok() -> i32 { 0 }

fn set_err(h: &UbHandle, e: &UbError) -> i32 {
    *h.last_error.lock().unwrap() = e.to_string();
    e.code()
}

/// 统一入口包装：参数/panic 防护
fn guard(h: *mut UbHandle, f: impl FnOnce(&UbHandle) -> Result<()>) -> i32 {
    if h.is_null() { return 1; }
    let h = unsafe { &*h };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(h))) {
        Ok(Ok(())) => { h.last_error.lock().unwrap().clear(); ok() }
        Ok(Err(e)) => set_err(h, &e),
        Err(p) => {
            let msg = p.downcast_ref::<String>().cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "unknown panic".into());
            set_err(h, &UbError::Internal(format!("panic: {msg}")))
        }
    }
}

unsafe fn cstr<'a>(p: *const libc::c_char) -> Result<&'a str> {
    if p.is_null() { return Err(UbError::InvalidArg("null string".into())); }
    CStr::from_ptr(p).to_str().map_err(|_| UbError::InvalidArg("invalid utf-8".into()))
}

fn write_out(out: *mut *mut libc::c_char, s: String) -> Result<()> {
    if out.is_null() { return Err(UbError::InvalidArg("null output pointer".into())); }
    let cs = CString::new(s).map_err(|_| UbError::Internal("nul in output".into()))?;
    unsafe { *out = cs.into_raw(); }
    Ok(())
}

#[no_mangle]
pub extern "C" fn ub_abi_version() -> u32 { ABI_VERSION }

#[no_mangle]
pub extern "C" fn ub_core_version() -> *const libc::c_char {
    static V: std::sync::OnceLock<CString> = std::sync::OnceLock::new();
    V.get_or_init(|| CString::new(UB_VERSION).unwrap()).as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn ub_create(db_path: *const libc::c_char) -> *mut UbHandle {
    let path = if db_path.is_null() { None } else {
        match cstr(db_path) { Ok(s) => Some(s), Err(_) => return std::ptr::null_mut() }
    };
    let conn = match db::open(path) { Ok(c) => c, Err(_) => return std::ptr::null_mut() };
    let h = UbHandle {
        db: Arc::new(Mutex::new(conn)),
        state: Arc::new(Mutex::new(SchedulerState { current: None, last_result: None })),
        sink: Mutex::new(EventSink { cb: None, user: std::ptr::null_mut() }),
        device: Mutex::new(None),
        last_error: Mutex::new(String::new()),
    };
    Box::into_raw(Box::new(h))
}

#[no_mangle]
pub unsafe extern "C" fn ub_destroy(h: *mut UbHandle) {
    if h.is_null() { return; }
    let h = Box::from_raw(h);
    // 请求取消并等待工作线程结束，保证回调不再触发
    let join = {
        let mut st = h.state.lock().unwrap();
        if let Some(cur) = &mut st.current {
            cur.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            cur.join.take()
        } else { None }
    };
    if let Some(j) = join { let _ = j.join(); }
}

#[no_mangle]
pub unsafe extern "C" fn ub_set_event_callback(
    h: *mut UbHandle, cb: Option<unsafe extern "C" fn(*mut libc::c_void, *const libc::c_char)>,
    user: *mut libc::c_void,
) -> i32 {
    guard(h, |h| {
        *h.sink.lock().unwrap() = EventSink { cb, user };
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn ub_start(
    h: *mut UbHandle, request_json: *const libc::c_char, out_run_id: *mut u64,
) -> i32 {
    guard(h, |h| {
        if out_run_id.is_null() { return Err(UbError::InvalidArg("null out_run_id".into())); }
        let req: Value = serde_json::from_str(cstr(request_json)?)?;
        let device = device_info_cached(h);
        let sink = *h.sink.lock().unwrap();
        let id = crate::scheduler::start_run(req, device, h.db.clone(), h.state.clone(), sink)?;
        *out_run_id = id;
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn ub_cancel(h: *mut UbHandle, run_id: u64) -> i32 {
    guard(h, |h| {
        let st = h.state.lock().unwrap();
        match &st.current {
            Some(cur) if cur.run_id == run_id => {
                cur.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                Ok(())
            }
            _ => Err(UbError::NotFound(format!("run {run_id}"))),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn ub_get_progress(h: *mut UbHandle, run_id: u64, out_json: *mut *mut libc::c_char) -> i32 {
    guard(h, |h| {
        let st = h.state.lock().unwrap();
        let p = match &st.current {
            Some(cur) if cur.run_id == run_id => cur.progress.lock().unwrap().clone(),
            _ => {
                // 已结束的 run：从 DB 查状态
                let conn = h.db.lock().unwrap();
                match db::get_run(&conn, run_id)? {
                    Some(r) => crate::results::Progress {
                        run_id, status: r.status, module: String::new(), test: String::new(),
                        progress: 1.0, message: String::new(),
                    },
                    None => return Err(UbError::NotFound(format!("run {run_id}"))),
                }
            }
        };
        write_out(out_json, serde_json::to_string(&p)?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn ub_get_result(h: *mut UbHandle, run_id: u64, out_json: *mut *mut libc::c_char) -> i32 {
    guard(h, |h| {
        let conn = h.db.lock().unwrap();
        match db::get_run(&conn, run_id)? {
            Some(r) => write_out(out_json, serde_json::to_string(&r)?),
            None => {
                // 可能在运行中
                let st = h.state.lock().unwrap();
                if st.current.as_ref().map(|c| c.run_id) == Some(run_id) {
                    write_out(out_json, json!({"run_id": run_id, "status": "running"}).to_string())
                } else {
                    Err(UbError::NotFound(format!("run {run_id}")))
                }
            }
        }
    })
}

fn device_info_cached(h: &UbHandle) -> Value {
    let mut d = h.device.lock().unwrap();
    if d.is_none() { *d = Some(hwinfo::detect()); }
    d.clone().unwrap()
}

#[no_mangle]
pub unsafe extern "C" fn ub_get_device_info(h: *mut UbHandle, out_json: *mut *mut libc::c_char) -> i32 {
    guard(h, |h| {
        let d = device_info_cached(h);
        write_out(out_json, serde_json::to_string(&d)?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn ub_list_history(h: *mut UbHandle, limit: i32, out_json: *mut *mut libc::c_char) -> i32 {
    guard(h, |h| {
        let conn = h.db.lock().unwrap();
        let v = db::list_history(&conn, limit as i64)?;
        write_out(out_json, serde_json::to_string(&v)?)
    })
}

#[no_mangle]
pub unsafe extern "C" fn ub_export_report(
    h: *mut UbHandle, run_id: u64, path: *const libc::c_char, format: *const libc::c_char,
) -> i32 {
    guard(h, |h| {
        let path = cstr(path)?;
        let format = cstr(format)?;
        let conn = h.db.lock().unwrap();
        match db::get_run(&conn, run_id)? {
            Some(r) => report::export(&r, path, format),
            None => Err(UbError::NotFound(format!("run {run_id} (not finished?)"))),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn ub_last_error(h: *mut UbHandle, out_msg: *mut *mut libc::c_char) -> i32 {
    guard(h, |h| write_out(out_msg, h.last_error.lock().unwrap().clone()))
}

#[no_mangle]
pub unsafe extern "C" fn ub_free_string(s: *mut libc::c_char) {
    if !s.is_null() { drop(CString::from_raw(s)); }
}

// now_iso8601 re-export 保持模块私有依赖清晰
#[allow(dead_code)]
fn _ts() -> String { now_iso8601() }