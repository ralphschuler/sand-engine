use crate::World;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
pub fn load(p: &Path) -> io::Result<World> {
    match fs::read(p) {
        Ok(data) => data
            .strip_prefix(b"SC1\n")
            .and_then(World::decode)
            .ok_or_else(|| {
                io::Error::other("Invalid or incompatible save. Move it aside to restart.")
            }),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(World::new()),
        Err(e) => Err(e),
    }
}
pub fn save(p: &Path, w: &World) -> io::Result<()> {
    let tmp = p.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    file.write_all(b"SC1\n")?;
    serde_json::to_writer(&file, w)?;
    file.sync_all()?;
    fs::rename(tmp, p)
}
