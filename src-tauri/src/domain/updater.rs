use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::models::app_state::UpdateInfo;

const ALLOWED_RELEASE_URL_PREFIX: &str = "https://github.com/JLRolling/QuotaPulse/";
const SETUP_ASSET_NAME: &str = "QuotaPulse-windows-x64-setup.exe";
const PORTABLE_ASSET_NAME: &str = "QuotaPulse-windows-x64-portable.exe";
const LINUX_DEB_ASSET_NAME: &str = "QuotaPulse-linux-amd64.deb";
const LINUX_APPIMAGE_ASSET_NAME: &str = "QuotaPulse-linux-x86_64.AppImage";

/// Target distribution asset preference for GitHub release selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePlatform {
    WindowsInstaller,
    WindowsPortable,
    LinuxAppImage,
    LinuxDeb,
}

/// Installation mode detected for the currently running binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    Portable,
    PerUser,
    PerMachine,
}

#[derive(Debug, Deserialize)]
struct GithubReleasePayload {
    tag_name: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

/// Parses `MAJOR.MINOR.PATCH` semver strings with optional `v` prefix and `-pre` suffix.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `candidate` is strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Validates that release/download URLs belong strictly to the canonical GitHub repository.
pub fn is_trusted_release_url(url: &str) -> bool {
    if !url.starts_with(ALLOWED_RELEASE_URL_PREFIX) {
        return false;
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    !path.split(['/', '\\']).any(|seg| {
        let lower = seg.to_ascii_lowercase();
        seg == ".." || lower == "%2e%2e" || lower == ".%2e" || lower == "%2e."
    })
}

/// Compares a Windows registry install path (which NSIS wraps in double quotes) with an exe directory.
pub fn paths_match_windows_dir(registry_raw: &str, exe_dir: &str) -> bool {
    let norm_reg = registry_raw
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/']);
    let norm_exe = exe_dir
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/']);
    !norm_reg.is_empty() && norm_reg.eq_ignore_ascii_case(norm_exe)
}

/// Normalizes GitHub's `sha256:<hex>` digest field to lowercase 64-char hex.
pub fn normalize_sha256_digest(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix("sha256:")?.trim();
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

/// Computes lowercase SHA-256 hex digest for downloaded update bytes.
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Verifies downloaded bytes match the expected SHA-256 lowercase hex digest.
pub fn verify_sha256_hex(bytes: &[u8], expected_hex: &str) -> bool {
    compute_sha256_hex(bytes) == expected_hex.to_ascii_lowercase()
}

/// Streams `reader` to EOF and verifies its SHA-256 against the expected lowercase hex digest.
pub fn verify_sha256_reader<R: std::io::Read>(
    reader: &mut R,
    expected_hex: &str,
) -> std::io::Result<bool> {
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let mut out = String::with_capacity(64);
    for byte in hasher.finalize() {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out == expected_hex.to_ascii_lowercase())
}

/// Streams `reader` into `writer` with a 64 KiB buffer while validating size, magic header, and SHA-256.
pub fn stream_and_verify_sha256<R: std::io::Read, W: std::io::Write>(
    reader: &mut R,
    writer: &mut W,
    expected_hex: &str,
    min_bytes: u64,
    max_bytes: u64,
    expected_magic: &[u8],
) -> Result<u64, String> {
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    let mut header = Vec::with_capacity(expected_magic.len());

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("failed reading update binary: {e}"))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            return Err("downloaded binary exceeds maximum safe size".to_string());
        }
        if header.len() < expected_magic.len() {
            let need = expected_magic.len() - header.len();
            let take = need.min(n);
            header.extend_from_slice(&buf[..take]);
            if header.len() == expected_magic.len() && header != expected_magic {
                return Err("downloaded payload is not a valid executable".to_string());
            }
        }
        hasher.update(&buf[..n]);
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("failed writing update binary: {e}"))?;
    }

    if total < min_bytes || header != expected_magic {
        return Err("downloaded payload is not a valid executable".to_string());
    }
    writer
        .flush()
        .map_err(|e| format!("failed flushing update binary: {e}"))?;

    let mut out = String::with_capacity(64);
    for byte in hasher.finalize() {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    if out != expected_hex.to_ascii_lowercase() {
        return Err("downloaded update failed SHA-256 integrity check".to_string());
    }
    Ok(total)
}

/// Parses GitHub `/releases/latest` JSON for Windows installer/portable preference.
pub fn parse_github_release(
    raw_json: &str,
    current_version: &str,
    prefer_installer: bool,
) -> Option<UpdateInfo> {
    let target = if prefer_installer {
        UpdatePlatform::WindowsInstaller
    } else {
        UpdatePlatform::WindowsPortable
    };
    parse_github_release_for_target(raw_json, current_version, target)
}

/// Parses GitHub `/releases/latest` JSON and selects the trusted asset for `target`.
pub fn parse_github_release_for_target(
    raw_json: &str,
    current_version: &str,
    target: UpdatePlatform,
) -> Option<UpdateInfo> {
    let release: GithubReleasePayload = serde_json::from_str(raw_json).ok()?;
    if release.draft || release.prerelease {
        return None;
    }

    let tag = release.tag_name?;
    if !is_newer_version(current_version, &tag) {
        return None;
    }

    let release_url = release
        .html_url
        .filter(|u| is_trusted_release_url(u))
        .unwrap_or_else(|| format!("{ALLOWED_RELEASE_URL_PREFIX}releases"));

    let find_asset = |name: &str| release.assets.iter().find(|a| a.name == name);
    let (asset, is_installer) = match target {
        UpdatePlatform::WindowsInstaller => find_asset(SETUP_ASSET_NAME)
            .map(|a| (a, true))
            .or_else(|| find_asset(PORTABLE_ASSET_NAME).map(|a| (a, false)))?,
        UpdatePlatform::WindowsPortable => find_asset(PORTABLE_ASSET_NAME)
            .map(|a| (a, false))
            .or_else(|| find_asset(SETUP_ASSET_NAME).map(|a| (a, true)))?,
        UpdatePlatform::LinuxAppImage => find_asset(LINUX_APPIMAGE_ASSET_NAME)
            .map(|a| (a, false))
            .or_else(|| find_asset(LINUX_DEB_ASSET_NAME).map(|a| (a, true)))?,
        UpdatePlatform::LinuxDeb => find_asset(LINUX_DEB_ASSET_NAME)
            .map(|a| (a, true))
            .or_else(|| find_asset(LINUX_APPIMAGE_ASSET_NAME).map(|a| (a, false)))?,
    };

    if !is_trusted_release_url(&asset.browser_download_url) {
        return None;
    }
    let sha256 = asset.digest.as_deref().and_then(normalize_sha256_digest)?;

    Some(UpdateInfo {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        download_url: asset.browser_download_url.clone(),
        release_url,
        is_installer,
        sha256: Some(sha256),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semantic_versions_correctly() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }

    #[test]
    fn selects_trusted_nsis_or_portable_asset_from_github_release() {
        let payload = r#"{
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/JLRolling/QuotaPulse/releases/tag/v0.3.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "QuotaPulse-windows-x64-setup.exe",
                    "browser_download_url": "https://github.com/JLRolling/QuotaPulse/releases/download/v0.3.0/QuotaPulse-windows-x64-setup.exe",
                    "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                },
                {
                    "name": "QuotaPulse-windows-x64-portable.exe",
                    "browser_download_url": "https://github.com/JLRolling/QuotaPulse/releases/download/v0.3.0/QuotaPulse-windows-x64-portable.exe",
                    "digest": "sha256:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
                }
            ]
        }"#;

        let setup = parse_github_release(payload, "0.2.0", true).expect("update expected");
        assert_eq!(setup.version, "0.3.0");
        assert!(setup.is_installer);
        assert_eq!(
            setup.sha256.as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );

        let portable = parse_github_release(payload, "0.2.0", false).expect("portable expected");
        assert!(!portable.is_installer);
        assert!(portable.download_url.ends_with("-portable.exe"));

        let missing_digest = r#"{
            "tag_name": "v0.3.0",
            "assets": [{
                "name": "QuotaPulse-windows-x64-setup.exe",
                "browser_download_url": "https://github.com/JLRolling/QuotaPulse/releases/download/v0.3.0/QuotaPulse-windows-x64-setup.exe"
            }]
        }"#;
        assert!(parse_github_release(missing_digest, "0.2.0", true).is_none());
    }

    #[test]
    fn rejects_untrusted_download_origins() {
        let evil = r#"{
            "tag_name": "v9.9.9",
            "assets": [
                {
                    "name": "QuotaPulse-windows-x64-setup.exe",
                    "browser_download_url": "https://evil.example.com/payload.exe",
                    "digest": "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                }
            ]
        }"#;
        assert!(parse_github_release(evil, "0.2.0", true).is_none());
    }

    #[test]
    fn verifies_sha256_bytes_strictly() {
        let expected = compute_sha256_hex(b"QuotaPulse-binary");
        assert!(verify_sha256_hex(b"QuotaPulse-binary", &expected));
        assert!(!verify_sha256_hex(b"QuotaPulse-tampered", &expected));
    }

    #[test]
    fn rejects_path_traversal_in_release_urls() {
        assert!(is_trusted_release_url(
            "https://github.com/JLRolling/QuotaPulse/releases/download/v0.3.0/a.exe"
        ));
        assert!(!is_trusted_release_url(
            "https://github.com/JLRolling/QuotaPulse/../Evil/releases/download/v1/a.exe"
        ));
        assert!(!is_trusted_release_url(
            "https://github.com/JLRolling/QuotaPulse/%2e%2e/Evil/a.exe"
        ));
    }

    #[test]
    fn verifies_sha256_from_reader() {
        let expected = compute_sha256_hex(b"QuotaPulse-binary");
        let mut ok: &[u8] = b"QuotaPulse-binary";
        assert!(verify_sha256_reader(&mut ok, &expected).unwrap());
        let mut bad: &[u8] = b"tampered";
        assert!(!verify_sha256_reader(&mut bad, &expected).unwrap());
    }

    #[test]
    fn streams_and_verifies_magic_size_and_sha256() {
        let payload = b"MZQuotaPulse-stream-payload";
        let expected = compute_sha256_hex(payload);
        let mut out = Vec::new();
        let written = stream_and_verify_sha256(
            &mut std::io::Cursor::new(payload),
            &mut out,
            &expected,
            8,
            64,
            b"MZ",
        )
        .unwrap();
        assert_eq!(written, payload.len() as u64);
        assert_eq!(out, payload);

        let mut bad_magic = Vec::new();
        assert!(stream_and_verify_sha256(
            &mut std::io::Cursor::new(b"XXQuotaPulse-stream-payload"),
            &mut bad_magic,
            &expected,
            8,
            64,
            b"MZ",
        )
        .is_err());

        let mut too_big = Vec::new();
        assert!(stream_and_verify_sha256(
            &mut std::io::Cursor::new(payload),
            &mut too_big,
            &expected,
            8,
            10,
            b"MZ",
        )
        .is_err());
    }

    #[test]
    fn normalizes_quoted_windows_install_paths() {
        assert!(paths_match_windows_dir(
            r#""C:\Program Files\QuotaPulse""#,
            r"c:\program files\quotapulse\"
        ));
        assert!(!paths_match_windows_dir("", r"C:\Program Files\QuotaPulse"));
    }

    #[test]
    fn selects_linux_appimage_or_deb_asset_with_sha256() {
        let payload = r#"{
            "tag_name": "v0.4.0",
            "html_url": "https://github.com/JLRolling/QuotaPulse/releases/tag/v0.4.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "QuotaPulse-linux-amd64.deb",
                    "browser_download_url": "https://github.com/JLRolling/QuotaPulse/releases/download/v0.4.0/QuotaPulse-linux-amd64.deb",
                    "digest": "sha256:1111111111111111111111111111111111111111111111111111111111111111"
                },
                {
                    "name": "QuotaPulse-linux-x86_64.AppImage",
                    "browser_download_url": "https://github.com/JLRolling/QuotaPulse/releases/download/v0.4.0/QuotaPulse-linux-x86_64.AppImage",
                    "digest": "sha256:2222222222222222222222222222222222222222222222222222222222222222"
                }
            ]
        }"#;

        let appimage =
            parse_github_release_for_target(payload, "0.3.0", UpdatePlatform::LinuxAppImage)
                .expect("AppImage update expected");
        assert!(!appimage.is_installer);
        assert!(appimage.download_url.ends_with(".AppImage"));

        let deb = parse_github_release_for_target(payload, "0.3.0", UpdatePlatform::LinuxDeb)
            .expect("Deb update expected");
        assert!(deb.is_installer);
        assert!(deb.download_url.ends_with(".deb"));
    }
}
