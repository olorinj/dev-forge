fn main() {
    println!("cargo:rerun-if-changed=../forge-gui/assets/icon.ico");
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../forge-gui/assets/icon.ico");
        if let Err(err) = res.compile() {
            eprintln!("cargo:warning=Failed to embed Windows icon resource: {err}");
        }
    }
}
