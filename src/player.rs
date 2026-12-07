use anyhow::{Context, Result, ensure};
use std::{path::Path, process::Command};

/// Only existing local media files are passed to mpv; no stream extraction.
pub fn play_local(input: &str) -> Result<()> {
    let path = Path::new(input.trim().trim_matches('"')).canonicalize().context("Select an existing local video file")?;
    ensure!(path.is_file(), "The selected path is not a file");
    let ext = path.extension().and_then(|s|s.to_str()).unwrap_or_default().to_ascii_lowercase();
    ensure!(["mkv","mp4","webm","avi","mov","m4v","ts"].contains(&ext.as_str()), "Unsupported local media extension");
    Command::new("mpv").arg("--hwdec=auto-safe").arg("--save-position-on-quit").arg("--").arg(path).spawn().context("Could not start mpv. Install mpv and add it to PATH")?;
    Ok(())
}
