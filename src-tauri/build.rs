fn main() {
    // open.ps1 and the price table are embedded in the binary: rebuild when they change.
    println!("cargo:rerun-if-changed=open.ps1");
    println!("cargo:rerun-if-changed=prices.json");
    tauri_build::build()
}
