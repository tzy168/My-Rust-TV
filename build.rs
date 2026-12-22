#[cfg(windows)]
fn find_windres() -> Option<std::path::PathBuf> {
    if std::process::Command::new("windres")
        .arg("--version")
        .output()
        .is_ok()
    {
        return Some(std::path::PathBuf::from("windres"));
    }
    for dir in [
        r"C:\msys64\mingw64\bin",
        r"C:\msys64\ucrt64\bin",
        r"C:\mingw64\bin",
    ] {
        let candidate = std::path::Path::new(dir).join("windres.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(windows)]
fn compile_gnu_fallback(res: &winresource::WindowsResource) -> std::io::Result<()> {
    let windres = find_windres().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "windres.exe not found")
    })?;
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let rc_path = out_dir.join("main_res.rc");
    let obj_path = out_dir.join("main_res.o");
    let pp_path = out_dir.join("rc_pass.cmd");

    res.write_resource_file(&rc_path)?;
    std::fs::write(
        &pp_path,
        "@echo off\r\nfor %%A in (%*) do set \"LAST=%%~A\"\r\ntype \"%LAST%\"\r\n",
    )?;

    let bfd_target = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => &["--target", "pe-x86-64"][..],
        Ok("x86") => &["--target", "pe-i386"][..],
        _ => &[],
    };
    let status = std::process::Command::new(windres)
        .arg("--use-temp-file")
        .arg(format!("--preprocessor={}", pp_path.display()))
        .arg(format!("-I{manifest_dir}"))
        .args(bfd_target)
        .arg(&rc_path)
        .arg(&obj_path)
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other("windres failed to compile resources"));
    }
    println!("cargo:rustc-link-arg-bin=my-rust-tv={}", obj_path.display());
    Ok(())
}

fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "My-Rust-TV")
            .set(
                "FileDescription",
                "My-Rust-TV — Binance USD-M Perpetual Futures Desktop Client",
            )
            .set("LegalCopyright", "MIT License");

        let is_gnu = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
        if is_gnu {
            if res.compile().is_err() {
                compile_gnu_fallback(&res).expect("failed to embed Windows resources via windres");
            }
        } else {
            res.compile().expect("failed to embed Windows resources");
        }
    }
}
