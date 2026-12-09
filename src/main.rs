#![cfg_attr(windows, windows_subsystem = "windows")]

mod lang;
mod icons;
mod interface;
mod recycle;
mod scan;
mod windows;

use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, process::Command,
    sync::{atomic::Ordering, mpsc::Receiver, Arc}, time::{Instant, SystemTime}};
use chrono::{DateTime, Local};
use eframe::egui::{self, Key};
use lang::Idioma;

#[derive(Clone)]
struct Entrada {
    nombre: String, ruta: PathBuf, carpeta: bool, enlace: bool,
    tamano: Option<u64>, fecha: SystemTime, tipo: String,
    ficha: Option<PathBuf>, original: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq)]
enum Orden { Nombre, Fecha, Tipo, Tamano }
enum Dialogo { Nueva(String), Renombrar(String), Borrar(bool), Vaciar }

struct FiCalc {
    ruta: PathBuf, campo_ruta: String, filtro: String, entradas: Vec<Entrada>,
    seleccion: HashSet<PathBuf>, historial: Vec<PathBuf>, posicion: usize,
    cache: HashMap<PathBuf, u64>, escaner: Option<Receiver<scan::Resultados>>,
    progreso: Option<Arc<scan::Progreso>>, base_archivos: u64, total_estimado: Option<u64>, hilos: usize,
    inicio: Instant, orden: Orden, descendente: bool,
    papelera: bool, clipboard: Vec<PathBuf>, cortar: bool, dialogo: Option<Dialogo>,
    iconos: icons::Iconos, iconos_fuente: bool,
    idioma: String, textos: Idioma, tema: String, tema_ventana: Option<bool>, preferencias: bool, ayuda: bool, estado: String,
}

/// Carga la fuente de iconos de Windows (Segoe Fluent Icons / MDL2), la de las flechas del Explorador.
fn cargar_fuente_iconos(ctx: &egui::Context) -> bool {
    let Some(bytes) = windows::fuente_iconos() else { return false };
    let mut fuentes = egui::FontDefinitions::default();
    fuentes.font_data.insert("iconos".into(), Arc::new(egui::FontData::from_owned(bytes)));
    fuentes.families.entry(egui::FontFamily::Proportional).or_default().push("iconos".into());
    ctx.set_fonts(fuentes);
    true
}
fn tamano(n: u64) -> String {
    for (unidad, factor) in [("TB", 1_u64 << 40), ("GB", 1 << 30), ("MB", 1 << 20), ("KB", 1 << 10)] {
        if n >= factor { return format!("{:.2} {unidad}", n as f64 / factor as f64); }
    }
    format!("{n} B")
}
fn fecha(t: SystemTime) -> String {
    let d: DateTime<Local> = t.into();
    d.format("%d/%m/%Y %H:%M").to_string()
}
fn clave(ruta: &Path) -> PathBuf { PathBuf::from(ruta.to_string_lossy().to_lowercase()) }
fn config_path() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
        .join("FiCalc-Rust").join("config.json")
}
fn leer_config() -> (String, String, usize) {
    let c = fs::read_to_string(config_path()).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    (c.as_ref().and_then(|v| v["idioma"].as_str()).unwrap_or("es").to_owned(),
     c.as_ref().and_then(|v| v["tema"].as_str()).unwrap_or("dark").to_owned(),
     c.as_ref().and_then(|v| v["hilos"].as_u64()).unwrap_or(1).clamp(1, 16) as usize)
}
fn guardar_config(idioma: &str, tema: &str, hilos: usize) {
    let p = config_path();
    if let Some(parent) = p.parent() { let _ = fs::create_dir_all(parent); }
    let _ = fs::write(p, serde_json::json!({"idioma":idioma,"tema":tema,"hilos":hilos}).to_string());
}

impl FiCalc {
    fn nuevo(ctx: &egui::Context) -> Self {
        let (idioma, tema, hilos) = leer_config();
        let mut app = Self { ruta: PathBuf::new(), campo_ruta: String::new(), filtro: String::new(),
            entradas: vec![], seleccion: HashSet::new(), historial: vec![], posicion: 0,
            cache: HashMap::new(), escaner: None, progreso: None, base_archivos: 0,
            total_estimado: None, hilos, inicio: Instant::now(),
            orden: Orden::Tamano, descendente: true, papelera: false,
            clipboard: vec![], cortar: false, dialogo: None,
            iconos: icons::Iconos::nuevo(ctx), iconos_fuente: cargar_fuente_iconos(ctx), idioma: idioma.clone(),
            textos: Idioma::cargar(&idioma), tema, tema_ventana: None, preferencias: false, ayuda: false, estado: String::new() };
        app.aplicar_tema(ctx);
        let inicial = std::env::args_os().nth(1).map(PathBuf::from)
            .unwrap_or_else(|| {
                #[cfg(windows)] { PathBuf::from("C:\\") }
                #[cfg(not(windows))] { PathBuf::from("/") }
            });
        if let Err(e) = app.ir_a(inicial, true) { app.estado = e.to_string(); }
        app
    }
    fn aplicar_tema(&self, ctx: &egui::Context) {
        if self.tema == "light" {
            ctx.set_theme(egui::ThemePreference::Light);
            ctx.set_visuals(egui::Visuals::light());
        } else {
            ctx.set_theme(egui::ThemePreference::Dark);
            ctx.set_visuals(egui::Visuals::dark());
        }
    }
    fn ir_a(&mut self, ruta: PathBuf, registrar: bool) -> std::io::Result<()> {
        let papelera = ruta == Path::new("::papelera");
        let elementos = if papelera { self.listar_papelera() } else { self.listar(&ruta)? };
        if let Some(progreso) = self.progreso.take() { progreso.cancelado.store(true, Ordering::Relaxed); }
        self.escaner = None;
        if registrar && (self.historial.last() != Some(&ruta) || self.posicion + 1 < self.historial.len()) {
            self.historial.truncate(self.posicion + usize::from(!self.historial.is_empty()));
            self.historial.push(ruta.clone());
            self.posicion = self.historial.len() - 1;
        }
        self.ruta = ruta;
        self.papelera = papelera;
        self.campo_ruta = if papelera { self.textos.t("papelera").to_owned() } else { self.ruta.display().to_string() };
        self.filtro.clear(); self.seleccion.clear(); self.entradas = elementos;
        if let Some(primero) = self.visibles().first() { self.seleccion.insert(primero.ruta.clone()); }
        self.estado = self.textos.fmt("elementos", &[("n", self.entradas.len().to_string())]);
        Ok(())
    }
    fn listar(&self, ruta: &Path) -> std::io::Result<Vec<Entrada>> {
        let mut salida = vec![];
        for item in fs::read_dir(ruta)? {
            let Ok(item) = item else { continue };
            let Ok(md) = item.metadata() else { continue };
            let Ok(ft) = item.file_type() else { continue };
            #[cfg(windows)] let reparse = { use std::os::windows::fs::MetadataExt; md.file_attributes() & 0x400 != 0 };
            #[cfg(not(windows))] let reparse = false;
            let enlace = ft.is_symlink() || reparse;
            let carpeta = md.is_dir();
            let ruta = item.path();
            let nombre = item.file_name().to_string_lossy().to_string();
            let tipo = if enlace { self.textos.t("tipo_enlace").to_owned() }
                else if carpeta { self.textos.t("tipo_carpeta").to_owned() }
                else { self.textos.fmt("tipo_archivo", &[("extension", ruta.extension().unwrap_or_default().to_string_lossy().to_uppercase())]).trim().to_owned() };
            let tamano = if enlace { Some(0) } else if carpeta { self.cache.get(&clave(&ruta)).copied() } else { Some(md.len()) };
            salida.push(Entrada { nombre, ruta, carpeta, enlace, tamano,
                fecha: md.modified().unwrap_or(SystemTime::UNIX_EPOCH), tipo, ficha: None, original: None });
        }
        Ok(salida)
    }
    fn listar_papelera(&self) -> Vec<Entrada> {
        recycle::listar().into_iter().map(|item| Entrada {
            nombre: item.original.file_name().unwrap_or_default().to_string_lossy().to_string(),
            ruta: item.contenido, carpeta: false, enlace: false, tamano: Some(item.tamano),
            fecha: item.fecha, tipo: item.original.parent().unwrap_or(Path::new("")).display().to_string(),
            ficha: Some(item.ficha), original: Some(item.original),
        }).collect()
    }
    fn navegar(&mut self, paso: isize) {
        let n = self.posicion as isize + paso;
        if n >= 0 && (n as usize) < self.historial.len() {
            let ruta = self.historial[n as usize].clone();
            if self.ir_a(ruta, false).is_ok() { self.posicion = n as usize; }
        }
    }
    fn recargar(&mut self) { if let Err(e) = self.ir_a(self.ruta.clone(), false) { self.estado = e.to_string(); } }
    fn calcular(&mut self) {
        let ruta = PathBuf::from(self.campo_ruta.trim_matches('"').trim());
        if ruta != self.ruta && !self.papelera { if let Err(e) = self.ir_a(ruta, true) { self.estado = e.to_string(); return; } }
        if self.papelera { return; }
        let carpetas: Vec<_> = self.entradas.iter().filter(|e| e.carpeta && !e.enlace).map(|e| e.ruta.clone()).collect();
        self.base_archivos = self.entradas.iter().filter(|e| !e.carpeta || e.enlace)
            .map(|e| e.tamano.unwrap_or(0)).sum();
        let cache_completa = carpetas.iter().all(|p| self.cache.contains_key(&clave(p)));
        self.total_estimado = if cache_completa {
            Some(self.base_archivos.saturating_add(carpetas.iter()
                .map(|p| self.cache.get(&clave(p)).copied().unwrap_or(0)).sum::<u64>()))
        } else if self.ruta.parent().is_none() {
            windows::espacio_usado(&self.ruta)
        } else { None }.filter(|n| *n > 0);
        for e in &mut self.entradas { if e.carpeta && !e.enlace { e.tamano = Some(0); } }
        self.inicio = Instant::now();
        let (escaner, progreso) = scan::iniciar(carpetas, self.hilos);
        self.escaner = Some(escaner);
        self.progreso = Some(progreso);
        self.estado = self.textos.t("calculando").to_owned();
    }
    fn recibir_calculo(&mut self) {
        let resultado = self.escaner.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(resultado) = resultado {
            for (p, n) in resultado.tamanos { self.cache.insert(clave(&p), n); }
            for e in &mut self.entradas { if e.carpeta { e.tamano = self.cache.get(&clave(&e.ruta)).copied(); } }
            let total: u64 = self.entradas.iter().map(|e| e.tamano.unwrap_or(0)).sum();
            self.estado = self.textos.fmt("resumen", &[("n", self.entradas.len().to_string()),
                ("total", tamano(total)), ("segundos", format!("{:.2}", self.inicio.elapsed().as_secs_f32()))]);
            if resultado.errores > 0 { self.estado.push_str(&format!(" · {}", self.textos.fmt("sin_permiso", &[("n", resultado.errores.to_string())]))); }
            self.escaner = None;
            self.progreso = None;
        }
    }
    fn elegidos(&self) -> Vec<Entrada> { self.entradas.iter().filter(|e| self.seleccion.contains(&e.ruta)).cloned().collect() }
    fn invalidar(&mut self) { self.cache.clear(); self.recargar(); }
    fn abrir(&mut self, e: &Entrada) {
        if self.papelera { return; }
        if e.carpeta { if let Err(err) = self.ir_a(e.ruta.clone(), true) { self.estado = err.to_string(); } }
        else {
            #[cfg(windows)] { let _ = Command::new("explorer").arg(&e.ruta).spawn(); }
            #[cfg(not(windows))] { let _ = Command::new("xdg-open").arg(&e.ruta).spawn(); }
        }
    }
    fn pegar(&mut self) {
        if self.clipboard.is_empty() || self.papelera { return; }
        let sources: Vec<&Path> = self.clipboard.iter().map(PathBuf::as_path).collect();
        let action = if self.cortar { windows::MOVER } else { windows::COPIAR };
        match windows::operar(action, &sources, Some(&self.ruta), 0x08) {
            Ok(()) => { if self.cortar { self.clipboard.clear(); } self.invalidar(); },
            Err(e) => self.estado = e,
        }
    }
    fn borrar(&mut self, definitivo: bool) {
        let elegidos = self.elegidos();
        if elegidos.is_empty() { return; }
        let mut rutas: Vec<&Path> = elegidos.iter().map(|e| e.ruta.as_path()).collect();
        if self.papelera { rutas.extend(elegidos.iter().filter_map(|e| e.ficha.as_deref())); }
        let flags = windows::SIN_PREGUNTAR | if definitivo || self.papelera { 0 } else { windows::A_PAPELERA | 0x4000 };
        match windows::operar(windows::BORRAR, &rutas, None, flags) {
            Ok(()) => self.invalidar(), Err(e) => self.estado = e,
        }
    }
    fn nombre_valido(nombre: &str) -> bool {
        if nombre.is_empty() || nombre.ends_with('.') || nombre.ends_with(' ') || nombre.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c)) { return false; }
        let principal = nombre.split('.').next().unwrap_or("").to_uppercase();
        !matches!(principal.as_str(), "CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9")
    }
    fn crear_o_renombrar(&mut self, nombre: &str, renombrar: bool) {
        if !Self::nombre_valido(nombre) { self.estado = self.textos.t("nombre_invalido").to_owned(); return; }
        let destino = self.ruta.join(nombre);
        if destino.exists() { self.estado = self.textos.fmt("ya_existe", &[("nombre", nombre.into())]); return; }
        let resultado = if renombrar {
            self.elegidos().first().map(|e| fs::rename(&e.ruta, &destino)).unwrap_or_else(|| Err(std::io::Error::other("Sin selección")))
        } else { fs::create_dir(&destino) };
        match resultado { Ok(()) => { self.invalidar(); self.seleccion.insert(destino); }, Err(e) => self.estado = e.to_string() }
    }
    fn visibles(&self) -> Vec<Entrada> {
        let filtro = self.filtro.to_lowercase();
        let mut v: Vec<_> = self.entradas.iter().filter(|e| e.nombre.to_lowercase().contains(&filtro)).cloned().collect();
        v.sort_by(|a, b| {
            let c = match self.orden {
                Orden::Nombre => a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()),
                Orden::Fecha => a.fecha.cmp(&b.fecha),
                Orden::Tipo => a.tipo.to_lowercase().cmp(&b.tipo.to_lowercase()),
                Orden::Tamano => a.tamano.unwrap_or(0).cmp(&b.tamano.unwrap_or(0)),
            };
            if self.descendente { c.reverse() } else { c }
        });
        v
    }
    fn shortcut(&mut self, ctx: &egui::Context) {
        let (ctrl, shift, alt) = ctx.input(|i| (i.modifiers.ctrl, i.modifiers.shift, i.modifiers.alt));
        if ctx.input(|i| i.key_pressed(Key::F5)) { self.recargar(); }
        if alt && ctx.input(|i| i.key_pressed(Key::ArrowLeft)) { self.navegar(-1); }
        if alt && ctx.input(|i| i.key_pressed(Key::ArrowRight)) { self.navegar(1); }
        if alt && ctx.input(|i| i.key_pressed(Key::ArrowUp)) { self.subir(); }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Enter)) { self.calcular(); }
        if ctrl && ctx.input(|i| i.key_pressed(Key::C)) { self.clipboard = self.elegidos().iter().map(|e| e.ruta.clone()).collect(); self.cortar = false; }
        if ctrl && ctx.input(|i| i.key_pressed(Key::X)) { self.clipboard = self.elegidos().iter().map(|e| e.ruta.clone()).collect(); self.cortar = true; }
        if ctrl && ctx.input(|i| i.key_pressed(Key::V)) { self.pegar(); }
        if ctrl && shift && ctx.input(|i| i.key_pressed(Key::N)) { self.dialogo = Some(Dialogo::Nueva(String::new())); }
        if ctx.input(|i| i.key_pressed(Key::F2)) { if let Some(e) = self.elegidos().first() { self.dialogo = Some(Dialogo::Renombrar(e.nombre.clone())); } }
        if ctx.input(|i| i.key_pressed(Key::Delete)) { self.dialogo = Some(Dialogo::Borrar(shift)); }
    }
    fn subir(&mut self) { if let Some(parent) = self.ruta.parent().map(Path::to_path_buf) { let _ = self.ir_a(parent, true); } }
    fn mostrar_dialogo(&mut self, ctx: &egui::Context) {
        let Some(mut dialogo) = self.dialogo.take() else { return };
        let mut cerrar = false;
        let mut accion = false;
        let titulo = match &dialogo { Dialogo::Nueva(_) => self.textos.t("nueva_carpeta"), Dialogo::Renombrar(_) => self.textos.t("renombrar"), Dialogo::Borrar(_) => self.textos.t("eliminar_siempre"), Dialogo::Vaciar => self.textos.t("vaciar") }.to_owned();
        egui::Window::new(titulo).collapsible(false).resizable(false).show(ctx, |ui| {
            match &mut dialogo {
                Dialogo::Nueva(nombre) | Dialogo::Renombrar(nombre) => { ui.label(self.textos.t("nombre_nuevo")); ui.text_edit_singleline(nombre); },
                Dialogo::Borrar(definitivo) => {
                    let elegidos = self.elegidos();
                    let que = if elegidos.len() == 1 { self.textos.fmt("uno", &[("nombre", elegidos[0].nombre.clone())]) }
                        else { self.textos.fmt("varios", &[("n", elegidos.len().to_string())]) };
                    ui.label(self.textos.fmt(if *definitivo || self.papelera { "preguntar_siempre" } else { "preguntar_papelera" }, &[("que", que)]));
                },
                Dialogo::Vaciar => { ui.label(self.textos.t("preguntar_vaciar")); },
            }
            ui.horizontal(|ui| { if ui.button("Aceptar").clicked() { accion = true; cerrar = true; }
                if ui.button("Cancelar").clicked() { cerrar = true; } });
        });
        if accion { match &dialogo {
            Dialogo::Nueva(nombre) => self.crear_o_renombrar(nombre, false),
            Dialogo::Renombrar(nombre) => self.crear_o_renombrar(nombre, true),
            Dialogo::Borrar(definitivo) => self.borrar(*definitivo),
            Dialogo::Vaciar => match windows::vaciar() { Ok(()) => self.recargar(), Err(e) => self.estado = e },
        }}
        if !cerrar { self.dialogo = Some(dialogo); }
    }
}

impl eframe::App for FiCalc {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let oscuro = self.tema != "light";
        if self.tema_ventana != Some(oscuro) {
            windows::tema_ventana(frame, oscuro);
            self.tema_ventana = Some(oscuro);
        }
        self.dibujar(ui);
    }
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1150.0, 700.0])
        .with_min_inner_size([900.0, 500.0]);
    if let Ok(icon) = image::load_from_memory_with_format(include_bytes!("../ficalc_icon.ico"), image::ImageFormat::Ico) {
        let rgba = icon.to_rgba8();
        viewport = viewport.with_icon(egui::IconData { rgba: rgba.to_vec(), width: rgba.width(), height: rgba.height() });
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("FiCalc", options, Box::new(|cc| Ok(Box::new(FiCalc::nuevo(&cc.egui_ctx)))))
}
