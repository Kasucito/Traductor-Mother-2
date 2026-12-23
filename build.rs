fn main() {
    // Sin esto, el registro de la compilación haría recompilar el programa cada vez.
    println!("cargo:rerun-if-changed=icono.ico");
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icono.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=No se pudo incrustar icono.ico en el .exe: {}", e);
        }
    }
}
