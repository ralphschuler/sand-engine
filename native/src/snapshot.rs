// Named world snapshots are opt-in. Write only at normal shutdown.
use crate::sand::Basin;
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, &v| {
        (h ^ v as u64).wrapping_mul(0x100000001b3)
    })
}
fn previous(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".previous");
    name.into()
}
fn read_checked(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut data = Vec::new();
    f.take(32 * 1024 * 1024 + 1).read_to_end(&mut data)?;
    if data.len() <= 12
        || data.len() > 32 * 1024 * 1024
        || &data[..4] != b"S10\n"
        || data[4..12] != checksum(&data[12..]).to_le_bytes()
    {
        return Err(io::Error::other(
            "Unknown or damaged SC10 snapshot; original retained",
        ));
    }
    Ok(Some(data))
}
pub fn restore(path: &Path, b: &mut Basin) -> io::Result<()> {
    let Some(data) = read_checked(path)? else {
        return Ok(());
    };
    let next: Basin = serde_json::from_slice(&data[12..])?;
    if !next.fits(b) {
        return Err(io::Error::other(
            "Incompatible world size, content pack or data",
        ));
    }
    *b = next;
    Ok(())
}
fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = Path::new(&name);
    let mut f = fs::File::create_new(tmp)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn save(path: &Path, b: &Basin) -> io::Result<()> {
    let mut bytes = vec![0; 12];
    serde_json::to_writer(&mut bytes, b)?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(io::Error::other(
            "World exceeds 32 MiB. Prior save retained",
        ));
    }
    let sum = checksum(&bytes[12..]);
    bytes[..4].copy_from_slice(b"S10\n");
    bytes[4..12].copy_from_slice(&sum.to_le_bytes());
    if let Some(old) = read_checked(path)? {
        let backup = previous(path);
        if backup.try_exists()? {
            read_checked(&backup)?;
        }
        atomic(&backup, &old)?
    }
    atomic(path, &bytes)?;
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        fs::File::open(if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        })?
        .sync_all()?;
    }
    Ok(())
}
#[test]
fn roundtrip() {
    let mut a = Basin::native(crate::Layout::WIDE, 7, crate::content::Pack::embedded());
    let mut b = Basin::native(crate::Layout::WIDE, 42, crate::content::Pack::embedded());
    let path = std::env::temp_dir().join(format!("sandclock-{}-test.sc10", std::process::id()));
    assert!(!path.exists());
    a.insert(230, 40, crate::sand::Cell::Sand(0));
    a.step(1);
    save(&path, &a).unwrap();
    restore(&path, &mut b).unwrap();
    assert_eq!(a, b);
    a.step(1);
    b.step(1);
    assert_eq!(a, b);
    save(&path, &a).unwrap();
    let mut prior = Basin::native(crate::Layout::WIDE, 7, crate::content::Pack::embedded());
    restore(&previous(&path), &mut prior).unwrap();
    assert_eq!(prior.tick + 1, a.tick);
    prior.step(1);
    assert!(prior == a);
    fs::write(&path, b"S10\nbroken").unwrap();
    assert!(restore(&path, &mut b).is_err());
    assert_eq!(a, b);
    assert!(save(&path, &a).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"S10\nbroken");
    fs::remove_file(previous(&path)).unwrap();
    fs::remove_file(path).unwrap()
}
