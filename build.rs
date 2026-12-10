fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // O ícone só é embutido quando se compila no próprio Windows (precisa do rc.exe).
    if cfg!(windows) && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "Antigravity Launcher")
            .set("FileDescription", "Antigravity Launcher")
            .compile()
            .expect("falha ao embutir o ícone");
    }
}
