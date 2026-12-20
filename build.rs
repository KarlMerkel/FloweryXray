fn main() {
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=app.rc");
    #[cfg(target_os = "windows")]
    {
        let is_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
        let is_release = std::env::var("PROFILE").as_deref() == Ok("release");
        if is_windows && is_release {
            let res = embed_resource::compile("app.rc", embed_resource::NONE);
            res.manifest_optional().ok();
        }
    }
}
