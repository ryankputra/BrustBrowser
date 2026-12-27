use std::process::Command;
use std::path::PathBuf;
use std::env;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" { return; }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let rc = manifest.join("ui/icon.rc");
    let res = out.join("icon.res");
    let prebuilt_res = manifest.join("ui/icon.res");

    println!("cargo:rerun-if-changed=ui/icon.rc");
    println!("cargo:rerun-if-changed=ui/brust.ico");
    println!("cargo:rerun-if-changed=ui/icon.res");

    // find windres (GNU binutils) - try PATH then known locations
    let windres = which_windres();
    if let Some(windres) = windres {
        let status = Command::new(&windres)
            .arg("-I").arg(manifest.join("ui"))
            .arg("-i").arg(&rc)
            .arg("-O").arg("coff")
            .arg("-o").arg(&res)
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg={}", res.display());
                return;
            }
            Ok(s) => {
                println!("cargo:warning=windres failed ({s}); trying prebuilt ui/icon.res");
            }
            Err(e) => {
                println!("cargo:warning=windres not runnable ({e}); trying prebuilt ui/icon.res");
            }
        }
    }

    if prebuilt_res.exists() {
        println!("cargo:rustc-link-arg={}", prebuilt_res.display());
    } else {
        println!("cargo:warning=windres not found and ui/icon.res missing; exe icon not embedded");
    }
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
