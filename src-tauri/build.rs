fn main() {
    tauri_build::build();
    link_macos_compiler_rt();
}

fn link_macos_compiler_rt() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    let output = std::process::Command::new("clang")
        .arg("-print-resource-dir")
        .output()
        .unwrap_or_else(|error| panic!("clang is required to link the speech engine: {error}"));
    if !output.status.success() {
        panic!("Could not find clang's resource directory.");
    }

    let resource_dir = String::from_utf8(output.stdout)
        .unwrap_or_else(|error| panic!("clang resource directory is not valid UTF-8: {error}"));
    let darwin_lib = std::path::Path::new(resource_dir.trim()).join("lib/darwin");
    let archive = darwin_lib.join("libclang_rt.osx.a");
    if !archive.exists() {
        panic!(
            "The clang runtime library is missing at {}.",
            archive.display()
        );
    }

    println!("cargo:rustc-link-search=native={}", darwin_lib.display());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
