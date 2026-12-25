//! Legt alle Dateien aus `ui/` in die exe, damit nichts nachgeladen werden muss.
use std::{env, fmt::Write, fs, path::Path};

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

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../ui").canonicalize().unwrap();
    let mut out = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    walk(&root, &root, &mut out);
    out.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("ui_files.rs"), out).unwrap();
}
