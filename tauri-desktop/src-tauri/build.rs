use flate2::{write::ZlibEncoder, Compression};
use std::{env, fs, io::Write, path::PathBuf};

fn main() {
    let source = PathBuf::from("../../src/data/itemNames");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", source.display());
    for file in fs::read_dir(source).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&fs::read(&path).unwrap()).unwrap();
            fs::write(output.join(path.file_stem().unwrap()).with_extension("zlib"), encoder.finish().unwrap()).unwrap();
        }
    }
    tauri_build::build()
}
