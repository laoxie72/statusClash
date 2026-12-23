use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/status.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let gnu = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu";
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(if gnu {
        "status.o"
    } else {
        "status.res"
    });
    let mut cmd = Command::new(if gnu { "windres" } else { "rc.exe" });
    if gnu {
        cmd.args(["-O", "coff", "-o"]).arg(&out);
    } else {
        cmd.arg("/fo").arg(&out);
    }
    assert!(
        cmd.arg("assets/status.rc")
            .status()
            .expect("Windows resource compiler required")
            .success()
    );
    println!("cargo:rustc-link-arg-bin=statusClash={}", out.display());
}
