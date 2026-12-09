use crate::icons::Consulta;
use crate::{egui, recycle, tamano, fecha, windows, Dialogo, Entrada, FiCalc, Orden, Idioma};
use std::{path::PathBuf, sync::atomic::Ordering, time::Duration};
use egui::{Align, Align2, Color32, FontId, Key, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};

const FONDO: Color32 = Color32::from_rgb(32, 32, 32);
const CONTENIDO: Color32 = Color32::from_rgb(25, 25, 25);
const CONTROL: Color32 = Color32::from_rgb(45, 45, 45);
const SUAVE: Color32 = Color32::from_rgb(197, 197, 197);
const BLANCO: Color32 = Color32::WHITE;
const ACENTO: Color32 = Color32::from_rgb(76, 194, 255);
const SELECCION: Color32 = Color32::from_rgb(77, 77, 77);

fn hijo(ui: &mut Ui, rect: Rect, layout: Layout) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
    child.set_clip_rect(rect);
    child.spacing_mut().item_spacing = Vec2::ZERO;
    child
}

impl FiCalc {
    pub fn dibujar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.recibir_calculo();
        self.iconos.recibir(&ctx);
        self.shortcut(&ctx);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let w = ui.available_width();
        let h = ui.available_height();
        let (barra, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
        self.barra(ui, barra);
        let pie_h = if self.progreso.is_some() { 48.0 } else { 24.0 };
        let cuerpo_h = (h - 54.0 - pie_h).max(0.0);
        let (cuerpo, _) = ui.allocate_exact_size(vec2(w, cuerpo_h), Sense::hover());
        let lateral = Rect::from_min_size(cuerpo.min, vec2(215.0, cuerpo.height()));
        let tabla = Rect::from_min_max(pos2(lateral.max.x, cuerpo.min.y), cuerpo.max);
        self.lateral(ui, lateral);
        self.tabla(ui, tabla);
        let (estado, _) = ui.allocate_exact_size(vec2(w, pie_h), Sense::hover());
        ui.painter().rect_filled(estado, 0.0, FONDO);
        if let Some((texto, fraccion)) = self.informacion_progreso() {
            ui.painter().text(pos2(estado.min.x + 15.0, estado.min.y + 13.0), Align2::LEFT_CENTER,
                texto, FontId::proportional(12.0), SUAVE);
            let barra = Rect::from_min_size(pos2(estado.min.x + 15.0, estado.min.y + 30.0),
                vec2((estado.width() - 30.0).max(0.0), 7.0));
            ui.painter().rect_filled(barra, 3.0, CONTROL);
            if fraccion > 0.0 {
                ui.painter().rect_filled(Rect::from_min_size(barra.min,
                    vec2(barra.width() * fraccion, barra.height())), 3.0, ACENTO);
            } else {
                let desplazamiento = (ctx.input(|i| i.time) as f32 * 0.35).fract();
                let ancho_pulso = barra.width().min(90.0);
                let pulso = Rect::from_min_size(pos2(barra.min.x + (barra.width() - ancho_pulso) * desplazamiento,
                    barra.min.y), vec2(ancho_pulso, barra.height()));
                ui.painter().rect_filled(pulso, 3.0, ACENTO);
            }
        } else {
            ui.painter().text(pos2(estado.min.x + 15.0, estado.center().y), Align2::LEFT_CENTER,
                &self.estado, FontId::proportional(12.0), SUAVE);
        }
        self.mostrar_dialogo(&ctx);
        self.ventanas_auxiliares(&ctx);
        if self.escaner.is_some() { ctx.request_repaint_after(Duration::from_millis(100)); }
    }

    fn informacion_progreso(&self) -> Option<(String, f32)> {
        let progreso = self.progreso.as_ref()?;
        let bytes = self.base_archivos.saturating_add(progreso.bytes.load(Ordering::Relaxed));
        let terminadas = progreso.terminadas.load(Ordering::Relaxed).min(progreso.total);
        if let Some(total) = self.total_estimado {
            let fraccion = (bytes as f64 / total as f64).clamp(0.0, 0.99) as f32;
            let texto = self.textos.fmt("progreso_estimado", &[
                ("actual", tamano(bytes)), ("total", tamano(total)),
                ("porcentaje", format!("{:.1}", fraccion * 100.0)),
            ]);
            Some((texto, fraccion))
        } else {
            let fraccion = if progreso.total == 0 { 0.0 } else {
                (terminadas as f32 / progreso.total as f32).min(0.99)
            };
            let texto = self.textos.fmt("progreso_carpetas", &[
                ("actual", tamano(bytes)), ("terminadas", terminadas.to_string()),
                ("total", progreso.total.to_string()),
                ("porcentaje", format!("{:.1}", fraccion * 100.0)),
            ]);
            Some((texto, fraccion))
        }
    }

    fn barra(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 0.0, FONDO);
        let mut bar = hijo(ui, rect.shrink2(vec2(12.0, 0.0)), Layout::left_to_right(Align::Center));
        bar.spacing_mut().item_spacing.x = 6.0;
        let nombre = |p: &PathBuf| -> String {
            if p == std::path::Path::new("::papelera") { self.textos.t("papelera").to_owned() }
            else { p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string()) }
        };
        let atras = (self.posicion > 0).then(|| self.textos.fmt("atras_a", &[("carpeta", nombre(&self.historial[self.posicion - 1]))]));
        let adelante = (self.posicion + 1 < self.historial.len())
            .then(|| self.textos.fmt("adelante_a", &[("carpeta", nombre(&self.historial[self.posicion + 1]))]));
        let arriba = if self.papelera { None } else {
            self.ruta.parent().map(|p| self.textos.fmt("subir_a", &[("carpeta", nombre(&p.to_path_buf()))]))
        };
        let refrescar = Some(self.textos.t("actualizar").to_owned());
        // Códigos de Segoe Fluent Icons: atrás, adelante, subir, actualizar.
        for (accion, (glifo, alterno, tip)) in [("\u{E72B}", "←", atras), ("\u{E72A}", "→", adelante),
            ("\u{E74A}", "↑", arriba), ("\u{E72C}", "⟳", refrescar)].into_iter().enumerate()
        {
            if self.boton_nav(&mut bar, glifo, alterno, tip.as_deref()) {
                match accion { 0 => self.navegar(-1), 1 => self.navegar(1), 2 => self.subir(), _ => self.recargar() }
            }
        }
        let ruta_w = (rect.width() - 725.0).max(170.0);
        let ruta = egui::TextEdit::singleline(&mut self.campo_ruta).desired_width(ruta_w)
            .min_size(vec2(ruta_w, 34.0)).align(Align2::LEFT_CENTER).margin(egui::Margin::symmetric(8, 0))
            .background_color(CONTROL).text_color(BLANCO);
        let r = bar.add_sized([ruta_w, 34.0], ruta);
        if r.lost_focus() && bar.input(|i| i.key_pressed(Key::Enter)) { self.calcular(); }
        bar.add_sized([220.0, 34.0], egui::TextEdit::singleline(&mut self.filtro)
            .min_size(vec2(220.0, 34.0)).align(Align2::LEFT_CENTER).margin(egui::Margin::symmetric(8, 0))
            .hint_text(self.textos.t("buscar")).background_color(CONTROL).text_color(BLANCO));
        let titulo = if self.papelera { self.textos.t("vaciar") } else if self.escaner.is_some() { self.textos.t("calculando") } else { self.textos.t("calcular") };
        let principal = egui::Button::new(RichText::new(titulo).color(Color32::BLACK))
            .fill(ACENTO).stroke(Stroke::NONE).corner_radius(5);
        if bar.add_enabled(self.escaner.is_none(), principal.min_size(vec2(136.0, 34.0))).clicked() {
            if self.papelera { self.dialogo = Some(Dialogo::Vaciar); } else { self.calcular(); }
        }
        if !windows::es_administrador() {
            if bar.add_sized([112.0, 34.0], egui::Button::new(RichText::new(self.textos.t("administrador")).color(BLANCO)).fill(CONTROL)).clicked() {
                if windows::reiniciar_como_admin(&self.ruta) { bar.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
            }
        }
        if bar.add_sized([36.0, 34.0], egui::Button::new(RichText::new("?").color(BLANCO)).fill(CONTROL)).clicked() { self.ayuda = true; }
    }

    /// Botón de la barra de navegación: cuadrado de fondo al pasar el ratón y tooltip, como el Explorador.
    /// `tip == None` significa desactivado.
    fn boton_nav(&self, ui: &mut Ui, glifo: &str, alterno: &str, tip: Option<&str>) -> bool {
        let activa = tip.is_some();
        let (rect, r) = ui.allocate_exact_size(vec2(36.0, 36.0), if activa { Sense::click() } else { Sense::hover() });
        if activa && r.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, 4.0, Color32::from_rgb(48, 48, 48));
        } else if activa && r.hovered() {
            ui.painter().rect_filled(rect, 4.0, Color32::from_rgb(62, 62, 62));
        }
        let color = if activa { BLANCO } else { Color32::from_rgb(100, 100, 100) };
        let (texto, tamano) = if self.iconos_fuente { (glifo, 16.0) } else { (alterno, 20.0) };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, texto, FontId::proportional(tamano), color);
        let clic = activa && r.clicked();
        if let Some(tip) = tip { r.on_hover_text(tip); }
        clic
    }

    fn lateral(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 0.0, FONDO);
        let lista_rect = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y - 44.0));
        let mut lista = hijo(ui, lista_rect.shrink2(vec2(8.0, 0.0)), Layout::top_down(Align::Min));
        egui::ScrollArea::vertical().id_salt("lateral").show(&mut lista, |ui| {
            ui.add_space(4.0);
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
            if let Some(home) = home {
                for (clave, suffix, icono) in [
                    ("inicio", "", "📁"), ("escritorio", "Desktop", "🖥"),
                    ("descargas", "Downloads", "↓"), ("documentos", "Documents", "▤"),
                    ("imagenes", "Pictures", "▧"), ("musica", "Music", "♫"),
                    ("videos", "Videos", "▶")]
                {
                    let p = home.join(suffix);
                    if p.is_dir() && self.enlace_lateral(ui, icono, Consulta::Ruta(p.clone()), self.textos.t(clave).to_owned(), 40.0) {
                        if let Err(e) = self.ir_a(p, true) { self.estado = e.to_string(); }
                    }
                }
            }
            if self.enlace_lateral(ui, "▥", Consulta::Papelera, self.textos.t("papelera").to_owned(), 40.0) {
                let _ = self.ir_a(PathBuf::from("::papelera"), true);
            }
            #[cfg(windows)] for drive in b'A'..=b'Z' {
                let p = PathBuf::from(format!("{}:\\", drive as char));
                if let Some(libre) = windows::espacio_libre(&p) {
                    let subtitulo = self.textos.fmt("libres", &[("espacio", tamano(libre))]);
                    let label = format!("{}\n{}", p.display(), subtitulo);
                    if self.enlace_lateral(ui, "▰", Consulta::Ruta(p.clone()), label, 54.0) {
                        if let Err(e) = self.ir_a(p, true) { self.estado = e.to_string(); }
                    }
                }
            }
        });
        let pie = Rect::from_min_max(pos2(rect.min.x + 8.0, rect.max.y - 42.0), pos2(rect.max.x - 8.0, rect.max.y));
        let mut pie_ui = hijo(ui, pie, Layout::left_to_right(Align::Center));
        if pie_ui.add_sized([195.0, 38.0], egui::Button::new(RichText::new(format!("⚙   {}", self.textos.t("preferencias"))).color(BLANCO)).frame(false)).clicked() {
            self.preferencias = true;
        }
    }

    fn enlace_lateral(&mut self, ui: &mut Ui, icono: &str, consulta: Consulta, texto: String, altura: f32) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(196.0, altura), Sense::click());
        if r.hovered() { ui.painter().rect_filled(rect.shrink2(vec2(0.0, 2.0)), 4.0, CONTROL); }
        let centro = rect.center().y;
        if let Some(id) = self.iconos.textura(consulta, true) {
            let area = Rect::from_center_size(pos2(rect.min.x + 18.0, centro), vec2(22.0, 22.0));
            ui.painter().image(id, area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            ui.painter().text(pos2(rect.min.x + 8.0, centro), Align2::LEFT_CENTER,
                icono, FontId::proportional(19.0), ACENTO);
        }
        ui.painter().text(pos2(rect.min.x + 36.0, centro), Align2::LEFT_CENTER,
            texto, FontId::proportional(13.0), BLANCO);
        r.clicked()
    }

    fn tabla(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 0.0, CONTENIDO);
        let mut area = hijo(ui, rect.shrink2(vec2(7.0, 0.0)), Layout::top_down(Align::Min));
        let ancho = area.available_width();
        let nombre = (ancho - 140.0 - 175.0 - 100.0 - 190.0).max(170.0);
        let columnas = [nombre, 140.0, 175.0, 100.0, 190.0];
        self.cabecera(&mut area, ancho, columnas);
        let total: u64 = self.entradas.iter().map(|e| e.tamano.unwrap_or(0)).sum();
        let visibles = self.visibles();
        egui::ScrollArea::vertical().id_salt("tabla").auto_shrink([false, false]).show(&mut area, |ui| {
            for e in visibles { self.fila(ui, &e, ancho, columnas, total); }
        });
    }

    fn cabecera(&mut self, ui: &mut Ui, ancho: f32, columnas: [f32; 5]) {
        let (rect, _) = ui.allocate_exact_size(vec2(ancho, 36.0), Sense::hover());
        let titulos = [self.textos.t("col_nombre").to_owned(),
            self.textos.t(if self.papelera { "col_eliminado" } else { "col_modificado" }).to_owned(),
            self.textos.t(if self.papelera { "col_origen" } else { "col_tipo" }).to_owned(),
            self.textos.t("col_tamano").to_owned(),
            self.textos.t(if self.papelera { "col_porcentaje_papelera" } else { "col_porcentaje" }).to_owned()];
        let ordenes = [Orden::Nombre, Orden::Fecha, Orden::Tipo, Orden::Tamano, Orden::Tamano];
        let mut x = rect.min.x;
        for i in 0..5 {
            let cell = Rect::from_min_size(pos2(x, rect.min.y), vec2(columnas[i], 36.0));
            let r = ui.interact(cell, ui.make_persistent_id(("columna", i)), Sense::click());
            if r.clicked() {
                if self.orden == ordenes[i] { self.descendente = !self.descendente; }
                else { self.orden = ordenes[i]; self.descendente = i >= 3; }
            }
            let titulo = if self.orden == ordenes[i] && i != 4 {
                format!("{}  {}", titulos[i], if self.descendente { "▾" } else { "▴" })
            } else { titulos[i].clone() };
            let (pos, align) = if i == 3 { (pos2(cell.max.x - 7.0, cell.center().y), Align2::RIGHT_CENTER) }
                else { (pos2(cell.min.x + 7.0, cell.center().y), Align2::LEFT_CENTER) };
            ui.painter().text(pos, align, titulo, FontId::proportional(13.0), SUAVE);
            x += columnas[i];
        }
        ui.painter().hline(rect.x_range(), rect.max.y - 1.0, Stroke::new(1.0, CONTROL));
    }

    fn fila(&mut self, ui: &mut Ui, e: &Entrada, ancho: f32, columnas: [f32; 5], total: u64) {
        let (rect, r) = ui.allocate_exact_size(vec2(ancho, 30.0), Sense::click());
        if r.clicked() {
            if !ui.input(|i| i.modifiers.ctrl) { self.seleccion.clear(); }
            if !self.seleccion.insert(e.ruta.clone()) { self.seleccion.remove(&e.ruta); }
            self.estado = e.ruta.display().to_string();
        }
        if r.secondary_clicked() && !self.seleccion.contains(&e.ruta) {
            self.seleccion.clear(); self.seleccion.insert(e.ruta.clone());
        }
        if r.double_clicked() { self.abrir(e); }
        if self.seleccion.contains(&e.ruta) { ui.painter().rect_filled(rect, 0.0, SELECCION); }
        else if r.hovered() { ui.painter().rect_filled(rect, 0.0, CONTROL); }
        let x = rect.min.x;
        let cy = rect.center().y;
        // Solo se piden los iconos de las filas que se ven en pantalla.
        let textura = if ui.is_rect_visible(rect) {
            let consulta = self.iconos.consulta_entrada(e);
            self.iconos.textura(consulta, ui.ctx().pixels_per_point() > 1.25)
        } else { None };
        if let Some(id) = textura {
            let area = Rect::from_center_size(pos2(x + 17.0, cy), vec2(16.0, 16.0));
            ui.painter().image(id, area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            let icono = if e.carpeta { "📁" } else if e.enlace { "↗" } else { "▤" };
            ui.painter().text(pos2(x + 8.0, cy), Align2::LEFT_CENTER, icono,
                FontId::proportional(16.0), if e.carpeta { Color32::from_rgb(255, 202, 71) } else { SUAVE });
        }
        ui.painter().with_clip_rect(Rect::from_min_max(pos2(x + 31.0, rect.min.y),
            pos2(x + columnas[0] - 5.0, rect.max.y)))
            .text(pos2(x + 31.0, cy), Align2::LEFT_CENTER, &e.nombre, FontId::proportional(13.0), BLANCO);
        let x_fecha = x + columnas[0];
        ui.painter().with_clip_rect(Rect::from_min_max(pos2(x_fecha, rect.min.y),
            pos2(x_fecha + columnas[1] - 4.0, rect.max.y)))
            .text(pos2(x_fecha + 7.0, cy), Align2::LEFT_CENTER, fecha(e.fecha), FontId::proportional(12.0), BLANCO);
        let x_tipo = x_fecha + columnas[1];
        ui.painter().with_clip_rect(Rect::from_min_max(pos2(x_tipo, rect.min.y),
            pos2(x_tipo + columnas[2] - 4.0, rect.max.y)))
            .text(pos2(x_tipo + 7.0, cy), Align2::LEFT_CENTER, &e.tipo, FontId::proportional(12.0), BLANCO);
        let x_tamano = x_tipo + columnas[2];
        ui.painter().text(pos2(x_tamano + columnas[3] - 8.0, cy), Align2::RIGHT_CENTER,
            e.tamano.map(tamano).unwrap_or_else(|| "—".to_owned()), FontId::proportional(12.0), BLANCO);
        let x_porcentaje = x_tamano + columnas[3];
        let fraccion = if total > 0 { e.tamano.unwrap_or(0) as f32 / total as f32 } else { 0.0 };
        let barra = Rect::from_min_size(pos2(x_porcentaje + 7.0, cy - 3.0), vec2(columnas[4] - 62.0, 6.0));
        ui.painter().rect_filled(barra, 3.0, Color32::from_rgb(61, 61, 61));
        if fraccion > 0.0 {
            let fill = Rect::from_min_size(barra.min, vec2((barra.width() * fraccion).max(3.0), 6.0));
            ui.painter().rect_filled(fill, 3.0, ACENTO);
        }
        ui.painter().text(pos2(x_porcentaje + columnas[4] - 7.0, cy), Align2::RIGHT_CENTER,
            format!("{:.1}%", fraccion * 100.0), FontId::proportional(12.0), SUAVE);
        r.context_menu(|ui| self.menu_contextual(ui, e));
    }

    fn menu_contextual(&mut self, ui: &mut Ui, e: &Entrada) {
        if self.papelera {
            if ui.button(self.textos.t("restaurar")).clicked() {
                if let (Some(ficha), Some(original)) = (e.ficha.clone(), e.original.clone()) {
                    let item = recycle::Item { ficha, contenido: e.ruta.clone(), original, tamano: e.tamano.unwrap_or(0), fecha: e.fecha };
                    match recycle::restaurar(&item) { Ok(()) => self.invalidar(), Err(err) => self.estado = err.to_string() }
                }
                ui.close();
            }
        } else {
            if ui.button(self.textos.t("abrir")).clicked() { self.abrir(e); ui.close(); }
            if ui.button(self.textos.t("copiar_ruta")).clicked() { ui.ctx().copy_text(e.ruta.display().to_string()); ui.close(); }
            ui.separator();
            if ui.button(self.textos.t("copiar")).clicked() { self.clipboard = self.elegidos().iter().map(|x| x.ruta.clone()).collect(); self.cortar = false; ui.close(); }
            if ui.button(self.textos.t("cortar")).clicked() { self.clipboard = self.elegidos().iter().map(|x| x.ruta.clone()).collect(); self.cortar = true; ui.close(); }
            if ui.add_enabled(!self.clipboard.is_empty(), egui::Button::new(self.textos.t("pegar"))).clicked() { self.pegar(); ui.close(); }
            ui.separator();
            if ui.button(self.textos.t("nueva_carpeta")).clicked() { self.dialogo = Some(Dialogo::Nueva(String::new())); ui.close(); }
            if ui.button(self.textos.t("renombrar")).clicked() { self.dialogo = Some(Dialogo::Renombrar(e.nombre.clone())); ui.close(); }
        }
        ui.separator();
        if !self.papelera && ui.button(self.textos.t("a_papelera")).clicked() { self.dialogo = Some(Dialogo::Borrar(false)); ui.close(); }
        if ui.button(self.textos.t("eliminar_siempre")).clicked() { self.dialogo = Some(Dialogo::Borrar(true)); ui.close(); }
    }

    fn ventanas_auxiliares(&mut self, ctx: &egui::Context) {
        if self.preferencias {
            let mut abierta = self.preferencias;
            let titulo = self.textos.t("preferencias").to_owned();
            egui::Window::new(titulo).open(&mut abierta).resizable(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(self.textos.t("idioma"));
                    egui::ComboBox::from_id_salt("idioma").selected_text(&self.idioma).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.idioma, "es".into(), "Español");
                        ui.selectable_value(&mut self.idioma, "en".into(), "English");
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(self.textos.t("tema"));
                    egui::ComboBox::from_id_salt("tema").selected_text(&self.tema).show_ui(ui, |ui| {
                        for x in ["system", "light", "dark"] { ui.selectable_value(&mut self.tema, x.into(), x); }
                    });
                });
                ui.add(egui::Slider::new(&mut self.hilos, 1..=16).text(self.textos.t("hilos")))
                    .on_hover_text(self.textos.t("hilos_ayuda"));
                if ui.button("Aplicar").clicked() {
                    self.textos = Idioma::cargar(&self.idioma);
                    self.aplicar_tema(ctx);
                    crate::guardar_config(&self.idioma, &self.tema, self.hilos);
                    self.recargar();
                }
            });
            self.preferencias = abierta;
        }
        if self.ayuda {
            egui::Window::new(self.textos.t("atajos_titulo")).open(&mut self.ayuda).show(ctx, |ui| {
                ui.label("Alt+← / Alt+→: atrás / adelante");
                ui.label("Alt+↑: subir · F5: actualizar · Ctrl+Enter: calcular");
                ui.label("Ctrl+C / X / V: copiar / cortar / pegar");
                ui.label("Ctrl+Shift+N: nueva carpeta · F2: renombrar");
                ui.label("Supr / Shift+Supr: papelera / borrar definitivamente");
            });
        }
    }
}
