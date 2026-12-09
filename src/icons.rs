//! Iconos oficiales de Windows (los mismos del Explorador), cargados en segundo plano
//! y guardados como texturas de egui. Si algo falla, la interfaz usa su símbolo de siempre.
use crate::{recycle, windows, Entrada};
use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions};
use std::{collections::HashMap, path::PathBuf, sync::mpsc::{self, Receiver, Sender}, thread};

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Consulta { Extension(String), Ruta(PathBuf), Carpeta, Papelera }

type Clave = (Consulta, bool);
type Imagen = (usize, usize, Vec<u8>);

enum Estado { Pendiente, Listo(TextureHandle), Fallo }

pub struct Iconos {
    estados: HashMap<Clave, Estado>,
    peticiones: Sender<Clave>,
    respuestas: Receiver<(Clave, Option<Imagen>)>,
    hogar: Option<PathBuf>,
    contador: usize,
}

fn obtener(consulta: &Consulta, grande: bool) -> Option<Imagen> {
    match consulta {
        Consulta::Extension(e) => windows::icono_extension(e, false, grande),
        Consulta::Carpeta => windows::icono_extension("carpeta", true, grande),
        Consulta::Ruta(p) => windows::icono_ruta(p, grande),
        Consulta::Papelera => windows::icono_stock(if recycle::listar().is_empty() { 31 } else { 32 }, grande),
    }
}

impl Iconos {
    pub fn nuevo(ctx: &egui::Context) -> Self {
        let (envio, recibo) = mpsc::channel::<Clave>();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            windows::iniciar_com();
            while let Ok(clave) = recibo.recv() {
                let imagen = obtener(&clave.0, clave.1);
                if tx.send((clave, imagen)).is_err() { break; }
                ctx.request_repaint();
            }
        });
        let hogar = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
        Self { estados: HashMap::new(), peticiones: envio, respuestas: rx, hogar, contador: 0 }
    }

    /// Convierte en texturas los iconos que el hilo ya terminó de leer.
    pub fn recibir(&mut self, ctx: &egui::Context) {
        while let Ok((clave, imagen)) = self.respuestas.try_recv() {
            let estado = match imagen {
                Some((ancho, alto, rgba)) => {
                    self.contador += 1;
                    let imagen = ColorImage::from_rgba_unmultiplied([ancho, alto], &rgba);
                    Estado::Listo(ctx.load_texture(format!("icono-{}", self.contador), imagen, TextureOptions::LINEAR))
                }
                None => Estado::Fallo,
            };
            self.estados.insert(clave, estado);
        }
    }

    /// Devuelve la textura si ya está lista; si no, la pide y devuelve `None` (se usa el símbolo).
    pub fn textura(&mut self, consulta: Consulta, grande: bool) -> Option<TextureId> {
        let clave = (consulta, grande);
        match self.estados.get(&clave) {
            Some(Estado::Listo(t)) => return Some(t.id()),
            Some(_) => return None,
            None => {}
        }
        let _ = self.peticiones.send(clave.clone());
        self.estados.insert(clave, Estado::Pendiente);
        None
    }

    /// Qué icono corresponde a una fila de la tabla.
    pub fn consulta_entrada(&self, e: &Entrada) -> Consulta {
        if e.carpeta {
            // Las carpetas de tu perfil (Descargas, Documentos...) tienen icono propio.
            return if self.hogar.as_deref().is_some() && self.hogar.as_deref() == e.ruta.parent() {
                Consulta::Ruta(e.ruta.clone())
            } else { Consulta::Carpeta };
        }
        let extension = e.ruta.extension().map(|x| format!(".{}", x.to_string_lossy().to_lowercase())).unwrap_or_default();
        // Estos tipos llevan un icono distinto en cada archivo: se leen del propio archivo.
        if matches!(extension.as_str(), ".exe" | ".lnk" | ".ico" | ".scr") { Consulta::Ruta(e.ruta.clone()) }
        else { Consulta::Extension(extension) }
    }
}
