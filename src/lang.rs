use std::{collections::HashMap, fs, path::Path};

pub struct Idioma { textos: HashMap<String, String> }

impl Idioma {
    pub fn cargar(codigo: &str) -> Self {
        let mut textos = HashMap::new();
        for contenido in [include_str!("../idiomas/en.json"), include_str!("../idiomas/es.json")]
            .into_iter().chain(if codigo == "es" { Some(include_str!("../idiomas/es.json")) } else { Some(include_str!("../idiomas/en.json")) }) {
            if let Ok(datos) = serde_json::from_str::<HashMap<String, String>>(contenido) {
                textos.extend(datos);
            }
        }
        // Permite añadir idiomas sin recompilar junto al ejecutable.
        if !matches!(codigo, "es" | "en") {
            if let Ok(s) = fs::read_to_string(Path::new("idiomas").join(format!("{codigo}.json"))) {
                if let Ok(datos) = serde_json::from_str::<HashMap<String, String>>(&s) { textos.extend(datos); }
            }
        }
        Self { textos }
    }
    pub fn t<'a>(&'a self, clave: &'a str) -> &'a str { self.textos.get(clave).map(String::as_str).unwrap_or(clave) }
    pub fn fmt(&self, clave: &str, datos: &[(&str, String)]) -> String {
        let mut s = self.t(clave).to_owned();
        for (k, v) in datos { s = s.replace(&format!("{{{k}}}"), v); }
        s
    }
}

