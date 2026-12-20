use std::path::{Path, PathBuf};

const DLL: &str = "steam_api64.dll";

fn main() {
    // Valve's Steam library is not kept in git: copy it from the steamworks-sys crate (which
    // ships Valve's redistributable) before tauri_build checks the bundle resources.
    if std::env::var("CARGO_CFG_WINDOWS").is_ok()
        && let Err(e) = copy_steam_dll()
    {
        panic!("could not find {DLL} in the steamworks-sys crate: {e}");
    }
    tauri_build::build()
}

fn copy_steam_dll() -> Result<(), String> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    let dest = manifest.join(DLL);
    let src = steamworks_sys_dir(&manifest)?
        .join("lib/steam/redistributable_bin/win64")
        .join(DLL);
    println!("cargo:rerun-if-changed={}", src.display());
    let same = std::fs::read(&dest).ok() == std::fs::read(&src).ok();
    if !same {
        std::fs::copy(&src, &dest).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    Ok(())
}

/// The steamworks-sys source folder in Cargo's registry, at the version Cargo.lock pins.
fn steamworks_sys_dir(manifest: &Path) -> Result<PathBuf, String> {
    let lock = std::fs::read_to_string(manifest.join("Cargo.lock")).map_err(|e| e.to_string())?;
    let version = lock
        .split("[[package]]")
        .find(|p| p.contains("name = \"steamworks-sys\""))
        .and_then(|p| p.lines().find_map(|l| l.strip_prefix("version = \"")))
        .and_then(|v| v.strip_suffix('"'))
        .ok_or("steamworks-sys not in Cargo.lock")?;
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".cargo")))
        .ok_or("CARGO_HOME not set")?;
    let name = format!("steamworks-sys-{version}");
    let registry = home.join("registry").join("src");
    std::fs::read_dir(&registry)
        .map_err(|e| format!("{}: {e}", registry.display()))?
        .filter_map(Result::ok)
        .map(|index| index.path().join(&name))
        .find(|p| p.is_dir())
        .ok_or_else(|| format!("{name} not found under {}", registry.display()))
}
