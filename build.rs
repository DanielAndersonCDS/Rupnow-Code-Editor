// Embeds assets/icon.ico into rupnow.exe (native Windows builds and Linux->Windows cross builds).
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if matches!(std::env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("windows")) {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the exe icon: {e}");
        }
    }
}
