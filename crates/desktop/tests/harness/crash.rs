//! Windows: a test program that dies of an access violation says nothing but its exit code (a
//! CI runner keeps no dump). This writes the code, the module and the stack to stderr first.
use std::io::Write as _;
use std::os::windows::ffi::OsStringExt as _;

#[repr(C)]
struct Record {
    code: u32,
    flags: u32,
    next: *const Record,
    address: *const std::ffi::c_void,
    count: u32,
    info: [usize; 15],
}

#[repr(C)]
struct Pointers {
    record: *const Record,
    context: *const std::ffi::c_void,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetUnhandledExceptionFilter(filter: unsafe extern "system" fn(*const Pointers) -> i32) -> *const std::ffi::c_void;
    fn GetModuleHandleExW(flags: u32, address: *const std::ffi::c_void, module: *mut usize) -> i32;
    fn GetModuleFileNameW(module: usize, name: *mut u16, len: u32) -> u32;
    fn RtlCaptureStackBackTrace(skip: u32, count: u32, frames: *mut *const std::ffi::c_void, hash: *mut u32) -> u16;
    fn GetCurrentThreadId() -> u32;
}

/// `module.dll+0x1234` for an address.
fn place(address: *const std::ffi::c_void) -> String {
    // FROM_ADDRESS | UNCHANGED_REFCOUNT
    let (mut module, mut name) = (0usize, [0u16; 260]);
    if unsafe { GetModuleHandleExW(4 | 2, address, &mut module) } == 0 {
        return format!("{address:p}");
    }
    let len = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
    let path = std::path::PathBuf::from(std::ffi::OsString::from_wide(&name[..len]));
    format!("{}+{:#x}", path.file_name().unwrap_or_default().to_string_lossy(), address as usize - module)
}

unsafe extern "system" fn report(p: *const Pointers) -> i32 {
    let r = unsafe { &*(*p).record };
    let mut frames = [std::ptr::null(); 48];
    let n = unsafe { RtlCaptureStackBackTrace(0, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let thread = std::thread::current();
    let mut out = format!(
        "\n=== crash {:#x} at {} (thread {} {}), info {:x?}\n",
        r.code,
        place(r.address),
        unsafe { GetCurrentThreadId() },
        thread.name().unwrap_or("?"),
        &r.info[..(r.count as usize).min(2)]
    );
    for f in &frames[..n] {
        out.push_str(&format!("  {}\n", place(*f)));
    }
    // (Not eprintln: the test runner would keep that to itself.)
    let _ = std::io::stderr().write_all(out.as_bytes());
    0 // and on as before
}

pub fn watch() {
    unsafe { SetUnhandledExceptionFilter(report) };
}
