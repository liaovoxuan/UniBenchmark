//! Platform Adapter：统一测试文件 I/O 语义（UBP-1.0 要求 no-cache/Direct I/O）。
//! - macOS: F_NOCACHE + F_FULLFSYNC
//! - Linux: O_DIRECT（失败时回退 buffered 并如实记录 cache_mode）
//! - Windows: FILE_FLAG_NO_BUFFERING (+ WRITE_THROUGH) + FlushFileBuffers
//! 所有平台使用 4KiB 对齐缓冲与偏移，保证 Direct I/O 语义一致。

use std::io;
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub enum IoMode {
    /// 绕过页缓存；末尾一次持久化
    NoCache,
    /// 绕过页缓存 + 写穿透（每次写入直达设备）
    NoCacheWriteThrough,
    /// 缓冲 I/O（仅 legacy 或 Direct I/O 不可用时，必须如实记录）
    Buffered,
}

/// 4KiB 对齐缓冲（Direct I/O 必需）
pub struct AlignedBuf {
    ptr: *mut u8,
    len: usize,
    layout: std::alloc::Layout,
}
unsafe impl Send for AlignedBuf {}

impl AlignedBuf {
    pub fn new(len: usize, fill: u8) -> Self {
        let layout = std::alloc::Layout::from_size_align(len, 4096).unwrap();
        let ptr = unsafe { std::alloc::alloc(layout) };
        assert!(!ptr.is_null(), "aligned alloc failed");
        unsafe { std::ptr::write_bytes(ptr, fill, len) };
        Self { ptr, len, layout }
    }
    pub fn as_slice(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.ptr, self.len) } }
    pub fn as_mut_slice(&mut self) -> &mut [u8] { unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) } }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) { unsafe { std::alloc::dealloc(self.ptr, self.layout) } }
}

pub struct TestFile {
    #[cfg(windows)]
    handle: *mut std::ffi::c_void,
    #[cfg(not(windows))]
    file: std::fs::File,
    /// 实际生效的缓存模式（可能与请求不同，如 O_DIRECT 回退）
    pub effective_mode: IoMode,
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const CREATE_NEW: u32 = 1;
    const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
    const FILE_FLAG_WRITE_THROUGH: u32 = 0x8000_0000;
    const INVALID_HANDLE_VALUE: *mut std::ffi::c_void = -1isize as *mut _;

    #[repr(C)]
    struct LARGE_INTEGER { quad: i64 }

    extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *mut u8,
                       creation: u32, flags: u32, template: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn ReadFile(h: *mut std::ffi::c_void, buf: *mut u8, n: u32, read: *mut u32, ov: *mut u8) -> i32;
        fn WriteFile(h: *mut std::ffi::c_void, buf: *const u8, n: u32, written: *mut u32, ov: *mut u8) -> i32;
        fn SetFilePointerEx(h: *mut std::ffi::c_void, dist: LARGE_INTEGER, newpos: *mut LARGE_INTEGER, method: u32) -> i32;
        fn FlushFileBuffers(h: *mut std::ffi::c_void) -> i32;
        fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
        fn GetLastError() -> u32;
    }

    pub fn create(path: &Path, mode: IoMode) -> io::Result<TestFile> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut flags = 0u32;
        match mode {
            IoMode::NoCache => flags |= FILE_FLAG_NO_BUFFERING,
            IoMode::NoCacheWriteThrough => flags |= FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH,
            IoMode::Buffered => {}
        }
        let h = unsafe {
            CreateFileW(wide.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, std::ptr::null_mut(),
                        CREATE_NEW, flags, std::ptr::null_mut())
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32));
        }
        Ok(TestFile { handle: h, effective_mode: mode })
    }

    fn seek(h: *mut std::ffi::c_void, off: u64) -> io::Result<()> {
        let ok = unsafe { SetFilePointerEx(h, LARGE_INTEGER { quad: off as i64 }, std::ptr::null_mut(), 0) };
        if ok == 0 { return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32)); }
        Ok(())
    }

    pub fn read_at(f: &TestFile, off: u64, buf: &mut [u8]) -> io::Result<()> {
        seek(f.handle, off)?;
        let mut got = 0u32;
        let ok = unsafe { ReadFile(f.handle, buf.as_mut_ptr(), buf.len() as u32, &mut got, std::ptr::null_mut()) };
        if ok == 0 || got as usize != buf.len() {
            return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32));
        }
        Ok(())
    }

    pub fn write_at(f: &TestFile, off: u64, buf: &[u8]) -> io::Result<()> {
        seek(f.handle, off)?;
        let mut put = 0u32;
        let ok = unsafe { WriteFile(f.handle, buf.as_ptr(), buf.len() as u32, &mut put, std::ptr::null_mut()) };
        if ok == 0 || put as usize != buf.len() {
            return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32));
        }
        Ok(())
    }

    pub fn flush(f: &TestFile) -> io::Result<()> {
        if unsafe { FlushFileBuffers(f.handle) } == 0 {
            return Err(io::Error::from_raw_os_error(unsafe { GetLastError() } as i32));
        }
        Ok(())
    }

    pub fn close(h: *mut std::ffi::c_void) { unsafe { CloseHandle(h); } }
}

#[cfg(not(windows))]
mod unix {
    use super::*;
    use std::io::{Read, Seek, SeekFrom, Write};
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::OpenOptionsExt;

    pub fn create(path: &Path, mode: IoMode) -> io::Result<TestFile> {
        let mut opts = std::fs::OpenOptions::new();
        opts.create_new(true).read(true).write(true);
        let mut effective = mode;
        #[cfg(target_os = "linux")]
        {
            if mode != IoMode::Buffered {
                opts.custom_flags(libc::O_DIRECT);
            }
        }
        let file = match opts.open(path) {
            Ok(f) => f,
            Err(e) => {
                // O_DIRECT 不被文件系统支持（如 tmpfs）→ 回退 buffered，如实记录
                #[cfg(target_os = "linux")]
                {
                    if mode != IoMode::Buffered && e.raw_os_error() == Some(libc::EINVAL) {
                        let mut o2 = std::fs::OpenOptions::new();
                        o2.create_new(true).read(true).write(true);
                        let f = o2.open(path)?;
                        effective = IoMode::Buffered;
                        let _ = e;
                        return Ok(TestFile { file: f, effective_mode: effective });
                    }
                }
                return Err(e);
            }
        };
        #[cfg(target_os = "macos")]
        {
            if mode != IoMode::Buffered {
                use std::os::unix::io::AsRawFd;
                unsafe { libc::fcntl(file.as_raw_fd(), libc::F_NOCACHE, 1); }
            }
        }
        Ok(TestFile { file, effective_mode: effective })
    }

    pub fn read_at(f: &TestFile, off: u64, buf: &mut [u8]) -> io::Result<()> {
        let mut file = &f.file;
        file.seek(SeekFrom::Start(off))?;
        file.read_exact(buf)
    }

    pub fn write_at(f: &TestFile, off: u64, buf: &[u8]) -> io::Result<()> {
        let mut file = &f.file;
        file.seek(SeekFrom::Start(off))?;
        file.write_all(buf)
    }

    pub fn flush(f: &TestFile) -> io::Result<()> {
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::io::AsRawFd;
            if unsafe { libc::fcntl(f.file.as_raw_fd(), libc::F_FULLFSYNC) } == -1 {
                return f.file.sync_all();
            }
            Ok(())
        }
        #[cfg(not(target_os = "macos"))]
        {
            f.file.sync_all()
        }
    }
}

impl TestFile {
    pub fn create(path: &Path, mode: IoMode) -> io::Result<Self> {
        #[cfg(windows)]
        { win::create(path, mode) }
        #[cfg(not(windows))]
        { unix::create(path, mode) }
    }
    pub fn read_at(&self, off: u64, buf: &mut [u8]) -> io::Result<()> {
        #[cfg(windows)]
        { win::read_at(self, off, buf) }
        #[cfg(not(windows))]
        { unix::read_at(self, off, buf) }
    }
    pub fn write_at(&self, off: u64, buf: &[u8]) -> io::Result<()> {
        #[cfg(windows)]
        { win::write_at(self, off, buf) }
        #[cfg(not(windows))]
        { unix::write_at(self, off, buf) }
    }
    pub fn flush(&self) -> io::Result<()> {
        #[cfg(windows)]
        { win::flush(self) }
        #[cfg(not(windows))]
        { unix::flush(self) }
    }
    pub fn cache_mode_name(&self) -> &'static str {
        match self.effective_mode {
            IoMode::NoCache => {
                #[cfg(target_os = "macos")]
                { "F_NOCACHE (page cache bypassed); final F_FULLFSYNC" }
                #[cfg(target_os = "linux")]
                { "O_DIRECT; final fsync" }
                #[cfg(windows)]
                { "FILE_FLAG_NO_BUFFERING; final FlushFileBuffers" }
                #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
                { "no-cache (platform)" }
            }
            IoMode::NoCacheWriteThrough => "no-cache + write-through",
            IoMode::Buffered => "buffered (Direct I/O unavailable on this filesystem — recorded honestly)",
        }
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe { win::close(self.handle) }
    }
}

/// 请求的 no-cache 模式（平台自适应）
pub fn request_nocache() -> IoMode { IoMode::NoCache }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligned_buf_properties() {
        let mut b = AlignedBuf::new(8192, 0xA5);
        assert_eq!(b.as_slice()[0], 0xA5);
        assert_eq!(b.as_ptr_addr() % 4096, 0);
        b.as_mut_slice()[100] = 0x5A;
        assert_eq!(b.as_slice()[100], 0x5A);
    }

    #[test]
    fn direct_io_roundtrip() {
        let p = std::env::temp_dir().join(format!("ub_plat_{}.tmp", std::process::id()));
        {
            let f = TestFile::create(&p, request_nocache()).unwrap();
            let w = AlignedBuf::new(4096, 0x5A);
            f.write_at(0, w.as_slice()).unwrap();
            f.write_at(8192, w.as_slice()).unwrap();
            f.flush().unwrap();
            let mut r = AlignedBuf::new(4096, 0);
            f.read_at(8192, r.as_mut_slice()).unwrap();
            assert_eq!(r.as_slice()[0], 0x5A);
            println!("effective cache mode: {}", f.cache_mode_name());
        }
        std::fs::remove_file(&p).unwrap();
    }
}

impl AlignedBuf {
    fn as_ptr_addr(&self) -> usize { self.ptr as usize }
}