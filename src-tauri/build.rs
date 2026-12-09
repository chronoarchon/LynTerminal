fn main() {
    // tauri-build 2.7.4 emits `cargo:rustc-link-arg-bins=<resource lib>`, which attaches the
    // Windows Common-Controls v6 manifest only to binaries, leaving `cargo test --lib` and
    // integration tests without it (0xc0000139 STATUS_ENTRYPOINT_NOT_FOUND on TaskDialogIndirect).
    // Promote that directive to `cargo:rustc-link-arg=` on Windows so binaries, integration tests,
    // and library unit tests each link the resource manifest once cleanly (matching tauri-build 2.8+).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var_os("_LYN_TAURI_BUILD_CHILD").is_none()
    {
        if let Ok(exe) = std::env::current_exe() {
            let output = std::process::Command::new(exe)
                .env("_LYN_TAURI_BUILD_CHILD", "1")
                .output()
                .expect("failed executing build script helper");

            use std::io::Write;
            let _ = std::io::stderr().write_all(&output.stderr);

            if !output.status.success() {
                std::process::exit(output.status.code().unwrap_or(1));
            }

            let stdout_str = String::from_utf8_lossy(&output.stdout);
            for line in stdout_str.lines() {
                if let Some(arg) = line.strip_prefix("cargo:rustc-link-arg-bins=") {
                    println!("cargo:rustc-link-arg={}", arg);
                } else {
                    println!("{}", line);
                }
            }
            return;
        }
    }

    tauri_build::build();
}
