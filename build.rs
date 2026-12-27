fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/usb_macos.c");
        cc::Build::new().file("src/usb_macos.c").compile("speaker_usb");
        println!("cargo:rustc-link-lib=framework=IOKit");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        return;
    }
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    // 注意：项目路径含空格（Xiaomi C-HUB），windres 传给 cc1 的 -I 参数不加引号会失败，
    // 因此这里只用纯相对路径，不传 -I，生成在工程内的 assets/ 下（不产生外部文件）。
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let ok = std::process::Command::new("windres")
        .args(["--input-format=rc", "--output-format=coff", "assets/app.rc", "-o", "assets/app_icon.o"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bin=xiaomi-speaker-control=assets/app_icon.o");
    } else {
        println!("cargo:warning=windres failed to compile app icon resource");
    }
}
