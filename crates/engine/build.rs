fn main() {
    const SOURCE: &str = "src/kin/memory/ports/macos.c";
    println!("cargo:rerun-if-changed={SOURCE}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new().file(SOURCE).compile("native_listener");
    }
}
