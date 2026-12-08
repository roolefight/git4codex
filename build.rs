fn main() {
    println!("cargo:rerun-if-changed=desktop/assets/syntaxes");
    let mut builder = syntect::parsing::SyntaxSet::load_defaults_newlines().into_builder();
    builder
        .add_from_folder("desktop/assets/syntaxes", true)
        .expect("Bundled syntax definitions must be valid");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    syntect::dumps::dump_to_uncompressed_file(&builder.build(), output.join("syntaxes.pack"))
        .expect("Write compiled syntax definitions");
}
