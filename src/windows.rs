#[cfg(not(windows))] use std::path::Path;

#[cfg(windows)]
mod native {
    use std::{ffi::c_void, os::windows::ffi::OsStrExt, path::Path};
    #[repr(C)]
    struct ShFileOp {
        hwnd: *mut c_void, action: u32, from: *const u16, to: *const u16,
        flags: u16, aborted: i32, mappings: *mut c_void, title: *const u16,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(op: *mut ShFileOp) -> i32;
        fn SHEmptyRecycleBinW(hwnd: *mut c_void, root: *const u16, flags: u32) -> i32;
        fn IsUserAnAdmin() -> i32;
        fn ShellExecuteW(hwnd: *mut c_void, operation: *const u16, file: *const u16, parameters: *const u16, directory: *const u16, show: i32) -> isize;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(root: *const u16, available: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: *mut c_void, attribute: u32, value: *const i32, size: u32) -> i32;
    }
    fn wide(path: &Path) -> Vec<u16> { path.as_os_str().encode_wide().chain([0, 0]).collect() }
    pub fn operar(action: u32, sources: &[&Path], target: Option<&Path>, flags: u16) -> Result<(), String> {
        let mut from = Vec::new();
        for source in sources { from.extend(source.as_os_str().encode_wide()); from.push(0); }
        from.push(0);
        let to = target.map(wide);
        let mut op = ShFileOp { hwnd: std::ptr::null_mut(), action, from: from.as_ptr(),
            to: to.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()), flags, aborted: 0,
            mappings: std::ptr::null_mut(), title: std::ptr::null() };
        let code = unsafe { SHFileOperationW(&mut op) };
        if code == 0 || op.aborted != 0 { Ok(()) } else { Err(format!("Windows: {code}")) }
    }
    pub fn vaciar() -> Result<(), String> {
        let code = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), 1) };
        if code == 0 { Ok(()) } else { Err(format!("Windows: {code}")) }
    }
    pub fn espacio_libre(root: &Path) -> Option<u64> {
        let wide = wide(root);
        let mut available = 0;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(available)
    }
    pub fn espacio_usado(root: &Path) -> Option<u64> {
        let wide = wide(root);
        let (mut total, mut free) = (0, 0);
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
        (ok != 0).then_some(total.saturating_sub(free))
    }
    pub fn es_administrador() -> bool { unsafe { IsUserAnAdmin() != 0 } }
    pub fn reiniciar_como_admin(ruta: &Path) -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        let operation: Vec<u16> = "runas\0".encode_utf16().collect();
        let file = wide(&exe);
        let parametro: Vec<u16> = format!("\"{}\"\0", ruta.display()).encode_utf16().collect();
        unsafe { ShellExecuteW(std::ptr::null_mut(), operation.as_ptr(), file.as_ptr(), parametro.as_ptr(), std::ptr::null(), 1) > 32 }
    }
    pub fn tema_ventana(frame: &eframe::Frame, oscuro: bool) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = frame.window_handle() else { return };
        let RawWindowHandle::Win32(win) = handle.as_raw() else { return };
        let value = i32::from(oscuro);
        let _ = unsafe { DwmSetWindowAttribute(win.hwnd.get() as *mut c_void, 20, &value, 4) };
    }
}

#[cfg(windows)] pub use native::{operar, vaciar, espacio_libre, espacio_usado, es_administrador, reiniciar_como_admin, tema_ventana};
#[cfg(not(windows))] pub fn operar(_action: u32, _sources: &[&Path], _target: Option<&Path>, _flags: u16) -> Result<(), String> { Err("Solo Windows".into()) }
#[cfg(not(windows))] pub fn vaciar() -> Result<(), String> { Err("Solo Windows".into()) }
#[cfg(not(windows))] pub fn espacio_libre(_root: &Path) -> Option<u64> { None }
#[cfg(not(windows))] pub fn espacio_usado(_root: &Path) -> Option<u64> { None }
#[cfg(not(windows))] pub fn es_administrador() -> bool { false }
#[cfg(not(windows))] pub fn reiniciar_como_admin(_ruta: &Path) -> bool { false }
#[cfg(not(windows))] pub fn tema_ventana(_frame: &eframe::Frame, _oscuro: bool) {}

pub const MOVER: u32 = 1;
pub const COPIAR: u32 = 2;
pub const BORRAR: u32 = 3;
pub const A_PAPELERA: u16 = 0x40;
pub const SIN_PREGUNTAR: u16 = 0x10;

