use std::process::Command;

fn main() {
    // ggml's Metal code uses `@available`, which calls `__isPlatformVersionAtLeast`
    // from clang's runtime library. Rust links without default libraries, so it
    // has to be added explicitly.
    let runtime_dir = Command::new("xcrun")
        .args(["clang", "--print-runtime-dir"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string());
    match runtime_dir {
        Some(dir) if !dir.is_empty() => {
            println!("cargo::rustc-link-search=native={dir}");
            println!("cargo::rustc-link-lib=static=clang_rt.osx");
        }
        _ => println!("cargo::warning=Couldn't find clang's runtime library; linking may fail"),
    }
    tauri_build::build()
}
