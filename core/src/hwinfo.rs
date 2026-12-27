//! 硬件与运行环境识别。无法可靠获取的字段一律为 "Unknown"，绝不猜测。
use serde_json::{json, Value};

pub const UNKNOWN: &str = "Unknown";

#[cfg(target_os = "macos")]
fn sysctl_string(name: &str) -> Option<String> {
    use std::ffi::CString;
    let cname = CString::new(name).ok()?;
    unsafe {
        let mut size: libc::size_t = 0;
        if libc::sysctlbyname(cname.as_ptr(), std::ptr::null_mut(), &mut size,
                              std::ptr::null_mut(), 0) != 0 || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size];
        if libc::sysctlbyname(cname.as_ptr(), buf.as_mut_ptr() as *mut libc::c_void,
                              &mut size, std::ptr::null_mut(), 0) != 0 {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8(buf[..end].to_vec()).ok()
    }
}

#[cfg(target_os = "macos")]
fn sysctl_u64(name: &str) -> Option<u64> {
    use std::ffi::CString;
    let cname = CString::new(name).ok()?;
    unsafe {
        let mut v: u64 = 0;
        let mut size = std::mem::size_of::<u64>() as libc::size_t;
        if libc::sysctlbyname(cname.as_ptr(), &mut v as *mut u64 as *mut libc::c_void,
                              &mut size, std::ptr::null_mut(), 0) != 0 {
            return None;
        }
        Some(v)
    }
}

/// 带超时执行 system_profiler，避免阻塞（失败返回 None → Unknown）
#[cfg(target_os = "macos")]
fn system_profiler_json(data_type: &str, timeout_ms: u64) -> Option<Value> {
    use std::process::{Command, Stdio};
    let mut child = Command::new("/usr/sbin/system_profiler")
        .args(["-json", "-detailLevel", "basic", data_type])
        .stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() { return None; }
                let out = child.stdout.take()?;
                return serde_json::from_reader(out).ok();
            }
            Ok(None) => {
                if start.elapsed().as_millis() > timeout_ms as u128 {
                    let _ = child.kill();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => return None,
        }
    }
}

/// 虚拟化 / 兼容层检测（macOS）
#[cfg(target_os = "macos")]
fn virt_info() -> (String, bool) {
    let translated = sysctl_u64("sysctl.proc_translated").unwrap_or(0) == 1;
    let vmm = sysctl_u64("kern.hv_vmm_present").unwrap_or(0) == 1;
    let env = if vmm { "virtual_machine" } else { "physical" };
    (env.to_string(), translated)
}

#[cfg(target_os = "linux")]
fn linux_cpu() -> (String, u32) {
    let txt = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let model = txt.lines().find(|l| l.starts_with("model name"))
        .and_then(|l| l.split(':').nth(1)).map(|s| s.trim().to_string())
        .unwrap_or_else(|| UNKNOWN.into());
    let n = txt.lines().filter(|l| l.starts_with("processor")).count() as u32;
    (model, n)
}

/// 采集完整设备信息（GPU/存储查询可能耗时 ~1-3s，调用方不应放在 UI 主线程）
pub fn detect() -> Value {
    let arch = std::env::consts::ARCH; // 当前进程架构
    let mut dev = json!({
        "process_arch": arch,
        "os": std::env::consts::OS,
        "os_version": UNKNOWN,
        "cpu_model": UNKNOWN,
        "cpu_arch": arch,
        "cpu_cores_total": UNKNOWN,
        "cpu_cores_performance": UNKNOWN,
        "cpu_cores_efficiency": UNKNOWN,
        "gpu_model": UNKNOWN,
        "gpu_cores": UNKNOWN,
        "ram_bytes": UNKNOWN,
        "storage_model": UNKNOWN,
        "virtualization": UNKNOWN,
        "translated": false,
        "detected_at": crate::scheduler::now_iso8601(),
    });

    #[cfg(target_os = "macos")]
    {
        if let Some(v) = sysctl_string("machdep.cpu.brand_string") { dev["cpu_model"] = json!(v); }
        if let Some(v) = sysctl_u64("hw.ncpu") { dev["cpu_cores_total"] = json!(v); }
        if let Some(v) = sysctl_u64("hw.perflevel0.logicalcpu") { dev["cpu_cores_performance"] = json!(v); }
        if let Some(v) = sysctl_u64("hw.perflevel1.logicalcpu") { dev["cpu_cores_efficiency"] = json!(v); }
        if let Some(v) = sysctl_u64("hw.memsize") { dev["ram_bytes"] = json!(v); }
        if let Some(v) = sysctl_string("kern.osproductversion") { dev["os_version"] = json!(v); }
        let (virt, translated) = virt_info();
        dev["virtualization"] = json!(virt);
        dev["translated"] = json!(translated);
        if let Some(sp) = system_profiler_json("SPDisplaysDataType", 6000) {
            if let Some(g) = sp["SPDisplaysDataType"].as_array().and_then(|a| a.first()) {
                if let Some(m) = g["sppci_model"].as_str() { dev["gpu_model"] = json!(m); }
                if let Some(c) = g["sppci_cores"].as_str() { dev["gpu_cores"] = json!(c); }
            }
        }
        if let Some(sp) = system_profiler_json("SPNVMeDataType", 6000) {
            if let Some(d) = sp["SPNVMeDataType"].as_array().and_then(|a| a.first()) {
                if let Some(items) = d["_items"].as_array().and_then(|a| a.first()) {
                    if let Some(m) = items["_name"].as_str() { dev["storage_model"] = json!(m); }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        // CPU 型号/核心数：系统环境变量（可靠、无需额外权限）
        if let Ok(v) = std::env::var("PROCESSOR_IDENTIFIER") { dev["cpu_model"] = json!(v); }
        if let Ok(v) = std::env::var("NUMBER_OF_PROCESSORS") {
            if let Ok(n) = v.parse::<u64>() { dev["cpu_cores_total"] = json!(n); }
        }
        // RAM / OS 版本 / 虚拟化：kernel32 + ntdll
        #[repr(C)]
        struct MemoryStatusEx {
            length: u32, memory_load: u32,
            total_phys: u64, avail_phys: u64,
            total_page_file: u64, avail_page_file: u64,
            total_virtual: u64, avail_virtual: u64, avail_extended_virtual: u64,
        }
        #[repr(C)]
        struct OsVersionInfoW {
            major: u32, minor: u32, build: u32, platform: u32,
            csd: [u16; 128],
        }
        extern "system" {
            fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn IsWow64Process2(h: *mut std::ffi::c_void, proc_machine: *mut u16, native_machine: *mut u16) -> i32;
        }
        extern "C" {
            fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
        }
        unsafe {
            let mut ms: MemoryStatusEx = std::mem::zeroed();
            ms.length = std::mem::size_of::<MemoryStatusEx>() as u32;
            if GlobalMemoryStatusEx(&mut ms) != 0 {
                dev["ram_bytes"] = json!(ms.total_phys);
            }
            let mut vi: OsVersionInfoW = std::mem::zeroed();
            if RtlGetVersion(&mut vi) == 0 {
                dev["os_version"] = json!(format!("{}.{}.{}", vi.major, vi.minor, vi.build));
            }
            let mut pm: u16 = 0; let mut nm: u16 = 0;
            if IsWow64Process2(GetCurrentProcess(), &mut pm, &mut nm) != 0 && pm != nm && pm != 0 {
                dev["translated"] = json!(true); // WOW64/ARM64EC 兼容层
            }
        }
        // 虚拟化：CPUID.1:ECX[31] hypervisor present
        #[cfg(target_arch = "x86_64")]
        {
            let r = unsafe { std::arch::x86_64::__cpuid(1) };
            dev["virtualization"] = json!(if r.ecx & (1 << 31) != 0 { "virtual_machine" } else { "physical" });
        }
        // GPU / 存储型号：v0.2 标记 Unknown（后续 DXGI/SetupAPI 适配）
    }

    #[cfg(target_os = "linux")]
    {
        let (model, n) = linux_cpu();
        dev["cpu_model"] = json!(model);
        dev["cpu_cores_total"] = json!(n);
        if let Ok(txt) = std::fs::read_to_string("/proc/meminfo") {
            if let Some(line) = txt.lines().find(|l| l.starts_with("MemTotal")) {
                if let Some(kb) = line.split_whitespace().nth(1).and_then(|s| s.parse::<u64>().ok()) {
                    dev["ram_bytes"] = json!(kb * 1024);
                }
            }
        }
        if let Ok(txt) = std::fs::read_to_string("/etc/os-release") {
            if let Some(line) = txt.lines().find(|l| l.starts_with("PRETTY_NAME=")) {
                dev["os_version"] = json!(line.trim_start_matches("PRETTY_NAME=").trim_matches('"'));
            }
        }
        let virt = if std::path::Path::new("/.dockerenv").exists() { "container" }
            else if std::fs::read_to_string("/proc/cpuinfo").map(|t| t.contains("hypervisor")).unwrap_or(false) { "virtual_machine" }
            else { "physical" };
        dev["virtualization"] = json!(virt);
    }

    dev
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_basic_fields() {
        let d = detect();
        assert_eq!(d["process_arch"].as_str().unwrap(), std::env::consts::ARCH);
        assert!(d.get("cpu_model").is_some());
        assert!(d.get("virtualization").is_some());
        // macOS 实机上这些必须能取到
        #[cfg(target_os = "macos")]
        {
            assert_ne!(d["cpu_model"].as_str().unwrap(), UNKNOWN);
            assert!(d["ram_bytes"].as_u64().unwrap() > 0);
            assert_ne!(d["os_version"].as_str().unwrap(), UNKNOWN);
        }
    }
}