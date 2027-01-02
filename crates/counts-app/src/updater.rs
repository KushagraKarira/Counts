use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

pub const GITHUB_REPO: &str = "KushagraKarira/Counts";
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/KushagraKarira/Counts/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/KushagraKarira/Counts/releases";
pub const AUTHOR_URL: &str = "https://kushagrakarira.com";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub html_url: String,
    pub notes: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    UpToDate,
    NoReleasesYet,
    Available(UpdateInfo),
    Installed { version: String },
    Error(String),
}

#[derive(Debug, Clone)]
pub enum UpdaterState {
    Idle,
    Checking,
    UpToDate,
    NoReleasesYet,
    Available(UpdateInfo),
    Downloading { version: String },
    Installed { version: String },
    Error(String),
}

pub struct Updater {
    pub state: UpdaterState,
    rx: Option<Receiver<UpdateEvent>>,
}

impl Default for Updater {
    fn default() -> Self {
        Self {
            state: UpdaterState::Idle,
            rx: None,
        }
    }
}

impl Updater {
    pub fn check_in_background(&mut self, ctx: eframe::egui::Context) {
        if matches!(
            self.state,
            UpdaterState::Checking | UpdaterState::Downloading { .. }
        ) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.state = UpdaterState::Checking;

        thread::spawn(move || {
            let event = match check_latest_release() {
                Ok(ev) => ev,
                Err(e) => UpdateEvent::Error(e),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }

    pub fn install_in_background(&mut self, info: UpdateInfo, ctx: eframe::egui::Context) {
        if matches!(self.state, UpdaterState::Downloading { .. }) {
            return;
        }
        let version = info.version.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.state = UpdaterState::Downloading {
            version: version.clone(),
        };

        thread::spawn(move || {
            let event = match download_and_install(&info) {
                Ok(()) => UpdateEvent::Installed { version },
                Err(e) => UpdateEvent::Error(e),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }

    /// Polls for background updater results. Returns `Some(event)` when a new event arrives.
    pub fn poll(&mut self) -> Option<UpdateEvent> {
        let rx = self.rx.as_ref()?;
        let ev = rx.try_recv().ok()?;
        self.rx = None;
        self.state = match &ev {
            UpdateEvent::UpToDate => UpdaterState::UpToDate,
            UpdateEvent::NoReleasesYet => UpdaterState::NoReleasesYet,
            UpdateEvent::Available(info) => UpdaterState::Available(info.clone()),
            UpdateEvent::Installed { version } => UpdaterState::Installed {
                version: version.clone(),
            },
            UpdateEvent::Error(msg) => UpdaterState::Error(msg.clone()),
        };
        Some(ev)
    }
}

/// Removes leftover `*.old` binary from a previous Windows self-update.
pub fn cleanup_old_binary() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = old_binary_path(&exe);
    if old.exists() {
        let _ = fs::remove_file(old);
    }
}

/// Restarts the application from the updated executable path and exits the current process.
pub fn restart_application() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate executable: {e}"))?;
    std::process::Command::new(exe)
        .spawn()
        .map_err(|e| format!("Failed to relaunch Counts: {e}"))?;
    std::process::exit(0);
}

/// Opens an HTTPS URL in the user's default browser on GNOME Linux or Windows 11.
pub fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = url;
    }
}

/// Opens a local directory in the system file manager (Explorer, Finder, or Linux desktop default).
pub fn open_folder(path: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(path)
        .map_err(|e| format!("Could not access folder {}: {e}", path.display()))?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open Explorer: {e}"))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open file manager: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Could not open Finder: {e}"))?;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    http_client_with_timeout(Duration::from_secs(30))
}

fn download_client() -> Result<reqwest::blocking::Client, String> {
    http_client_with_timeout(Duration::from_secs(180))
}

fn http_client_with_timeout(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(format!("Counts/{CURRENT_VERSION} ({AUTHOR_URL})"))
        .timeout(timeout)
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn platform_asset_candidates() -> &'static [&'static str] {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        &["linux-x86_64", "linux-x86_64.tar.gz"]
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        &["linux-arm64", "linux-arm64.tar.gz"]
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        &["windows-x86_64.exe", "windows-x86_64.zip"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        &["macos-arm64", "macos-arm64.tar.gz"]
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        &["macos-x86_64", "macos-x86_64.tar.gz"]
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64")
    )))]
    {
        &[]
    }
}

fn check_latest_release() -> Result<UpdateEvent, String> {
    let client = http_client()?;
    let resp = client
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;

    if resp.status().as_u16() == 404 {
        return Ok(UpdateEvent::NoReleasesYet);
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub returned HTTP {}", resp.status()));
    }

    let rel: GithubRelease = resp
        .json()
        .map_err(|e| format!("Invalid release metadata: {e}"))?;

    if !is_newer_version(CURRENT_VERSION, &rel.tag_name) {
        return Ok(UpdateEvent::UpToDate);
    }

    let asset = platform_asset_candidates()
        .iter()
        .find_map(|s| rel.assets.iter().find(|a| a.name.ends_with(s)));
    let checksum = asset.and_then(|a| {
        let wanted = format!("{}.sha256", a.name);
        rel.assets.iter().find(|c| c.name == wanted)
    });

    Ok(UpdateEvent::Available(UpdateInfo {
        version: rel.tag_name,
        html_url: rel.html_url,
        notes: rel.body.unwrap_or_default().trim().to_string(),
        asset_name: asset.map(|a| a.name.clone()),
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        checksum_url: checksum.map(|c| c.browser_download_url.clone()),
    }))
}

fn download_and_install(info: &UpdateInfo) -> Result<(), String> {
    let Some(ref asset_url) = info.asset_url else {
        return Err(format!(
            "Release {} does not contain a build for this platform.",
            info.version
        ));
    };
    let client = download_client()?;

    let archive_bytes = client
        .get(asset_url)
        .send()
        .map_err(|e| format!("Download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Download error: {e}"))?
        .bytes()
        .map_err(|e| format!("Failed reading update bytes: {e}"))?;

    // Verify SHA-256 checksum when published alongside the archive
    if let Some(ref sum_url) = info.checksum_url {
        let sum_text = client
            .get(sum_url)
            .send()
            .map_err(|e| format!("Failed to fetch checksum: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Checksum fetch error: {e}"))?
            .text()
            .map_err(|e| format!("Failed reading checksum text: {e}"))?;

        let expected = parse_sha256_file(&sum_text)
            .ok_or_else(|| "Checksum file format was unrecognized".to_string())?;
        let actual = sha256_hex(&archive_bytes);
        if !actual.eq_ignore_ascii_case(&expected) {
            return Err(format!(
                "Update checksum mismatch! Expected {expected}, got {actual}. Update aborted."
            ));
        }
    }

    let binary_bytes = extract_executable(&archive_bytes, info.asset_name.as_deref().unwrap_or(""))?;
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot locate current executable: {e}"))?;
    replace_executable(&current_exe, &binary_bytes)?;
    Ok(())
}

fn extract_executable(archive_bytes: &[u8], asset_name: &str) -> Result<Vec<u8>, String> {
    if asset_name.ends_with(".tar.gz") {
        let gz = flate2::read::GzDecoder::new(Cursor::new(archive_bytes));
        let mut tar = tar::Archive::new(gz);
        for entry in tar.entries().map_err(|e| format!("Invalid tar archive: {e}"))? {
            let mut entry = entry.map_err(|e| format!("Corrupt tar entry: {e}"))?;
            let path = entry.path().map_err(|e| format!("Invalid entry path: {e}"))?;
            if entry.header().entry_type().is_file()
                && path.file_name().and_then(|n| n.to_str()) == Some("counts")
            {
                let mut buf = Vec::new();
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("Failed reading counts binary: {e}"))?;
                return Ok(buf);
            }
        }
        Err("Executable 'counts' was not found inside release archive".to_string())
    } else if asset_name.ends_with(".zip") {
        let mut zip =
            zip::ZipArchive::new(Cursor::new(archive_bytes)).map_err(|e| format!("Invalid zip archive: {e}"))?;
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).map_err(|e| format!("Corrupt zip entry: {e}"))?;
            let name = file
                .name()
                .map_err(|e| format!("Invalid zip entry name: {e}"))?;
            if file.is_file()
                && Path::new(name.as_ref())
                    .file_name()
                    .and_then(|n| n.to_str())
                    == Some("counts.exe")
            {
                let mut buf = Vec::new();
                file.read_to_end(&mut buf)
                    .map_err(|e| format!("Failed reading counts.exe: {e}"))?;
                return Ok(buf);
            }
        }
        Err("Executable 'counts.exe' was not found inside release zip".to_string())
    } else if !asset_name.ends_with(".sha256") && !archive_bytes.is_empty() {
        Ok(archive_bytes.to_vec())
    } else {
        Err(format!("Unsupported release archive format: {asset_name}"))
    }
}

fn replace_executable(current_exe: &Path, new_bytes: &[u8]) -> Result<(), String> {
    let dir = current_exe
        .parent()
        .ok_or_else(|| "Executable has no parent directory".to_string())?;
    let tmp_name = format!(
        ".{}.new",
        current_exe
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("counts")
    );
    let tmp_path = dir.join(tmp_name);

    fs::write(&tmp_path, new_bytes).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            format!(
                "No write permission in {}. Download the update manually from GitHub.",
                dir.display()
            )
        } else {
            format!("Failed writing update file: {e}")
        }
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&tmp_path, perms)
            .map_err(|e| format!("Failed setting executable permissions: {e}"))?;
        fs::rename(&tmp_path, current_exe).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Failed replacing executable: {e}")
        })?;
    }

    #[cfg(windows)]
    {
        let backup = old_binary_path(current_exe);
        let _ = fs::remove_file(&backup);
        fs::rename(current_exe, &backup).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("Failed backing up running executable: {e}")
        })?;
        if let Err(e) = fs::rename(&tmp_path, current_exe) {
            let _ = fs::rename(&backup, current_exe);
            return Err(format!("Failed moving new executable into place: {e}"));
        }
    }

    Ok(())
}

fn old_binary_path(exe: &Path) -> PathBuf {
    let name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("counts");
    exe.with_file_name(format!("{name}.old"))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn parse_sha256_file(contents: &str) -> Option<String> {
    let token = contents.split_whitespace().next()?;
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_lowercase())
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    rev: u64,
    prerelease: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let s = raw.trim().trim_start_matches(['v', 'V']);
    let (without_build, build_meta) = match s.split_once('+') {
        Some((c, b)) => (c, Some(b)),
        None => (s, None),
    };
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    let rev = match (parts.next(), build_meta) {
        (Some(r), _) => r.parse().ok()?,
        (None, Some(b)) => b.split('.').next().and_then(|v| v.parse().ok()).unwrap_or(0),
        (None, None) => 0,
    };
    Some(ParsedVersion {
        major,
        minor,
        patch,
        rev,
        prerelease: pre,
    })
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_version(current), parse_version(candidate)) else {
        return false;
    };
    match (cur.major, cur.minor, cur.patch, cur.rev)
        .cmp(&(cand.major, cand.minor, cand.patch, cand.rev))
    {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => match (cur.prerelease, cand.prerelease) {
            (Some(_), None) => true,
            (Some(a), Some(b)) => b > a,
            _ => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_and_date_versions() {
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0-beta.1", "0.1.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.1.0", "0.1.0-rc.1"));

        // Upgrade from legacy semver to nightly date releases
        assert!(is_newer_version("0.3.0", "v2027.01.01"));
        assert!(is_newer_version("2027.1.1", "v2027.01.02"));
        assert!(!is_newer_version("2027.1.1", "v2027.01.01"));
        assert!(!is_newer_version("2027.1.2", "v2027.01.01"));
        assert!(is_newer_version("2027.1.1", "v2027.02.01"));
        assert!(is_newer_version("2027.12.31", "v2028.01.01"));

        // Same-day revision tags vs Cargo +build metadata
        assert!(is_newer_version("2027.1.1", "v2027.01.01.2"));
        assert!(!is_newer_version("2027.1.1+2", "v2027.01.01.2"));
        assert!(is_newer_version("2027.1.1+2", "v2027.01.01.3"));
    }

    #[test]
    fn parses_sha256_checksum_file() {
        let valid = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  counts-v0.1.0-linux-x86_64.tar.gz\n";
        assert_eq!(
            parse_sha256_file(valid).as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(parse_sha256_file("not-a-hash file.zip"), None);
    }
}
