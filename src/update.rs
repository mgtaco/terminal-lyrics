//! `lyrics update` and the check at startup. Archive names follow
//! `.github/workflows/release.yml`, as `install.sh` and the PKGBUILD do.

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::lyrics::providers::USER_AGENT;

const REPO: &str = "mgtaco/terminal-lyrics";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    /// `0.6.1` or `v0.6.1`. Anything else, a pre-release included, is `None`.
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let mut parts = raw.strip_prefix('v').unwrap_or(raw).split('.');
        let mut next = || parts.next()?.parse().ok();
        let version = Self(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }

    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("Cargo.toml has a plain version")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl std::str::FromStr for Version {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, String> {
        Self::parse(raw).ok_or_else(|| format!("`{raw}` is not a version like 0.6.1"))
    }
}

/// The parts of a GitHub release this needs.
#[derive(Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    /// `sha256:<hex>`, recorded by GitHub on upload.
    pub digest: Option<String>,
}

impl Release {
    pub fn parse(json: &[u8]) -> Result<Self> {
        serde_json::from_slice(json).context("GitHub sent a release that doesn't parse")
    }

    pub fn version(&self) -> Option<Version> {
        Version::parse(&self.tag_name)
    }

    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// The release build for a machine, the same choice `install.sh` makes.
pub fn target(os: &str, arch: &str, apple_silicon: bool) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-musl"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") if apple_silicon => Some("aarch64-apple-darwin"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

pub fn archive_name(version: Version, target: &str) -> String {
    format!("lyrics-{version}-{target}.tar.gz")
}

/// Where the binary sits inside [`archive_name`].
pub fn binary_in_archive(version: Version, target: &str) -> String {
    let bin = if target.contains("windows") {
        "lyrics.exe"
    } else {
        "lyrics"
    };
    format!("lyrics-{version}-{target}/{bin}")
}

/// Who put this binary where it is, which decides who gets to replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Install {
    /// The install script, or by hand: ours to replace.
    Standalone,
    Cargo,
    /// pacman, nix and the like, whose records would no longer match the file.
    Package,
    /// Straight out of a `cargo build`.
    Source,
}

pub fn classify(exe: &Path, cargo_bin: Option<&Path>) -> Install {
    if cargo_bin.is_some_and(|bin| exe.parent() == Some(bin)) {
        return Install::Cargo;
    }
    let profile = exe.parent().and_then(Path::file_name);
    if matches!(profile.and_then(|p| p.to_str()), Some("debug" | "release"))
        && exe
            .ancestors()
            .any(|a| a.file_name().is_some_and(|n| n == "target"))
    {
        return Install::Source;
    }
    if (exe.starts_with("/usr") && !exe.starts_with("/usr/local")) || exe.starts_with("/nix") {
        return Install::Package;
    }
    Install::Standalone
}

/// Errors unless `bytes` hash to `digest`, a `sha256:<hex>` string.
pub fn verify(bytes: &[u8], digest: &str) -> Result<()> {
    let Some(want) = digest.strip_prefix("sha256:") else {
        bail!("the release gives no SHA-256 for the download, so it can't be checked");
    };
    let got: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !got.eq_ignore_ascii_case(want) {
        bail!("the download doesn't match its SHA-256 (expected {want}, got {got})");
    }
    Ok(())
}

/// One file out of a `.tar.gz`.
pub fn extract(archive: &[u8], member: &str) -> Result<Vec<u8>> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in tar.entries().context("the download isn't a tar.gz")? {
        let mut entry = entry.context("the download is damaged")?;
        if entry.path().is_ok_and(|p| p == Path::new(member)) {
            let mut out = Vec::new();
            entry
                .read_to_end(&mut out)
                .context("the download is damaged")?;
            return Ok(out);
        }
    }
    bail!("the download has no {member} in it")
}

/// Swaps `binary` in for `exe`. The new file is written next to it first, so
/// the swap is a rename and a failure halfway leaves the old one working.
pub fn replace(exe: &Path, binary: &[u8]) -> Result<()> {
    let dir = exe.parent().context("the binary has no directory")?;
    let staged = dir.join(".lyrics-update");
    std::fs::write(&staged, binary)
        .with_context(|| format!("couldn't write to {}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
    }
    // Windows won't overwrite a running exe, but will let it be renamed.
    #[cfg(windows)]
    {
        let old = old_copy(exe);
        let _ = std::fs::remove_file(&old);
        if let Err(e) = std::fs::rename(exe, &old) {
            let _ = std::fs::remove_file(&staged);
            return Err(e).with_context(|| format!("couldn't move {} aside", exe.display()));
        }
    }
    if let Err(e) = std::fs::rename(&staged, exe) {
        let _ = std::fs::remove_file(&staged);
        #[cfg(windows)]
        let _ = std::fs::rename(old_copy(exe), exe);
        return Err(e).with_context(|| format!("couldn't replace {}", exe.display()));
    }
    Ok(())
}

/// Where Windows keeps the exe that was running during an update, until the
/// next run can delete it.
pub fn old_copy(exe: &Path) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    exe.with_file_name(name)
}

/// Deletes what [`replace`] could not while the old exe was running.
pub fn tidy() {
    if cfg!(windows)
        && let Ok(exe) = std::env::current_exe()
    {
        let _ = std::fs::remove_file(old_copy(&exe));
    }
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(5))
        .build()?)
}

async fn fetch_release(client: &reqwest::Client, wanted: Option<Version>) -> Result<Release> {
    let url = match wanted {
        Some(v) => format!("https://api.github.com/repos/{REPO}/releases/tags/v{v}"),
        None => format!("https://api.github.com/repos/{REPO}/releases/latest"),
    };
    let response = client
        .get(&url)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .context("couldn't reach GitHub")?;
    if let Some(v) = wanted
        && response.status() == reqwest::StatusCode::NOT_FOUND
    {
        bail!("there's no release {v}");
    }
    let body = response
        .error_for_status()
        .context("GitHub didn't hand over the release")?
        .bytes()
        .await?;
    Release::parse(&body)
}

/// The latest release, if it is newer than this build. Quiet on any failure:
/// this runs behind the lyrics, which have better things to show.
pub async fn newer() -> Option<Version> {
    let release = fetch_release(&client().ok()?, None).await.ok()?;
    release.version().filter(|&v| v > Version::current())
}

fn this_target() -> Option<&'static str> {
    target(
        std::env::consts::OS,
        std::env::consts::ARCH,
        apple_silicon(),
    )
}

/// A shell under Rosetta reports x86_64 on Apple silicon; the hardware does not.
fn apple_silicon() -> bool {
    cfg!(target_os = "macos")
        && std::process::Command::new("sysctl")
            .args(["-n", "hw.optional.arm64"])
            .output()
            .is_ok_and(|o| o.stdout.trim_ascii() == b"1")
}

fn cargo_bin() -> Option<PathBuf> {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| directories::BaseDirs::new().map(|d| d.home_dir().join(".cargo")))?;
    // Canonical, like the exe it is compared with.
    let bin = home.join("bin");
    Some(std::fs::canonicalize(&bin).unwrap_or(bin))
}

/// `lyrics update`: the latest release, or `wanted`, in place of this binary.
pub async fn run(cfg: &Config, wanted: Option<Version>) -> Result<()> {
    if !cfg.network {
        bail!(
            "the network is switched off (`network = false` or --no-network), so there's nothing to check"
        );
    }
    tidy();
    let current = Version::current();
    let exe = std::env::current_exe().context("couldn't find where lyrics is installed")?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);

    let client = client()?;
    let release = fetch_release(&client, wanted).await?;
    let Some(version) = release.version() else {
        bail!(
            "the latest release is tagged {}, which isn't a version",
            release.tag_name
        );
    };
    if version == current {
        println!("You're on lyrics {current} already.");
        return Ok(());
    }
    if wanted.is_none() && version < current {
        println!("You're on lyrics {current}, ahead of the latest release ({version}).");
        return Ok(());
    }

    let how = match classify(&exe, cargo_bin().as_deref()) {
        Install::Standalone => None,
        Install::Cargo => Some(format!(
            "This copy came from cargo, so update it with:\n\n  cargo install terminal-lyrics{}",
            wanted
                .map(|v| format!(" --version {v}"))
                .unwrap_or_default()
        )),
        Install::Package => Some(format!(
            "{} belongs to your package manager, so update it through that.",
            exe.display()
        )),
        Install::Source => Some(format!(
            "{} is a build from source, so pull and build again.",
            exe.display()
        )),
    };
    if let Some(how) = how {
        match wanted {
            Some(_) => println!("{how}"),
            None => println!("lyrics {version} is out. {how}"),
        }
        return Ok(());
    }

    let Some(target) = this_target() else {
        bail!(
            "there's no release build for {} on {}; `cargo install terminal-lyrics` builds one",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    };
    let name = archive_name(version, target);
    let Some(asset) = release.asset(&name) else {
        bail!("release {version} has no {name}");
    };

    println!("Downloading lyrics {version} for {target}");
    let archive = client
        .get(&asset.browser_download_url)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .with_context(|| format!("couldn't download {name}"))?
        .bytes()
        .await
        .with_context(|| format!("couldn't download {name}"))?;
    verify(&archive, asset.digest.as_deref().unwrap_or_default())?;
    let binary = extract(&archive, &binary_in_archive(version, target))?;
    replace(&exe, &binary)?;
    println!("Updated {} from {current} to {version}", exe.display());
    Ok(())
}
