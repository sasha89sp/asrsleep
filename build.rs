fn main() {
    // Тёмная тема Fluent для обеих платформ (интерфейс как в симуляторе).
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("Slint compilation failed");

    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.png");

    // Иконка и сведения о версии вшиваются только при сборке Windows .exe.
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "AsrSleep");
            res.set("FileDescription", "AsrSleep");
            res.compile().expect("Failed to embed Windows icon resource");
        }
    }
}
