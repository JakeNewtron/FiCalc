fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("ficalc_icon.ico");
        if let Err(e) = res.compile() {
            eprintln!("Error al incrustar el icono: {e}");
            std::process::exit(1);
        }
    }
}