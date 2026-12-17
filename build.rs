fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/logo5.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/logo5.ico")
            .compile()
            .expect("No se pudo incluir el icono de ClonNotes");
    }
}
