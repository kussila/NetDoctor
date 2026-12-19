fn main() {
    println!("cargo:rerun-if-changed=assets/netdoctor.ico");
    println!("cargo:rerun-if-changed=assets/netdoctor.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for(
            "assets/netdoctor.rc",
            ["netdoctor-gui"],
            embed_resource::NONE,
        )
        .manifest_required()
        .expect("Windows icon resource");
    }
}
