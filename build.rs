fn main() {
    println!("cargo:rerun-if-changed=desktop/assets/app.ico");
    println!("cargo:rerun-if-changed=desktop/assets/syntaxes");
    let mut builder = syntect::parsing::SyntaxSet::load_defaults_newlines().into_builder();
    builder
        .add_from_folder("desktop/assets/syntaxes", true)
        .expect("Bundled syntax definitions must be valid");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    syntect::dumps::dump_to_uncompressed_file(&builder.build(), output.join("syntaxes.pack"))
        .expect("Write compiled syntax definitions");
    if cfg!(windows) && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let kits = std::path::PathBuf::from(
            std::env::var_os("ProgramFiles(x86)").expect("Windows Program Files directory"),
        )
        .join("Windows Kits/10/bin");
        let mut compilers: Vec<_> = std::fs::read_dir(kits)
            .expect("Windows SDK is required to embed the application icon")
            .flatten()
            .map(|entry| entry.path().join("x64/rc.exe"))
            .filter(|path| path.is_file())
            .collect();
        compilers.sort();
        let compiler = compilers
            .last()
            .expect("Windows SDK resource compiler rc.exe");
        let icon = std::env::current_dir()
            .unwrap()
            .join("desktop/assets/app.ico")
            .to_string_lossy()
            .replace('\\', "/");
        let version = std::env::var("CARGO_PKG_VERSION").unwrap();
        let numeric = format!("{},0", version.replace('.', ","));
        let resource = output.join("app.rc");
        std::fs::write(
            &resource,
            format!(
                r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "FileDescription", "GITFROMIDEA"
   VALUE "ProductName", "GITFROMIDEA"
   VALUE "FileVersion", "{version}"
   VALUE "ProductVersion", "{version}"
   VALUE "OriginalFilename", "gitfromidea.exe"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
            ),
        )
        .expect("Write Windows resource definition");
        let compiled = output.join("app.res");
        let status = std::process::Command::new(compiler)
            .arg("/nologo")
            .arg("/fo")
            .arg(&compiled)
            .arg(resource)
            .status()
            .expect("Run Windows resource compiler");
        assert!(
            status.success(),
            "Compile application icon and version resource"
        );
        println!("cargo:rustc-link-arg={}", compiled.display());
    }
}
