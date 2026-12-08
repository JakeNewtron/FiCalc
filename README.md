# FiCalc en Rust

Esta carpeta contiene una versión de escritorio independiente, escrita en Rust. El proyecto Python original permanece en `../FiCalc/`.

## Compilar en Windows

1. Instala Rust desde [rustup.rs](https://rustup.rs/) y selecciona la instalación predeterminada. Instala también las herramientas de compilación de C++ de Visual Studio (MSVC) si el instalador las solicita.
2. Abre una terminal nueva en esta carpeta.
3. Ejecuta:

```powershell
cargo build --release
```

El programa quedará en `target\release\ficalc.exe`. Para ejecutarlo:

```powershell
.\target\release\ficalc.exe
```

Puedes pasar una carpeta inicial: `.\target\release\ficalc.exe C:\Users\TuUsuario\Downloads`.

Para desarrollo, `cargo run` compila y abre la aplicación. Cargo descarga `eframe`, `serde_json` y `chrono` la primera vez, así que requiere Internet en ese momento.

## Funciones

Navegación por carpetas y unidades, historial, búsqueda, orden por columna, cálculo de tamaños sin bloquear la interfaz, barras de porcentaje, copiar, cortar, pegar, crear carpetas, renombrar, borrar, ver y restaurar elementos de la papelera y cambiar idioma o tema. En Preferencias puedes elegir de 1 a 16 hilos para el siguiente cálculo. El cálculo omite enlaces y uniones de directorios para evitar contar archivos dos veces.

Durante el cálculo, la barra inferior muestra los bytes contados. En la raíz de una unidad o si ya hay tamaños en caché, muestra un total **aproximado** y un porcentaje de bytes. En otras carpetas muestra el porcentaje de carpetas principales terminadas; ese porcentaje puede avanzar a saltos si una carpeta es mucho mayor que otra. Los hilos comparten también las subcarpetas encontradas, así que una sola carpeta grande puede aprovechar varios hilos.

La interfaz usa egui y no reproduce exactamente el aspecto de PySide6. El portapapeles de archivos de esta versión funciona dentro de FiCalc; todavía no comparte archivos con el Explorador de Windows. Los textos se incluyen desde `idiomas/en.json` y `idiomas/es.json`; cambia esos archivos y recompila para modificar los textos incluidos.

El proyecto se comprobó con `cargo test --offline` y `cargo build --release --offline` usando `eframe` 0.38.0.
