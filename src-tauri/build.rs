fn main() {
    // open.ps1 is embedded in the binary (see folders.rs): rebuild when it changes.
    println!("cargo:rerun-if-changed=open.ps1");
    // The page (../ui) is embedded too: rebuild when any of its files change.
    println!("cargo:rerun-if-changed=../ui");
    tauri_build::build()
}
