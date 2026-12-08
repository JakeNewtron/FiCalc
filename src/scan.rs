use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver}, Arc, Mutex,
    },
    thread,
};

pub struct Resultados {
    pub tamanos: Vec<(PathBuf, u64)>,
    pub errores: usize,
}

pub struct Progreso {
    pub bytes: AtomicU64,
    pub terminadas: AtomicUsize,
    pub total: usize,
    pub cancelado: AtomicBool,
    errores: AtomicUsize,
}

struct Tarea {
    ruta: PathBuf,
    raiz: usize,
}

pub fn iniciar(carpetas: Vec<PathBuf>, hilos: usize) -> (Receiver<Resultados>, Arc<Progreso>) {
    let (tx, rx) = mpsc::channel();
    let progreso = Arc::new(Progreso {
        bytes: AtomicU64::new(0),
        terminadas: AtomicUsize::new(0),
        total: carpetas.len(),
        cancelado: AtomicBool::new(false),
        errores: AtomicUsize::new(0),
    });
    // Los trabajadores comparten TODAS las subcarpetas, no solo las carpetas
    // que aparecen en la tabla. Así una carpeta enorme puede usar varios hilos.
    let numero = hilos.clamp(1, 16);
    let (envio, recepcion) = mpsc::channel::<Option<Tarea>>();
    let recepcion = Arc::new(Mutex::new(recepcion));
    let pendientes = Arc::new(AtomicUsize::new(carpetas.len()));
    let por_raiz = Arc::new((0..carpetas.len()).map(|_| AtomicUsize::new(1)).collect::<Vec<_>>());
    for (raiz, ruta) in carpetas.into_iter().enumerate() {
        let _ = envio.send(Some(Tarea { ruta, raiz }));
    }
    if progreso.total == 0 {
        for _ in 0..numero { let _ = envio.send(None); }
    }
    let progreso_hilo = Arc::clone(&progreso);
    thread::spawn(move || {
        let mut trabajadores = Vec::with_capacity(numero);
        for _ in 0..numero {
            let recepcion = Arc::clone(&recepcion);
            let envio = envio.clone();
            let pendientes = Arc::clone(&pendientes);
            let por_raiz = Arc::clone(&por_raiz);
            let progreso = Arc::clone(&progreso_hilo);
            trabajadores.push(thread::spawn(move || {
                let mut directos = Vec::new();
                let mut relaciones = Vec::new();
                loop {
                    // Soltar el mutex antes de leer el disco permite trabajar en paralelo.
                    let siguiente = { recepcion.lock().expect("cola de escaneo").recv() };
                    let Ok(Some(tarea)) = siguiente else { break };
                    let (directo, hijas) = leer_carpeta(&tarea.ruta, &progreso);
                    let n = hijas.len();
                    if n > 0 {
                        pendientes.fetch_add(n, Ordering::Relaxed);
                        por_raiz[tarea.raiz].fetch_add(n, Ordering::Relaxed);
                        for hija in hijas {
                            relaciones.push((hija.clone(), tarea.ruta.clone()));
                            let _ = envio.send(Some(Tarea { ruta: hija, raiz: tarea.raiz }));
                        }
                    }
                    directos.push((tarea.ruta, directo));
                    if por_raiz[tarea.raiz].fetch_sub(1, Ordering::AcqRel) == 1 {
                        progreso.terminadas.fetch_add(1, Ordering::Relaxed);
                    }
                    if pendientes.fetch_sub(1, Ordering::AcqRel) == 1 {
                        for _ in 0..numero { let _ = envio.send(None); }
                    }
                }
                (directos, relaciones)
            }));
        }
        let mut directos = HashMap::new();
        let mut relaciones = Vec::new();
        for trabajador in trabajadores {
            if let Ok((parte, vinculos)) = trabajador.join() {
                directos.extend(parte);
                relaciones.extend(vinculos);
            }
        }
        // Los hijos suman en sus padres desde los niveles más profundos.
        relaciones.sort_unstable_by_key(|(hija, _)| std::cmp::Reverse(hija.components().count()));
        for (hija, padre) in relaciones {
            let bytes = directos.get(&hija).copied().unwrap_or(0_u64);
            let total = directos.entry(padre).or_insert(0_u64);
            *total = total.saturating_add(bytes);
        }
        let errores = progreso_hilo.errores.load(Ordering::Relaxed);
        let _ = tx.send(Resultados { tamanos: directos.into_iter().collect(), errores });
    });
    (rx, progreso)
}

fn leer_carpeta(ruta: &Path, progreso: &Progreso) -> (u64, Vec<PathBuf>) {
    if progreso.cancelado.load(Ordering::Relaxed) { return (0, Vec::new()); }
    let mut total = 0_u64;
    let mut pendiente = 0_u64;
    let mut hijas = Vec::new();
    let entradas = match fs::read_dir(ruta) {
        Ok(entradas) => entradas,
        Err(_) => {
            progreso.errores.fetch_add(1, Ordering::Relaxed);
            return (0, Vec::new());
        }
    };
    for entrada in entradas {
        if progreso.cancelado.load(Ordering::Relaxed) { break; }
        let Ok(entrada) = entrada else {
            progreso.errores.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let Ok(tipo) = entrada.file_type() else {
            progreso.errores.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        if tipo.is_symlink() { continue; }
        let Ok(metadata) = entrada.metadata() else {
            progreso.errores.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 { continue; }
        }
        if tipo.is_dir() {
            hijas.push(entrada.path());
        } else {
            let n = metadata.len();
            total = total.saturating_add(n);
            pendiente = pendiente.saturating_add(n);
            // Evita una operación atómica por archivo sin dejar de actualizar la barra.
            if pendiente >= 1 << 20 {
                progreso.bytes.fetch_add(pendiente, Ordering::Relaxed);
                pendiente = 0;
            }
        }
    }
    progreso.bytes.fetch_add(pendiente, Ordering::Relaxed);
    (total, hijas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varios_hilos_suman_subcarpetas_y_actualizan_progreso() {
        let marca = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let raiz = std::env::temp_dir().join(format!("ficalc-scan-{}-{marca}", std::process::id()));
        fs::create_dir_all(raiz.join("a").join("dentro")).unwrap();
        fs::create_dir_all(raiz.join("b")).unwrap();
        fs::write(raiz.join("a").join("uno"), b"12345").unwrap();
        fs::write(raiz.join("a").join("dentro").join("dos"), b"123").unwrap();
        fs::write(raiz.join("b").join("tres"), b"12").unwrap();
        let (rx, progreso) = iniciar(vec![raiz.join("a"), raiz.join("b")], 2);
        let resultado = rx.recv().unwrap();
        assert_eq!(progreso.bytes.load(Ordering::Relaxed), 10);
        assert_eq!(progreso.terminadas.load(Ordering::Relaxed), 2);
        assert_eq!(resultado.errores, 0);
        assert!(resultado.tamanos.contains(&(raiz.join("a"), 8)));
        assert!(resultado.tamanos.contains(&(raiz.join("a").join("dentro"), 3)));
        assert!(resultado.tamanos.contains(&(raiz.join("b"), 2)));
        let (rx, progreso) = iniciar(vec![raiz.clone()], 12);
        let resultado = rx.recv().unwrap();
        assert_eq!(progreso.total, 1);
        assert_eq!(progreso.terminadas.load(Ordering::Relaxed), 1);
        assert!(resultado.tamanos.contains(&(raiz.clone(), 10)));
        fs::remove_file(raiz.join("a").join("uno")).unwrap();
        fs::remove_file(raiz.join("a").join("dentro").join("dos")).unwrap();
        fs::remove_file(raiz.join("b").join("tres")).unwrap();
        fs::remove_dir(raiz.join("a").join("dentro")).unwrap();
        fs::remove_dir(raiz.join("a")).unwrap();
        fs::remove_dir(raiz.join("b")).unwrap();
        fs::remove_dir(raiz).unwrap();
    }
}

