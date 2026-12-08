use std::{fs, path::PathBuf, process::Command, time::{Duration, SystemTime, UNIX_EPOCH}};

pub struct Item { pub ficha: PathBuf, pub contenido: PathBuf, pub original: PathBuf, pub tamano: u64, pub fecha: SystemTime }

#[cfg(windows)]
pub fn listar() -> Vec<Item> {
    let output = Command::new("whoami").args(["/user", "/fo", "csv", "/nh"]).output();
    let Ok(output) = output else { return vec![] };
    let linea = String::from_utf8_lossy(&output.stdout);
    let Some(sid) = linea.trim().rsplit(',').next().map(|s| s.trim().trim_matches('"')) else { return vec![] };
    let mut items = Vec::new();
    for drive in b'A'..=b'Z' {
        let carpeta = PathBuf::from(format!("{}:\\$Recycle.Bin\\{}", drive as char, sid));
        let Ok(entries) = fs::read_dir(carpeta) else { continue };
        for entry in entries.flatten() {
            let nombre = entry.file_name().to_string_lossy().to_string();
            if !nombre.to_ascii_uppercase().starts_with("$I") { continue; }
            let ficha = entry.path();
            let contenido = ficha.with_file_name(format!("$R{}", &nombre[2..]));
            if !contenido.exists() { continue; }
            let Ok(bytes) = fs::read(&ficha) else { continue; };
            if let Some((original, tamano, fecha)) = ficha_datos(&bytes) {
                items.push(Item { ficha, contenido, original, tamano, fecha });
            }
        }
    }
    items
}

#[cfg(not(windows))] pub fn listar() -> Vec<Item> { Vec::new() }

fn ficha_datos(data: &[u8]) -> Option<(PathBuf, u64, SystemTime)> {
    if data.len() < 28 { return None; }
    let version = i64::from_le_bytes(data[0..8].try_into().ok()?);
    let tamano = i64::from_le_bytes(data[8..16].try_into().ok()?).max(0) as u64;
    let ticks = u64::from_le_bytes(data[16..24].try_into().ok()?);
    let inicio: usize = if version == 2 { 28 } else { 24 };
    let fin = if version == 2 {
        let n = u32::from_le_bytes(data[24..28].try_into().ok()?) as usize;
        inicio.checked_add(n.checked_mul(2)?)?.min(data.len())
    } else { (24 + 520).min(data.len()) };
    if fin < inicio { return None; }
    let caracteres: Vec<u16> = data[inicio..fin].chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]])).take_while(|c| *c != 0).collect();
    let original = PathBuf::from(String::from_utf16(&caracteres).ok()?);
    let unix_ticks = ticks.checked_sub(116_444_736_000_000_000)?;
    let fecha = UNIX_EPOCH + Duration::from_nanos(unix_ticks.saturating_mul(100));
    Some((original, tamano, fecha))
}

pub fn nombre_libre(ruta: &std::path::Path) -> PathBuf {
    if !ruta.exists() { return ruta.to_path_buf(); }
    let stem = ruta.file_stem().unwrap_or_default().to_string_lossy();
    let ext = ruta.extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
    for n in 2.. {
        let candidato = ruta.with_file_name(format!("{stem} ({n}){ext}"));
        if !candidato.exists() { return candidato; }
    }
    unreachable!()
}

pub fn restaurar(item: &Item) -> std::io::Result<()> {
    if let Some(parent) = item.original.parent() { fs::create_dir_all(parent)?; }
    fs::rename(&item.contenido, nombre_libre(&item.original))?;
    fs::remove_file(&item.ficha)
}
