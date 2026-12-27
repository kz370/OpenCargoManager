fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=icons/ocmc.ico");
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("icons/ocmc.ico");
        res.set("ProductName", "OpenCargoManager CLI");
        res.set("FileDescription", "OpenCargoManager command-line tool");
        res.set("OriginalFilename", "ocmc.exe");
        res.compile()
            .expect("failed to embed Windows icon resource into ocmc.exe");
    }
}
