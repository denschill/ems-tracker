fn main() {
    println!("cargo:rerun-if-changed=assets/EMS.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let rc = out.join("icon.rc");
        let obj = out.join("icon.o");
        std::fs::write(&rc, "1 ICON \"assets/EMS.ico\"").unwrap();
        if std::process::Command::new("windres")
            .arg(&rc)
            .arg("-O")
            .arg("coff")
            .arg(&obj)
            .status()
            .is_ok_and(|s| s.success())
        {
            println!("cargo:rustc-link-arg={}", obj.display());
        }
    }
}
