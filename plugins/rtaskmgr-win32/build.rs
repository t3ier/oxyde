fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    // icône + version + manifeste (Common Controls v6) en une seule ressource
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();
}
