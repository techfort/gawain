use crate::error::CliError;
use std::path::PathBuf;

/// Returns the directory that *contains* `gawain_core/`.
/// Priority: GAWAIN_SDK_PATH env var → ~/.gawain/sdk/ → dev-mode workspace walk-up.
pub fn find_sdk() -> Option<PathBuf> {
    // 1. Explicit env var
    if let Ok(p) = std::env::var("GAWAIN_SDK_PATH") {
        let path = PathBuf::from(p);
        if path.join("gawain_core").join("Cargo.toml").exists() {
            return Some(path);
        }
    }

    // 2. User installation: ~/.gawain/sdk/
    if let Some(home) = home_dir() {
        let p = home.join(".gawain").join("sdk");
        if p.join("gawain_core").join("Cargo.toml").exists() {
            return Some(p);
        }
    }

    // 3. Dev-mode: walk up from CWD looking for gawain_core/ sibling
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            if dir.join("gawain_core").join("Cargo.toml").exists() {
                return Some(dir);
            }
            if !dir.pop() {
                break;
            }
        }
    }

    None
}

/// Copy the Gawain SDK (gawain_core) from the workspace to ~/.gawain/sdk/.
pub fn install() -> Result<(), CliError> {
    // Locate workspace root by walking up from CWD
    let workspace_root = find_workspace_root()?;
    let core_src = workspace_root.join("gawain_core");

    if !core_src.exists() {
        return Err(CliError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("gawain_core not found at {}", core_src.display()),
        )));
    }

    let dest = sdk_install_dir()?;
    let core_dest = dest.join("gawain_core");

    // Remove and recreate destination
    if core_dest.exists() {
        std::fs::remove_dir_all(&core_dest)?;
    }
    std::fs::create_dir_all(&core_dest)?;

    // Copy source tree
    copy_dir_all(&core_src, &core_dest)?;

    // Rewrite Cargo.toml to remove workspace inheritance
    rewrite_core_cargo_toml(&workspace_root, &core_dest)?;

    println!("Installed gawain_core SDK to {}", core_dest.display());
    Ok(())
}

fn sdk_install_dir() -> Result<PathBuf, CliError> {
    let home = home_dir().ok_or_else(|| {
        CliError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Cannot determine home directory",
        ))
    })?;
    let dir = home.join(".gawain").join("sdk");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn find_workspace_root() -> Result<PathBuf, CliError> {
    let mut dir = std::env::current_dir()?;
    loop {
        let candidate = dir.join("Cargo.toml");
        if candidate.exists() {
            let content = std::fs::read_to_string(&candidate)?;
            if content.contains("[workspace]") {
                return Ok(dir);
            }
        }
        if !dir.pop() {
            break;
        }
    }
    Err(CliError::Io(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "Could not find workspace Cargo.toml",
    )))
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> Result<(), CliError> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dest_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dest_path)?;
        } else {
            std::fs::copy(entry.path(), dest_path)?;
        }
    }
    Ok(())
}

/// Rewrite gawain_core/Cargo.toml in the destination to remove all `*.workspace = true` fields,
/// replacing them with concrete values read from the workspace Cargo.toml.
fn rewrite_core_cargo_toml(
    workspace_root: &std::path::Path,
    core_dest: &std::path::Path,
) -> Result<(), CliError> {
    let ws_toml_path = workspace_root.join("Cargo.toml");
    let ws_content = std::fs::read_to_string(&ws_toml_path)?;
    let ws: toml::Value = toml::from_str(&ws_content)?;

    let pkg = ws
        .get("workspace")
        .and_then(|w| w.get("package"))
        .cloned()
        .unwrap_or(toml::Value::Table(toml::map::Map::new()));

    let version = pkg
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.1.0");
    let edition = pkg
        .get("edition")
        .and_then(|v| v.as_str())
        .unwrap_or("2021");
    let license = pkg
        .get("license")
        .and_then(|v| v.as_str())
        .unwrap_or("MIT OR Apache-2.0");

    let standalone = format!(
        r#"[package]
name        = "gawain_core"
version     = "{version}"
edition     = "{edition}"
license     = "{license}"
description = "Real-time-safe DSP core for the Gawain audio framework"

[features]
default = ["std"]
std     = ["serde/std"]
serde   = ["dep:serde"]

[dependencies]
serde = {{ version = "1", features = ["derive"], optional = true }}
"#
    );

    std::fs::write(core_dest.join("Cargo.toml"), standalone)?;
    Ok(())
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(unix)]
    return std::env::var("HOME").ok().map(PathBuf::from);

    #[cfg(windows)]
    return std::env::var("USERPROFILE").ok().map(PathBuf::from);

    #[cfg(not(any(unix, windows)))]
    return None;
}
