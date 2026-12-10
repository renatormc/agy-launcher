fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Antigravity Launcher")
        .set("FileDescription", "Antigravity Launcher")
        .compile()
        .expect("falha ao embutir o ícone");
}
