use std::path::Path;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_embedded_cjk_font)");
    println!("cargo:rerun-if-changed=assets/fonts/cjk_sans.otf");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    if Path::new("assets/fonts/cjk_sans.otf").exists() {
        println!("cargo:rustc-cfg=has_embedded_cjk_font");
    }

    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
            && Path::new("../../assets/icon.ico").exists()
        {
            let mut res = winres::WindowsResource::new();
            res.set_icon("../../assets/icon.ico");
            res.compile()
                .expect("failed to embed Windows icon resource");
        }
    }
}
