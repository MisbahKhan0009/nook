//! Embeds `assets/nook.ico` as the exe icon (used by the Explorer menu entry) when the Windows
//! SDK resource compiler can be found. Otherwise the build carries on without an icon.

fn main() {
    println!("cargo:rerun-if-changed=nook.rc");
    println!("cargo:rerun-if-changed=../../assets/nook.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // `manifest_optional` is Ok when no resource compiler exists; a real failure only warns.
    if let Err(e) = embed_resource::compile("nook.rc", embed_resource::NONE).manifest_optional() {
        println!("cargo:warning=nook icon not embedded: {e}");
    }
}
