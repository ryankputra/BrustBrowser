use std::process::Command;
use std::path::PathBuf;
use std::env;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" { return; }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let rc = manifest.join("ui/icon.rc");
    let res = out.join("icon.res");

    // find windres (GNU binutils) - try PATH then known locations
    let windres = which_windres();
    let Some(windres) = windres else {
        println!("cargo:warning=windres not found; exe icon not embedded");
        println!("cargo:rerun-if-changed=ui/icon.rc");
        println!("cargo:rerun-if-changed=ui/brust.ico");
        return;
    };

    let status = Command::new(&windres)
        .arg("-I").arg(manifest.join("ui"))
        .arg("-i").arg(&rc)
        .arg("-O").arg("coff")
        .arg("-o").arg(&res)
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg={}", res.display());
        }
        Ok(s) => {
            println!("cargo:warning=windres failed ({s}); exe icon not embedded");
        }
        Err(e) => {
            println!("cargo:warning=windres not runnable ({e}); exe icon not embedded");
        }
    }
    println!("cargo:rerun-if-changed=ui/icon.rc");
    println!("cargo:rerun-if-changed=ui/brust.ico");
}

fn which_windres() -> Option<PathBuf> {
    // PATH
    if let Some(paths) = env::var_os("PATH") {
        for p in env::split_paths(&paths) {
            let cand = p.join("windres.exe");
            if cand.exists() { return Some(cand); }
        }
    }
    // known common locations
    for cand in [
        r"C:\Users\Ryan\AppData\Local\Temp\binutils\mingw64\bin\windres.exe",
        r"C:\msys64\mingw64\bin\windres.exe",
        r"C:\msys64\ucrt64\bin\windres.exe",
    ] {
        let p = PathBuf::from(cand);
        if p.exists() { return Some(p); }
    }
    None
}
