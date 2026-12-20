fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app_icon.ico");
        res.set("ProductName", "Dota 2 Silencer");
        res.set("FileDescription", "Dota 2 Silencer");
        res.set("ProductVersion", "2.4.0");
        res.set("FileVersion", "2.4.0");
        res.set("OriginalFilename", "DotaSoundSilencer.exe");
        res.set("LegalCopyright", "Qoonolite");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Не удалось встроить ресурсы Windows: {e}");
        }
    }
}
