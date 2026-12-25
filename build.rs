use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/Vibra.rc");
    println!("cargo:rerun-if-changed=THIRD_PARTY.txt");
    let base =
        PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join(r"Windows Kits\10\bin");
    let rc = fs::read_dir(base)
        .unwrap()
        .flatten()
        .map(|x| x.path().join(r"x64\rc.exe"))
        .filter(|p| p.exists())
        .max()
        .expect("Windows SDK rc.exe");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let file = PathBuf::from("assets/Vibra.rc");
    let res = dir.join("icon.res");
    assert!(Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(file)
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={}", res.display());
}
