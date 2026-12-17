//! Sealed App launcher path. Cache a proof plus non-executable bytes, never a persistent executable.
use super::*;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};

const CACHE: &str = "host-cache-v1.bin";
const CACHE_LIMIT: usize = 4 + MANIFEST_LIMIT + 64 + BINARY_LIMIT;
const CACHE_FOLDER: &str = "Sand Engine Verified Host";

pub(super) fn inside_bundle(executable: &Path) -> bool {
    let Some(macos) = executable.parent() else {
        return false;
    };
    let Some(contents) = macos.parent() else {
        return false;
    };
    macos.file_name() == Some(OsStr::new("MacOS"))
        && contents.file_name() == Some(OsStr::new("Contents"))
        && contents.parent().and_then(Path::extension) == Some(OsStr::new("app"))
}

struct Verified {
    raw: Vec<u8>,
    signature: [u8; 64],
    binary: Vec<u8>,
    version: Version,
}

fn signed_release(
    raw: &[u8],
    signature: &[u8],
    key: &VerifyingKey,
    floor: &Version,
    target: &str,
) -> Result<(Version, Artifact)> {
    let mut manifest = verify(raw, signature, key)?;
    let version = precise_version(&manifest.version)?;
    if &version <= floor {
        return Err("No newer signed host for this installation".into());
    }
    let artifact = manifest
        .artifacts
        .remove(target)
        .ok_or("No signed host for this Mac")?;
    if artifact.size == 0 || artifact.size > BINARY_LIMIT {
        return Err("Signed host size is invalid".into());
    }
    hex_array::<32>(&artifact.sha256)?;
    Ok((version, artifact))
}

fn mach_executable(binary: &[u8], target: &str) -> bool {
    let Some(header) = binary.get(..16) else {
        return false;
    };
    let cpu: u32 = match target {
        "macos-arm64" => 0x0100000c,
        "macos-x64" => 0x01000007,
        _ => return false,
    };
    header[0..4] == 0xfeedfacfu32.to_le_bytes()
        && header[4..8] == cpu.to_le_bytes()
        && header[12..16] == 2u32.to_le_bytes() // MH_EXECUTE, not a dylib or object.
}

fn verify_payload(artifact: &Artifact, binary: &[u8], target: &str) -> Result<()> {
    check_asset(artifact, binary)?;
    if !mach_executable(binary, target) {
        return Err("Signed payload is not a native Mach-O host for this Mac".into());
    }
    Ok(())
}

fn unpack(proof: &[u8], key: &VerifyingKey, floor: &Version, target: &str) -> Result<Verified> {
    let size = u32::from_be_bytes(proof.get(..4).ok_or("Truncated cache")?.try_into()?) as usize;
    if size == 0 || size > MANIFEST_LIMIT {
        return Err("Invalid cached manifest size".into());
    }
    let raw = proof.get(4..4 + size).ok_or("Truncated manifest")?;
    let signature = proof
        .get(4 + size..4 + size + 64)
        .ok_or("Truncated signature")?;
    let binary = proof.get(4 + size + 64..).ok_or("Truncated host payload")?;
    let (version, artifact) = signed_release(raw, signature, key, floor, target)?;
    verify_payload(&artifact, binary, target)?;
    Ok(Verified {
        raw: raw.to_vec(),
        signature: signature.try_into()?,
        binary: binary.to_vec(),
        version,
    })
}

fn private(info: &fs::Metadata) -> bool {
    info.uid() == unsafe { libc::geteuid() } && info.mode() & 0o077 == 0
}

fn cache_dir(path: &Path) -> Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err.into()),
    }
    let info = path.symlink_metadata()?;
    if !info.is_dir() || !private(&info) {
        return Err("Update directory must be private and not a symlink".into());
    }
    Ok(())
}

fn read_cache(dir: &Path, key: &VerifyingKey, floor: &Version, target: &str) -> Result<Verified> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join(CACHE))?;
    let info = file.metadata()?;
    if !info.is_file()
        || !private(&info)
        || info.mode() & 0o111 != 0
        || info.len() > CACHE_LIMIT as u64
    {
        return Err("Invalid proof cache file".into());
    }
    let mut bytes = vec![];
    file.take(CACHE_LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > CACHE_LIMIT {
        return Err("Proof cache exceeds permitted size".into());
    }
    unpack(&bytes, key, floor, target)
}

fn store_cache(
    dir: &Path,
    next: &Verified,
    key: &VerifyingKey,
    floor: &Version,
    target: &str,
) -> Result<()> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join(".proof.lock"))?;
    let info = lock.metadata()?;
    if !info.is_file() || !private(&info) {
        return Err("Invalid proof cache lock".into());
    }
    lock.try_lock()?;
    if read_cache(dir, key, floor, target).is_ok_and(|saved| saved.version >= next.version) {
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(&(next.raw.len() as u32).to_be_bytes())?;
    file.write_all(&next.raw)?;
    file.write_all(&next.signature)?;
    file.write_all(&next.binary)?;
    file.as_file().sync_all()?;
    file.persist(dir.join(CACHE))?;
    Ok(())
}

fn download(key: &VerifyingKey, floor: &Version, target: &str) -> Result<Verified> {
    let raw = bounded_download(
        "/usr/bin/curl",
        &format!("{BASE}/latest/download/{MANIFEST}"),
        MANIFEST_LIMIT,
        6,
    )?;
    let sig = bounded_download(
        "/usr/bin/curl",
        &format!("{BASE}/latest/download/{MANIFEST}.sig"),
        64,
        6,
    )?;
    let (version, artifact) = signed_release(&raw, &sig, key, floor, target)?;
    let asset = format!("sand-engine-v{version}-{target}-{HOST}");
    let binary = bounded_download(
        "/usr/bin/curl",
        &format!("{BASE}/download/v{version}/{asset}"),
        artifact.size,
        20,
    )?;
    verify_payload(&artifact, &binary, target)?;
    Ok(Verified {
        raw,
        signature: sig.as_slice().try_into()?,
        binary,
        version,
    })
}

fn mod_command(host: &Path, mod_home: &Path) -> Command {
    let mut command = Command::new(host);
    command.arg("--home").arg(mod_home).arg("--offline");
    for (name, _) in std::env::vars_os() {
        let name_text = name.to_string_lossy();
        if name_text.starts_with("SANDCLOCK_") || name_text.starts_with("DYLD_") {
            command.env_remove(name);
        }
    }
    command
}

fn bounded_capture(command: &mut Command, stderr: bool) -> Result<(process::ExitStatus, Vec<u8>)> {
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    let mut child = command
        .stdout(if stderr {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(if stderr {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()?;
    let stream: Box<dyn Read + Send> = if stderr {
        Box::new(child.stderr.take().ok_or("Missing host diagnostics")?)
    } else {
        Box::new(child.stdout.take().ok_or("Missing host version output")?)
    };
    let (send, receive) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = vec![];
        let result = stream.take(8193).read_to_end(&mut bytes).map(|_| bytes);
        let _ = send.send(result);
    });
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let bytes = receive.recv_timeout(Duration::from_secs(1))??;
            if bytes.len() > 8192 {
                return Err("Host preflight exceeded output limit".into());
            }
            return Ok((status, bytes));
        }
        if started.elapsed() > Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Host preflight timed out".into());
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn app_host_version(host: &Path) -> Result<Version> {
    if !regular(host) {
        return Err("Expected a regular Sand Engine host".into());
    }
    let (status, data) = bounded_capture(Command::new(host).arg("--version"), false)?;
    if !status.success() {
        return Err("Sand Engine host did not report its version".into());
    }
    precise_version(
        std::str::from_utf8(&data)?
            .trim()
            .strip_prefix("sand-host ")
            .ok_or("Unknown sand-host version")?,
    )
}

fn check_mod(host: &Path, mod_home: &Path) -> Result<()> {
    let (status, data) = bounded_capture(mod_command(host, mod_home).arg("--check"), true)?;
    let err = String::from_utf8_lossy(&data);
    if !status.success() || !err.contains("OK – world") {
        return Err(format!("Host validation did not accept the selected JSON mod: {err}").into());
    }
    Ok(())
}

fn stage_host(dir: &Path, update: &Verified, mod_home: &Path) -> Result<tempfile::TempDir> {
    let stage = tempfile::Builder::new()
        .prefix(".sand-host-run-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(dir)?;
    let path = stage.path().join(HOST);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(&update.binary)?;
    file.set_permissions(fs::Permissions::from_mode(0o500))?;
    drop(file);
    if app_host_version(&path)? != update.version {
        return Err("Staged host does not match the signed release version".into());
    }
    check_mod(&path, mod_home)?;
    Ok(stage)
}

fn newest_stage(host: &Path, mod_home: &Path) -> Result<(tempfile::TempDir, Version)> {
    let key = VerifyingKey::from_bytes(&hex_array(
        PIN.filter(|v| !v.is_empty())
            .ok_or("No trusted signing key in this app build")?,
    )?)?;
    if key.is_weak() {
        return Err("The app signing key is not trusted".into());
    }
    let bundled = app_host_version(host)?;
    let target = platform()?;
    let support = std::env::home_dir()
        .ok_or("Cannot find home folder")?
        .join("Library/Application Support");
    let dir = support.join(CACHE_FOLDER);
    // App Support is owned by macOS and may not exist on a new account. No existing files are replaced.
    fs::create_dir_all(&support)?;
    cache_dir(&dir)?;
    let cached = read_cache(&dir, &key, &bundled, target).ok();
    let floor = cached
        .as_ref()
        .map(|saved| &saved.version)
        .unwrap_or(&bundled);
    if let Ok(downloaded) = download(&key, floor, target) {
        match stage_host(&dir, &downloaded, mod_home) {
            Ok(stage) => {
                if let Err(err) = store_cache(&dir, &downloaded, &key, &bundled, target) {
                    eprintln!("Verified host was not cached: {err}");
                }
                return Ok((stage, downloaded.version));
            }
            Err(err) => eprintln!("Latest signed host could not run the selected mod: {err}"),
        }
    }
    let cached = cached.ok_or("No applicable signed host update")?;
    Ok((stage_host(&dir, &cached, mod_home)?, cached.version))
}

pub(super) fn run(host: &Path, mod_home: &Path) -> Result<()> {
    match newest_stage(host, mod_home) {
        Ok((stage, version)) => {
            eprintln!("Using verified Sand Engine host {version}");
            if let Ok(mut child) = mod_command(&stage.path().join(HOST), mod_home).spawn() {
                let success = child.wait().is_ok_and(|status| status.success());
                if let Err(err) = stage.close() {
                    eprintln!("Could not remove the temporary host path: {err}");
                }
                if success {
                    return Ok(());
                }
            }
        }
        Err(err) => eprintln!("Using the bundled, offline Sand Engine host: {err}"),
    }
    check_mod(host, mod_home)?;
    if !mod_command(host, mod_home).status()?.success() {
        return Err("Bundled Sand Engine exited with an error".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn fixture(key: &SigningKey, version: &str, platform: &str, binary: &[u8]) -> Verified {
        let raw = serde_json::json!({
            "schema": 1, "product": PRODUCT, "version": version,
            "artifacts": { (platform): {
                "size": binary.len(),
                "sha256": format!("{:x}", Sha256::digest(binary))
            }}
        })
        .to_string()
        .into_bytes();
        Verified {
            signature: key.sign(&raw).to_bytes(),
            raw,
            binary: binary.to_vec(),
            version: precise_version(version).unwrap(),
        }
    }

    #[test]
    fn revalidates_cache_and_rejects_tampering_wrong_platform_or_signed_downgrade() -> Result<()> {
        let key = SigningKey::from_bytes(&[8; 32]);
        let public = key.verifying_key();
        let other = SigningKey::from_bytes(&[7; 32]).verifying_key();
        let folder = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()?;
        cache_dir(folder.path())?;
        let floor = precise_version("0.15.1")?;
        let mut header = vec![0; 24];
        header[0..4].copy_from_slice(&0xfeedfacfu32.to_le_bytes());
        header[4..8].copy_from_slice(&0x0100000cu32.to_le_bytes());
        header[12..16].copy_from_slice(&2u32.to_le_bytes());
        assert!(!mach_executable(&header, "macos-x64"));
        let verified = fixture(&key, "0.15.2", "macos-arm64", &header);
        store_cache(folder.path(), &verified, &public, &floor, "macos-arm64")?;
        let file = folder.path().join(CACHE);
        assert!(private(&file.metadata()?));
        assert_eq!(file.metadata()?.mode() & 0o111, 0);
        assert!(read_cache(folder.path(), &public, &floor, "macos-arm64").is_ok());
        assert!(read_cache(folder.path(), &public, &floor, "macos-x64").is_err());
        assert!(read_cache(folder.path(), &other, &floor, "macos-arm64").is_err());
        assert!(read_cache(folder.path(), &public, &verified.version, "macos-arm64").is_err());

        let mut bytes = fs::read(&file)?;
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&file, bytes)?;
        assert!(read_cache(folder.path(), &public, &floor, "macos-arm64").is_err());
        Ok(())
    }

    #[test]
    fn rejects_symlink_cache_and_bundle_replace_paths_are_identifiable() -> Result<()> {
        let parent = tempfile::tempdir()?;
        let private_folder = tempfile::tempdir()?;
        let alias = parent.path().join("link");
        std::os::unix::fs::symlink(private_folder.path(), &alias)?;
        assert!(cache_dir(&alias).is_err());
        assert!(inside_bundle(Path::new(
            "/x/Sand Engine.app/Contents/MacOS/sand-update"
        )));
        assert!(!inside_bundle(Path::new("/x/bin/sand-update")));
        Ok(())
    }

    #[test]
    fn staged_signed_host_is_temporary_and_mod_is_not_mutated() -> Result<()> {
        let key = SigningKey::from_bytes(&[8; 32]);
        let root = tempfile::tempdir()?;
        let mod_home = tempfile::tempdir()?;
        let world = mod_home.path().join("world.sc10");
        fs::write(&world, "saved world")?;
        let binary = r#"#!/bin/sh
if [ "$1" = --version ]; then echo 'sand-host 0.15.2'; else echo 'OK – world' >&2; fi
"#
        .as_bytes();
        let update = fixture(&key, "0.15.2", "macos-arm64", binary);
        let stage = stage_host(root.path(), &update, mod_home.path())?;
        let path = stage.path().join(HOST);
        assert!(regular(&path));
        stage.close()?;
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(world)?, "saved world");
        Ok(())
    }
}
