use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};

#[cfg(target_os = "macos")]
#[path = "sand-update/macos_app.rs"]
mod macos_app;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const PRODUCT: &str = "ralphschuler/sand-engine";
const BASE: &str = "https://github.com/ralphschuler/sand-engine/releases";
const PIN: Option<&str> = option_env!("SAND_ENGINE_UPDATE_PUBKEY_HEX");
const MANIFEST: &str = "sand-engine-update-v1.json";
const MANIFEST_LIMIT: usize = 16 * 1024;
const BINARY_LIMIT: usize = 32 * 1024 * 1024;
const HOST: &str = if cfg!(windows) {
    "sand-host.exe"
} else {
    "sand-host"
};
const BACKUP: &str = if cfg!(windows) {
    "sand-host.previous.exe"
} else {
    "sand-host.previous"
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u8,
    product: String,
    version: String,
    artifacts: BTreeMap<String, Artifact>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    sha256: String,
    size: usize,
}

fn regular(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|info| info.is_file())
}

fn hex_array<const N: usize>(text: &str) -> Result<[u8; N]> {
    let bytes = text.as_bytes();
    if bytes.len() != 2 * N
        || !bytes
            .iter()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(v))
    {
        return Err("Invalid lowercase hexadecimal value".into());
    }
    let mut value = [0; N];
    for (i, pair) in bytes.chunks_exact(2).enumerate() {
        value[i] = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
    }
    Ok(value)
}

fn precise_version(text: &str) -> Result<Version> {
    let version = Version::parse(text)?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err("Only stable releases without build metadata can be used".into());
    }
    Ok(version)
}

fn platform() -> Result<&'static str> {
    let name = match env!("SAND_UPDATE_TARGET") {
        "aarch64-apple-darwin" => "macos-arm64",
        "x86_64-apple-darwin" => "macos-x64",
        "x86_64-pc-windows-msvc" => "windows-x64",
        "x86_64-unknown-linux-gnu" => "linux-x64",
        "aarch64-unknown-linux-gnu" => "linux-arm64",
        "armv7-unknown-linux-gnueabihf" => "linux-armv7",
        _ => return Err("No signed updates for this platform".into()),
    };
    Ok(name)
}

fn verify(raw: &[u8], signature: &[u8], key: &VerifyingKey) -> Result<Manifest> {
    key.verify_strict(raw, &Signature::from_slice(signature)?)?;
    let manifest: Manifest = serde_json::from_slice(raw)?;
    if manifest.schema != 1 || manifest.product != PRODUCT {
        return Err("Update manifest does not describe Sand Engine version 1".into());
    }
    Ok(manifest)
}

fn check_asset(artifact: &Artifact, binary: &[u8]) -> Result<()> {
    if binary.len() != artifact.size
        || Sha256::digest(binary)[..] != hex_array::<32>(&artifact.sha256)?
    {
        return Err("Downloaded executable does not match the signed release".into());
    }
    Ok(())
}

fn read_version(path: &Path) -> Result<Version> {
    if !regular(path) {
        return Err("Expected a regular sand-host executable next to sand-update".into());
    }
    let output = Command::new(path).arg("--version").output()?;
    if !output.status.success() {
        return Err("sand-host --version failed".into());
    }
    let reply = std::str::from_utf8(&output.stdout)?.trim();
    precise_version(
        reply
            .strip_prefix("sand-host ")
            .ok_or("Unknown sand-host version")?,
    )
}

fn fetch(url: &str, limit: usize, seconds: u8) -> Result<Vec<u8>> {
    bounded_download(
        if cfg!(windows) { "curl.exe" } else { "curl" },
        url,
        limit,
        seconds,
    )
}

fn bounded_download(curl: &str, url: &str, limit: usize, seconds: u8) -> Result<Vec<u8>> {
    // -q ignores user curlrc (which could alter headers, output or TLS options).
    let mut child = Command::new(curl)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "4",
            "--max-time",
            &seconds.to_string(),
            "--max-filesize",
            &limit.to_string(),
            "--",
            url,
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut data = Vec::new();
    let result = child
        .stdout
        .take()
        .ok_or("No download stream")?
        .take(limit as u64 + 1)
        .read_to_end(&mut data);
    if result.is_err() || data.len() > limit {
        let _ = child.kill();
        let _ = child.wait();
        result?;
        return Err("Download exceeds permitted size".into());
    }
    if !child.wait()?.success() {
        return Err("GitHub download failed".into());
    }
    Ok(data)
}

fn replace(host: &Path, binary: &[u8], expected: &Version) -> Result<()> {
    if !regular(host) {
        return Err("Refusing to replace anything other than a regular sand-host".into());
    }
    let home = host.parent().ok_or("Cannot find executable directory")?;
    let stage = tempfile::Builder::new()
        .prefix(".sand-update-")
        .tempdir_in(home)?;
    let next = stage.path().join(HOST);
    let mut file = File::create_new(&next)?;
    file.write_all(binary)?;
    file.set_permissions(fs::metadata(host)?.permissions())?;
    file.sync_all()?;
    drop(file);
    if &read_version(&next)? != expected {
        return Err("New executable reports a different version than the signed release".into());
    }
    let backup = home.join(BACKUP);
    match backup.symlink_metadata() {
        Ok(info) if info.is_file() => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err("Invalid previous-version backup path".into()),
    }
    let old = stage.path().join(BACKUP);
    fs::copy(host, &old)?;
    OpenOptions::new().write(true).open(&old)?.sync_all()?;
    // The host executable is not moved or deleted until a tested replacement is ready.
    fs::rename(old, backup)?;
    fs::rename(next, host)?;
    Ok(())
}

fn update(host: &Path, check_only: bool) -> Result<()> {
    let key = VerifyingKey::from_bytes(&hex_array(
        PIN.filter(|v| !v.is_empty())
            .ok_or("This updater was built without a trusted signing key")?,
    )?)?;
    let current = read_version(host)?;
    let raw = fetch(
        &format!("{BASE}/latest/download/{MANIFEST}"),
        MANIFEST_LIMIT,
        8,
    )?;
    let signature = fetch(&format!("{BASE}/latest/download/{MANIFEST}.sig"), 64, 8)?;
    let manifest = verify(&raw, &signature, &key)?;
    let release = precise_version(&manifest.version)?;
    if release <= current {
        println!("sand-host {current} is up to date");
        return Ok(());
    }
    let platform = platform()?;
    let artifact = manifest
        .artifacts
        .get(platform)
        .ok_or("No update for this target")?;
    if artifact.size == 0 || artifact.size > BINARY_LIMIT {
        return Err("Invalid signed executable size".into());
    }
    hex_array::<32>(&artifact.sha256)?;
    if check_only {
        println!("Sand Engine {release} is available (installed: {current})");
        return Ok(());
    }
    let home = host.parent().ok_or("Cannot find executable directory")?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(home.join(".sand-update.lock"))?;
    lock.try_lock()?;
    if release <= read_version(host)? {
        return Ok(());
    }
    let asset = format!("sand-engine-v{release}-{platform}-{HOST}");
    let binary = fetch(
        &format!("{BASE}/download/v{release}/{asset}"),
        artifact.size,
        30,
    )?;
    check_asset(artifact, &binary)?;
    replace(host, &binary, &release)?;
    println!("Updated sand-host to {release}. Previous version: {BACKUP}");
    Ok(())
}

fn host_path() -> Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .ok_or("Cannot find updater location")?
        .join(HOST))
}

fn auto_launch(host: &Path, args: impl Iterator<Item = OsString>) -> Result<()> {
    if let Err(err) = update(host, false) {
        eprintln!("Sand Engine update skipped: {err}. Starting the installed host.");
    }
    let status = Command::new(host).args(args).status()?;
    if !status.success() {
        process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    #[cfg(target_os = "macos")]
    {
        if macos_app::inside_bundle(&std::env::current_exe()?) {
            return match mode.as_deref().and_then(OsStr::to_str) {
                Some("--mac-app-run") => {
                    let mod_home = args.next().ok_or("Missing path to the JSON mod")?;
                    if args.next().is_some() {
                        return Err("The app launcher accepts exactly one JSON mod folder".into());
                    }
                    macos_app::run(&host_path()?, Path::new(&mod_home))
                }
                Some("--help" | "-h") => {
                    println!("Sand Engine App host updater; use the app's signed update checkbox");
                    Ok(())
                }
                _ => Err("Refusing to replace anything inside Sand Engine.app".into()),
            };
        }
    }
    match mode.as_deref().and_then(OsStr::to_str) {
        Some("--auto") => {
            if args.next().is_some_and(|sep| sep != "--") {
                return Err("Separate sand-host arguments with -- after --auto".into());
            }
            auto_launch(&host_path()?, args)
        }
        Some("--check") if args.next().is_none() => update(&host_path()?, true),
        None if mode.is_none() => update(&host_path()?, false),
        Some("--help" | "-h") => {
            println!("sand-update [--check | --auto [-- <sand-host arguments>]]");
            Ok(())
        }
        _ => Err("Invalid arguments; see sand-update --help".into()),
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Sand Engine updater: {err}");
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn only_a_pinned_key_authenticates_the_manifest() {
        let key = SigningKey::from_bytes(&[3; 32]);
        let other = SigningKey::from_bytes(&[9; 32]);
        let raw = br#"{"schema":1,"product":"ralphschuler/sand-engine","version":"0.15.0","artifacts":{}}"#;
        let signed = key.sign(raw).to_bytes();
        assert_eq!(
            verify(raw, &signed, &key.verifying_key()).unwrap().version,
            "0.15.0"
        );
        assert!(verify(raw, &signed, &other.verifying_key()).is_err());
        assert!(verify(&raw[..raw.len() - 1], &signed, &key.verifying_key()).is_err());
        assert!(verify(raw, &signed[..63], &key.verifying_key()).is_err());
    }

    #[test]
    fn compares_stable_versions_numerically_and_rejects_untrusted_tags() {
        assert!(precise_version("0.15.0").unwrap() > precise_version("0.9.9").unwrap());
        for v in [
            "0.15.0-preview",
            "0.15.0+build",
            "v0.15.0",
            "0.15",
            "../../head",
        ] {
            assert!(precise_version(v).is_err(), "{v}");
        }
    }

    #[test]
    fn exact_asset_bytes_and_size_required() {
        let artifact = Artifact {
            size: 3,
            sha256: format!("{:x}", Sha256::digest(b"abc")),
        };
        assert!(check_asset(&artifact, b"abc").is_ok());
        assert!(check_asset(&artifact, b"abd").is_err());
        assert!(check_asset(&artifact, b"abcd").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_bad_binary_and_only_replaces_the_host() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir()?;
        let host = dir.path().join(HOST);
        let old = b"#!/bin/sh\nprintf '%s\\n' 'sand-host 0.14.0'\n";
        let new = b"#!/bin/sh\nprintf '%s\\n' 'sand-host 0.15.0'\n";
        fs::write(&host, old)?;
        fs::set_permissions(&host, fs::Permissions::from_mode(0o755))?;
        fs::write(dir.path().join("mod.json"), b"keep")?;
        fs::write(dir.path().join("world.sc10"), b"keep")?;
        let version = precise_version("0.15.0")?;
        assert!(replace(&host, old, &version).is_err());
        assert_eq!(fs::read(&host)?, old);
        replace(&host, new, &version)?;
        assert_eq!(fs::read(&host)?, new);
        assert_eq!(fs::read(dir.path().join(BACKUP))?, old);
        assert_eq!(fs::read(dir.path().join("mod.json"))?, b"keep");
        assert_eq!(fs::read(dir.path().join("world.sc10"))?, b"keep");
        Ok(())
    }
}
