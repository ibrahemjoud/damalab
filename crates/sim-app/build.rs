fn main() {
    println!("cargo:rerun-if-changed=assets/damalab.ico");
    println!("cargo:rerun-if-changed=assets/damalab.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Err(error) =
            embed_resource::compile("assets/damalab.rc", embed_resource::NONE).manifest_optional()
    {
        panic!("failed to embed Windows icon resource: {error}");
    }
}
