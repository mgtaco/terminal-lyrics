//! Everything `lyrics update` decides, without the network: the download step
//! on top is a GET and a call into these.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use terminal_lyrics::config::Config;
use terminal_lyrics::offsets::Offsets;
use terminal_lyrics::prefs::Prefs;
use terminal_lyrics::tui::App;
use terminal_lyrics::update::{
    Install, Release, Version, archive_name, binary_in_archive, classify, extract, replace, target,
    verify,
};

fn v(raw: &str) -> Version {
    Version::parse(raw).unwrap()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "terminal-lyrics-update-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut tar = tar::Builder::new(gz);
    for (path, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, path, *data).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

#[test]
fn versions_compare_by_number_not_text() {
    assert_eq!(v("v0.6.1"), v("0.6.1"));
    assert!(v("0.10.0") > v("0.9.9"));
    assert!(v("1.0.0") > v("0.99.99"));
    assert_eq!(v("0.6.1").to_string(), "0.6.1");
}

#[test]
fn anything_but_a_plain_version_is_refused() {
    for raw in ["0.6", "0.6.1-rc1", "0.6.1.2", "latest", ""] {
        assert_eq!(Version::parse(raw), None, "{raw}");
    }
}

#[test]
fn this_build_has_a_version() {
    assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn a_release_names_its_version_and_archives() {
    let json = br#"{
        "tag_name": "v0.7.0",
        "name": "0.7.0",
        "assets": [
            {
                "name": "lyrics-0.7.0-x86_64-unknown-linux-musl.tar.gz",
                "browser_download_url": "https://example.invalid/musl.tar.gz",
                "digest": "sha256:abc",
                "size": 123
            },
            {
                "name": "lyrics-0.7.0-aarch64-apple-darwin.tar.gz",
                "browser_download_url": "https://example.invalid/mac.tar.gz",
                "digest": null
            }
        ]
    }"#;
    let release = Release::parse(json).unwrap();
    assert_eq!(release.version(), Some(v("0.7.0")));
    let musl = release
        .asset("lyrics-0.7.0-x86_64-unknown-linux-musl.tar.gz")
        .unwrap();
    assert_eq!(
        musl.browser_download_url,
        "https://example.invalid/musl.tar.gz"
    );
    assert_eq!(musl.digest.as_deref(), Some("sha256:abc"));
    assert!(
        release
            .asset("lyrics-0.7.0-aarch64-apple-darwin.tar.gz")
            .unwrap()
            .digest
            .is_none()
    );
    assert!(
        release
            .asset("lyrics-0.7.0-x86_64-pc-windows-msvc.tar.gz")
            .is_none()
    );
}

#[test]
fn each_machine_gets_the_build_the_install_script_would_pick() {
    assert_eq!(
        target("linux", "x86_64", false),
        Some("x86_64-unknown-linux-musl")
    );
    assert_eq!(
        target("macos", "aarch64", true),
        Some("aarch64-apple-darwin")
    );
    assert_eq!(
        target("macos", "x86_64", false),
        Some("x86_64-apple-darwin")
    );
    assert_eq!(
        target("macos", "x86_64", true),
        Some("aarch64-apple-darwin"),
        "an Intel build under Rosetta moves to the native one"
    );
    assert_eq!(
        target("windows", "x86_64", false),
        Some("x86_64-pc-windows-msvc")
    );
    assert_eq!(target("linux", "aarch64", false), None);
}

#[test]
fn archive_names_match_the_release_workflow() {
    let musl = "x86_64-unknown-linux-musl";
    let win = "x86_64-pc-windows-msvc";
    assert_eq!(
        archive_name(v("0.7.0"), musl),
        "lyrics-0.7.0-x86_64-unknown-linux-musl.tar.gz"
    );
    assert_eq!(
        binary_in_archive(v("0.7.0"), musl),
        "lyrics-0.7.0-x86_64-unknown-linux-musl/lyrics"
    );
    assert_eq!(
        binary_in_archive(v("0.7.0"), win),
        "lyrics-0.7.0-x86_64-pc-windows-msvc/lyrics.exe"
    );
}

#[test]
fn only_a_standalone_binary_is_replaced() {
    let cargo = Path::new("/home/u/.cargo/bin");
    let kind = |p: &str| classify(Path::new(p), Some(cargo));
    assert_eq!(kind("/home/u/.local/bin/lyrics"), Install::Standalone);
    assert_eq!(kind("/usr/local/bin/lyrics"), Install::Standalone);
    assert_eq!(kind("/opt/lyrics/lyrics"), Install::Standalone);
    assert_eq!(kind("/home/u/.cargo/bin/lyrics"), Install::Cargo);
    assert_eq!(kind("/usr/bin/lyrics"), Install::Package);
    assert_eq!(
        kind("/nix/store/abc-terminal-lyrics/bin/lyrics"),
        Install::Package
    );
    assert_eq!(
        kind("/home/u/src/terminal-lyrics/target/release/lyrics"),
        Install::Source
    );
    assert_eq!(
        kind("/home/u/src/terminal-lyrics/target/x86_64-unknown-linux-musl/debug/lyrics"),
        Install::Source
    );
    assert_eq!(kind("/home/u/release/lyrics"), Install::Standalone);
    assert_eq!(
        classify(Path::new("/home/u/.cargo/bin/lyrics"), None),
        Install::Standalone
    );
}

#[test]
fn a_download_must_match_its_digest() {
    // SHA-256 of "hello".
    let hello = "sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    verify(b"hello", hello).unwrap();
    verify(b"hello", &hello.to_uppercase().replace("SHA256", "sha256")).unwrap();
    assert!(verify(b"hellO", hello).is_err());
    assert!(verify(b"hello", "").is_err(), "no digest, no install");
    assert!(verify(b"hello", "md5:5d41402abc4b2a76b9719d911017c592").is_err());
}

#[test]
fn the_binary_comes_out_of_the_archive() {
    let archive = tar_gz(&[
        ("lyrics-0.7.0-x/README.md", b"readme"),
        ("lyrics-0.7.0-x/lyrics", b"new binary"),
    ]);
    assert_eq!(
        extract(&archive, "lyrics-0.7.0-x/lyrics").unwrap(),
        b"new binary"
    );
    assert!(extract(&archive, "lyrics-0.7.0-x/lyrics.exe").is_err());
    assert!(extract(b"not an archive", "lyrics").is_err());
}

#[test]
fn replacing_swaps_the_file_and_leaves_nothing_behind() {
    let dir = scratch("replace");
    let exe = dir.join("lyrics");
    std::fs::write(&exe, b"old").unwrap();

    replace(&exe, b"new").unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    assert!(!dir.join(".lyrics-update").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&exe).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_newer_release_shows_in_the_middle_for_a_while() {
    let start = Instant::now();
    let mut app = App::new(
        Config::default(),
        Offsets::new(None),
        Prefs::new(None),
        start,
    );
    assert_eq!(app.update_text(start).to_string(), "");

    app.update_found(start);
    let text = "update available - run lyrics update";
    assert_eq!(app.update_text(start).to_string(), text);
    assert_eq!(
        app.update_text(start + Duration::from_secs(24)).to_string(),
        text
    );
    assert_eq!(
        app.update_text(start + Duration::from_secs(25)).to_string(),
        ""
    );
}
