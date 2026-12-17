//! Safe local package I/O. Resource loading is independent of parsing.
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

pub(crate) fn entries(dir: &Path) -> io::Result<Vec<String>> {
    if !dir.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("expected a regular package directory"));
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        if names.len() >= 64 {
            return Err(io::Error::other("package directory exceeds 64 entries"));
        }
        let name = entry?
            .file_name()
            .into_string()
            .map_err(|_| io::Error::other("package filename is not valid UTF-8"))?;
        names.push(name);
    }
    names.sort_unstable();
    Ok(names)
}

/// A JSON-only mod root and, optionally, one named profile layered over it.
#[derive(Clone)]
pub(crate) struct Home {
    base: std::path::PathBuf,
    overlay: Option<std::path::PathBuf>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    schema_version: u8,
    id: String,
    title: String,
    mod_version: String,
}

fn slug(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
}

impl Home {
    pub(crate) fn new(base: &Path, profile: Option<&str>) -> io::Result<Self> {
        let overlay = profile
            .map(|name| -> io::Result<_> {
                if !slug(name) {
                    return Err(io::Error::other("profile must be a simple lowercase name"));
                }
                let profiles = base.join("profiles");
                let path = profiles.join(name);
                if !profiles.symlink_metadata()?.is_dir() || !path.symlink_metadata()?.is_dir() {
                    return Err(io::Error::other("profile must be a regular directory"));
                }
                Ok(path)
            })
            .transpose()?;
        Ok(Self {
            base: base.to_owned(),
            overlay,
        })
    }

    fn dirs(&self, group: &str) -> impl Iterator<Item = std::path::PathBuf> {
        self.overlay
            .as_ref()
            .map(|p| p.join(group))
            .into_iter()
            .chain(std::iter::once(self.base.join(group)))
    }

    pub(crate) fn names(&self, group: &str) -> io::Result<std::collections::BTreeSet<String>> {
        let mut names = std::collections::BTreeSet::new();
        for dir in self.dirs(group) {
            if dir.try_exists()? {
                names.extend(entries(&dir)?);
            }
        }
        if names.len() > 64 {
            return Err(io::Error::other(
                "combined package directory exceeds 64 entries",
            ));
        }
        Ok(names)
    }

    pub(crate) fn optional(&self, group: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
        for dir in self.dirs(group) {
            if !dir.try_exists()? {
                continue;
            }
            if !dir.symlink_metadata()?.is_dir() {
                return Err(io::Error::other("expected regular package directory"));
            }
            match dir.join(name).symlink_metadata() {
                Ok(_) => return read(&dir, name).map(Some),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    pub(crate) fn resource(&self, group: &str, name: &str) -> io::Result<Vec<u8>> {
        if !valid_json_name(name) {
            return Err(io::Error::other("invalid JSON resource name"));
        }
        self.optional(group, name)?
            .ok_or_else(|| io::Error::other(format!("{group}/{name} missing from mod/profile")))
    }

    pub(crate) fn any_json(&self) -> io::Result<bool> {
        Ok(self
            .names("core")?
            .iter()
            .chain(self.names("modules")?.iter())
            .any(|name| name.ends_with(".json")))
    }

    pub(crate) fn title(&self) -> io::Result<Option<String>> {
        let path = self.base.join("mod.json");
        match path.symlink_metadata() {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
        let m: Metadata = serde_json::from_slice(&read(&self.base, "mod.json")?)?;
        if m.schema_version != 1
            || !slug(&m.id)
            || !(1..=64).contains(&m.title.chars().count())
            || m.title.chars().any(|c| c.is_control())
            || m.title.trim().is_empty()
            || !(1..=32).contains(&m.mod_version.len())
            || !m
                .mod_version
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c))
        {
            return Err(io::Error::other("invalid mod metadata"));
        }
        Ok(Some(m.title))
    }
}

fn valid_json_name(name: &str) -> bool {
    name.len() <= 64
        && name.ends_with(".json")
        && !name.contains("..")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

pub(crate) fn read(root: &Path, name: &str) -> io::Result<Vec<u8>> {
    if !valid_json_name(name) {
        return Err(io::Error::other("invalid JSON resource name"));
    }
    let file = root.join(name);
    if !file
        .symlink_metadata()
        .map_err(|e| io::Error::other(format!("{name} – {e}")))?
        .is_file()
    {
        return Err(io::Error::other(format!(
            "{name} – expected a regular JSON file"
        )));
    }
    let mut bytes = Vec::new();
    fs::File::open(file)?.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err(io::Error::other("invalid JSON resource name or size"));
    }
    Ok(bytes)
}

/// A cheap content-source identity for the development reloader. App write areas
/// such as cache/ and state/ are deliberately excluded.
#[derive(PartialEq, Eq)]
pub(crate) struct Revision(Vec<(std::path::PathBuf, u64, std::time::SystemTime, u64)>);

impl Home {
    pub(crate) fn revision(&self) -> io::Result<Revision> {
        let mut files = vec![self.base.join("mod.json")];
        for group in ["core", "modules"] {
            for dir in self.dirs(group) {
                if dir.try_exists()? {
                    files.extend(
                        entries(&dir)?
                            .into_iter()
                            .filter(|name| valid_json_name(name))
                            .map(|name| dir.join(name)),
                    );
                }
            }
        }
        let mut marks = Vec::new();
        for path in files {
            match path.symlink_metadata() {
                Ok(m) if m.is_file() => {
                    #[cfg(unix)]
                    let ino = std::os::unix::fs::MetadataExt::ino(&m);
                    #[cfg(not(unix))]
                    let ino = 0;
                    marks.push((path, m.len(), m.modified()?, ino));
                }
                Ok(_) => {
                    return Err(io::Error::other(format!(
                        "{} is not a regular JSON file",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )))
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(Revision(marks))
    }
}
