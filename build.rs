fn main() {
    slint_build::compile("ui/app.slint").expect("Slint compilation failed");

    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "AsrSleep");
            res.set("FileDescription", "AsrSleep — Windows Sleep Scheduler & Remote");
            res.compile().expect("Failed to embed Windows icon resource");
        }
    }
}
