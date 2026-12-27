//! Legt alle Dateien aus `ui/` in die exe, damit nichts nachgeladen werden muss.
//! Dazu Programmsymbol, Versionsangaben und Manifest.
use std::{env, fmt::Write, fs, path::Path};

#[allow(dead_code)]
#[path = "src/brand.rs"]
mod brand;

fn walk(dir: &Path, root: &Path, out: &mut String) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, root, out);
        } else {
            println!("cargo:rerun-if-changed={}", path.display());
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            writeln!(out, "({name:?}, include_bytes!({:?})),", path.to_string_lossy()).unwrap();
        }
    }
}

/// Das Symbol bekommt die Nummer 1, `window.rs` lädt es unter dieser Nummer.
fn resources() {
    let icon = "../../assets/logo/pellucid.ico";
    println!("cargo:rerun-if-changed={icon}");
    println!("cargo:rerun-if-changed=pellucid.manifest");
    println!("cargo:rerun-if-changed=src/brand.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon_with_id(icon, "1")
        .set("ProductName", brand::NAME)
        .set("FileDescription", brand::NAME)
        .set("ProductVersion", brand::VERSION)
        .set("FileVersion", brand::VERSION)
        .set("OriginalFilename", "pellucid.exe")
        .set("LegalCopyright", "MPL-2.0 (source code), GPL-3.0 (program)")
        .set_manifest(&fs::read_to_string("pellucid.manifest").unwrap().replace("{NAME}", brand::NAME).replace("{VERSION}", brand::VERSION))
        .compile()
        .unwrap();
}

fn main() {
    resources();
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../ui").canonicalize().unwrap();
    let mut out = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    walk(&root, &root, &mut out);
    out.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("ui_files.rs"), out).unwrap();
}
