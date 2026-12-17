use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/keval8solanki/envy/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub dmg_url: String,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches('v');
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch_str = parts.next().unwrap_or("0").split('-').next().unwrap_or("0");
    let patch = patch_str.parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

pub fn parse_latest_release_json(raw: &str) -> Result<ReleaseInfo, String> {
    let parsed: GhRelease =
        serde_json::from_str(raw).map_err(|e| format!("Invalid release JSON: {e}"))?;
    let dmg_url = parsed
        .assets
        .into_iter()
        .find(|a| a.name.ends_with(".dmg"))
        .map(|a| a.browser_download_url)
        .ok_or_else(|| "No .dmg asset found in latest release".to_string())?;
    Ok(ReleaseInfo {
        version: parsed.tag_name,
        dmg_url,
    })
}

pub fn check_for_update() -> Result<Option<ReleaseInfo>, String> {
    let output = Command::new("/usr/bin/curl")
        .args([
            "-fsSL",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: envy-app",
            GITHUB_LATEST_RELEASE_URL,
        ])
        .output()
        .map_err(|e| format!("Failed to run curl: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Update check failed: {}", stderr.trim()));
    }

    let body = String::from_utf8_lossy(&output.stdout);
    let info = parse_latest_release_json(&body)?;
    let current = env!("CARGO_PKG_VERSION");
    if is_newer_version(current, &info.version) {
        Ok(Some(info))
    } else {
        Ok(None)
    }
}

pub fn download_dmg(url: &str) -> Result<PathBuf, String> {
    let dest = std::env::temp_dir().join("Envy-update.dmg");
    let status = Command::new("/usr/bin/curl")
        .args(["-fsSL", "-L", "-o"])
        .arg(&dest)
        .arg(url)
        .status()
        .map_err(|e| format!("Failed to download update: {e}"))?;

    if !status.success() {
        return Err("DMG download failed".into());
    }
    Ok(dest)
}

pub fn current_app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos_dir = exe.parent()?;
    let contents_dir = macos_dir.parent()?;
    let app_dir = contents_dir.parent()?;
    if app_dir.extension().and_then(|e| e.to_str()) == Some("app") {
        Some(app_dir.to_path_buf())
    } else {
        None
    }
}

pub fn apply_dmg_and_restart(dmg_path: &Path) -> Result<(), String> {
    if let Some(app_bundle) = current_app_bundle() {
        let pid = std::process::id();
        let mount_dir = std::env::temp_dir().join("envy_dmg_mount");
        let script = format!(
            "while kill -0 {pid} 2>/dev/null; do sleep 0.2; done; \
             mkdir -p \"{mount}\"; \
             /usr/bin/hdiutil attach \"{dmg}\" -mountpoint \"{mount}\" -nobrowse -quiet && \
             rm -rf \"{app}\" && \
             /usr/bin/ditto \"{mount}/Envy.app\" \"{app}\" && \
             /usr/bin/hdiutil detach \"{mount}\" -quiet; \
             rm -f \"{dmg}\"; \
             /usr/bin/open \"{app}\"",
            pid = pid,
            mount = mount_dir.display(),
            dmg = dmg_path.display(),
            app = app_bundle.display(),
        );
        Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .spawn()
            .map_err(|e| format!("Failed to launch updater: {e}"))?;
        Ok(())
    } else {
        Command::new("/usr/bin/open")
            .arg(dmg_path)
            .spawn()
            .map_err(|e| format!("Failed to open DMG: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(is_newer_version("0.1.0", "1.0.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
    }

    #[test]
    fn parses_github_release_dmg_asset() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "assets": [
                { "name": "checksums.txt", "browser_download_url": "https://example.com/checksums.txt" },
                { "name": "Envy.dmg", "browser_download_url": "https://example.com/Envy.dmg" }
            ]
        }"#;
        let info = parse_latest_release_json(json).unwrap();
        assert_eq!(info.version, "v0.2.0");
        assert_eq!(info.dmg_url, "https://example.com/Envy.dmg");
    }
}
