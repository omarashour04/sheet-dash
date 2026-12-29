fn main() {
    let template = "../ui/dist-export/template.html";
    println!("cargo:rerun-if-changed={template}");
    println!("cargo:rerun-if-changed=../ui/dist");
    assert!(std::path::Path::new(template).exists(), "build the UI first: cd ui && npm run build");
    tauri_build::build()
}
