fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=assets/app.ico");
        if let Err(error) = winresource::WindowsResource::new()
            .set_icon("assets/app.ico")
            .set("FileDescription", "HyperXCompanion")
            .compile()
        {
            println!("cargo:warning=The app icon was not embedded: {error}");
        }
    }
}
