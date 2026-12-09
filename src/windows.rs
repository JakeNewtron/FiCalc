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
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFileInfoW(path: *const u16, attrs: u32, info: *mut ShFileInfo, size: u32, flags: u32) -> usize;
        fn SHGetStockIconInfo(id: i32, flags: u32, info: *mut ShStockIconInfo) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetIconInfo(icon: *mut c_void, info: *mut IconInfo) -> i32;
        fn DestroyIcon(icon: *mut c_void) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetObjectW(handle: *mut c_void, size: i32, out: *mut c_void) -> i32;
        fn GetDIBits(hdc: *mut c_void, bitmap: *mut c_void, start: u32, lines: u32, bits: *mut c_void, info: *mut BitmapInfoHeader, usage: u32) -> i32;
        fn DeleteObject(handle: *mut c_void) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    }
    #[repr(C)]
    struct ShFileInfo { icono: *mut c_void, indice: i32, atributos: u32, nombre: [u16; 260], tipo: [u16; 80] }
    #[repr(C)]
    struct ShStockIconInfo { cb: u32, icono: *mut c_void, indice_sistema: i32, indice: i32, ruta: [u16; 260] }
    #[repr(C)]
    struct IconInfo { es_icono: i32, hot_x: u32, hot_y: u32, mascara: *mut c_void, color: *mut c_void }
    #[repr(C)]
    struct Bitmap { tipo: i32, ancho: i32, alto: i32, bytes_fila: i32, planos: u16, bits_pixel: u16, bits: *mut c_void }
    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32, ancho: i32, alto: i32, planos: u16, bit_count: u16, compresion: u32,
        size_imagen: u32, x_ppm: i32, y_ppm: i32, usados: u32, importantes: u32,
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
    /// Los iconos se piden desde un hilo propio; hay que inicializar COM en él.
    pub fn iniciar_com() { unsafe { CoInitializeEx(std::ptr::null_mut(), 2); } }
    pub fn fuente_iconos() -> Option<Vec<u8>> {
        let base = std::env::var_os("WINDIR").map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows")).join("Fonts");
        // Segoe Fluent Icons (Windows 11) y, si no existe, Segoe MDL2 Assets (Windows 10).
        ["SegoeIcons.ttf", "segmdl2.ttf"].iter()
            .find_map(|n| std::fs::read(base.join(n)).ok()).filter(|b| b.len() > 1000)
    }
    const SHGFI_ICON: u32 = 0x100;
    const SHGFI_SMALLICON: u32 = 0x1;
    const SHGFI_USEFILEATTRIBUTES: u32 = 0x10;
    fn icono_shell(ruta: &[u16], atributos: u32, usar_atributos: bool, grande: bool) -> Option<(usize, usize, Vec<u8>)> {
        let mut info: ShFileInfo = unsafe { std::mem::zeroed() };
        let mut flags = SHGFI_ICON;
        if !grande { flags |= SHGFI_SMALLICON; }
        if usar_atributos { flags |= SHGFI_USEFILEATTRIBUTES; }
        let ok = unsafe { SHGetFileInfoW(ruta.as_ptr(), atributos, &mut info, std::mem::size_of::<ShFileInfo>() as u32, flags) };
        if ok == 0 || info.icono.is_null() { return None; }
        rgba_de_icono(info.icono)
    }
    /// Icono asociado a una extensión (".iso", ".zip"...), sin que el archivo exista.
    pub fn icono_extension(extension: &str, directorio: bool, grande: bool) -> Option<(usize, usize, Vec<u8>)> {
        let nombre = if extension.is_empty() { "archivo" } else { extension };
        let ruta: Vec<u16> = nombre.encode_utf16().chain([0]).collect();
        icono_shell(&ruta, if directorio { 0x10 } else { 0x80 }, true, grande)
    }
    /// Icono real de un archivo, carpeta o unidad (exe, lnk, Descargas, C:\...).
    pub fn icono_ruta(ruta: &Path, grande: bool) -> Option<(usize, usize, Vec<u8>)> {
        icono_shell(&wide(ruta), 0, false, grande)
    }
    /// Iconos estándar del sistema (31 = papelera vacía, 32 = papelera llena).
    pub fn icono_stock(id: i32, grande: bool) -> Option<(usize, usize, Vec<u8>)> {
        let mut info: ShStockIconInfo = unsafe { std::mem::zeroed() };
        info.cb = std::mem::size_of::<ShStockIconInfo>() as u32;
        let flags = 0x100 | if grande { 0 } else { 0x1 };
        if unsafe { SHGetStockIconInfo(id, flags, &mut info) } < 0 || info.icono.is_null() { return None; }
        rgba_de_icono(info.icono)
    }
    /// Convierte un HICON en píxeles RGBA y lo destruye.
    fn rgba_de_icono(icono: *mut c_void) -> Option<(usize, usize, Vec<u8>)> {
        unsafe {
            let mut info: IconInfo = std::mem::zeroed();
            if GetIconInfo(icono, &mut info) == 0 { DestroyIcon(icono); return None; }
            let resultado = (|| {
                if info.color.is_null() { return None; }
                let mut bm: Bitmap = std::mem::zeroed();
                if GetObjectW(info.color, std::mem::size_of::<Bitmap>() as i32, (&mut bm as *mut Bitmap).cast()) == 0 { return None; }
                let (ancho, alto) = (bm.ancho, bm.alto);
                if ancho <= 0 || alto <= 0 { return None; }
                let n = ancho as usize * alto as usize;
                let cabecera = || BitmapInfoHeader { size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    ancho, alto: -alto, planos: 1, bit_count: 32, compresion: 0,
                    size_imagen: 0, x_ppm: 0, y_ppm: 0, usados: 0, importantes: 0 };
                let hdc = GetDC(std::ptr::null_mut());
                if hdc.is_null() { return None; }
                let mut color = vec![0u8; n * 4];
                let mut mascara = vec![0u8; n * 4];
                let ok_color = GetDIBits(hdc, info.color, 0, alto as u32, color.as_mut_ptr().cast(), &mut cabecera(), 0);
                let ok_mascara = !info.mascara.is_null()
                    && GetDIBits(hdc, info.mascara, 0, alto as u32, mascara.as_mut_ptr().cast(), &mut cabecera(), 0) != 0;
                ReleaseDC(std::ptr::null_mut(), hdc);
                if ok_color == 0 { return None; }
                // Los iconos antiguos no traen canal alfa: la transparencia sale de la máscara.
                let con_alfa = color.chunks_exact(4).any(|p| p[3] != 0);
                for i in 0..n {
                    let (b, g, r, a) = (color[i * 4], color[i * 4 + 1], color[i * 4 + 2], color[i * 4 + 3]);
                    let a = if con_alfa { a } else if ok_mascara && mascara[i * 4] != 0 { 0 } else { 255 };
                    color[i * 4] = r; color[i * 4 + 1] = g; color[i * 4 + 2] = b; color[i * 4 + 3] = a;
                }
                Some((ancho as usize, alto as usize, color))
            })();
            if !info.color.is_null() { DeleteObject(info.color); }
            if !info.mascara.is_null() { DeleteObject(info.mascara); }
            DestroyIcon(icono);
            resultado
        }
    }
    pub fn tema_ventana(frame: &eframe::Frame, oscuro: bool) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = frame.window_handle() else { return };
        let RawWindowHandle::Win32(win) = handle.as_raw() else { return };
        let value = i32::from(oscuro);
        let _ = unsafe { DwmSetWindowAttribute(win.hwnd.get() as *mut c_void, 20, &value, 4) };
    }
}

#[cfg(windows)] pub use native::{operar, vaciar, espacio_libre, espacio_usado, es_administrador, reiniciar_como_admin, tema_ventana,
    iniciar_com, fuente_iconos, icono_extension, icono_ruta, icono_stock};
#[cfg(not(windows))] pub fn operar(_action: u32, _sources: &[&Path], _target: Option<&Path>, _flags: u16) -> Result<(), String> { Err("Solo Windows".into()) }
#[cfg(not(windows))] pub fn vaciar() -> Result<(), String> { Err("Solo Windows".into()) }
#[cfg(not(windows))] pub fn espacio_libre(_root: &Path) -> Option<u64> { None }
#[cfg(not(windows))] pub fn espacio_usado(_root: &Path) -> Option<u64> { None }
#[cfg(not(windows))] pub fn es_administrador() -> bool { false }
#[cfg(not(windows))] pub fn reiniciar_como_admin(_ruta: &Path) -> bool { false }
#[cfg(not(windows))] pub fn tema_ventana(_frame: &eframe::Frame, _oscuro: bool) {}
#[cfg(not(windows))] pub fn iniciar_com() {}
#[cfg(not(windows))] pub fn fuente_iconos() -> Option<Vec<u8>> { None }
#[cfg(not(windows))] pub fn icono_extension(_e: &str, _d: bool, _g: bool) -> Option<(usize, usize, Vec<u8>)> { None }
#[cfg(not(windows))] pub fn icono_ruta(_r: &Path, _g: bool) -> Option<(usize, usize, Vec<u8>)> { None }
#[cfg(not(windows))] pub fn icono_stock(_id: i32, _g: bool) -> Option<(usize, usize, Vec<u8>)> { None }

pub const MOVER: u32 = 1;
pub const COPIAR: u32 = 2;
pub const BORRAR: u32 = 3;
pub const A_PAPELERA: u16 = 0x40;
pub const SIN_PREGUNTAR: u16 = 0x10;

