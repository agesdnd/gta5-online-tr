use std::env;
use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let rc_file = Path::new("assets/app.rc");
    let ico_file = Path::new("assets/app.ico");
    if !rc_file.exists() || !ico_file.exists() {
        return;
    }

    let out_dir = match env::var("OUT_DIR") {
        Ok(d) => d,
        Err(_) => return,
    };
    let res_out = Path::new(&out_dir).join("app.res");

    if let Some(rc) = find_rc_exe() {
        let status = Command::new(rc)
            .args(["/nologo", "/fo"])
            .arg(&res_out)
            .arg(rc_file)
            .status();
        if let Ok(st) = status {
            if st.success() && res_out.exists() {
                println!(
                    "cargo:rustc-link-arg-bin=gta5-online-tr={}",
                    res_out.display()
                );
                // Avoid duplicate manifest conflicts on MSVC when embedding manifest via .rc
                if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
                    println!("cargo:rustc-link-arg-bin=gta5-online-tr=/MANIFEST:NO");
                }
            }
        }
    }
}

fn find_rc_exe() -> Option<String> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some("rc.exe".into());
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits) {
        let mut dirs: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in dirs.into_iter().rev() {
            let cand = d.join("x64").join("rc.exe");
            if cand.exists() {
                return Some(cand.to_string_lossy().to_string());
            }
        }
    }
    None
}
