fn main() {
    // sans cela, un changement d'icône n'est pas repris dans l'exe
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}
