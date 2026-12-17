//! Transactional development reload. Only the host watches files.
use crate::{
    content::Pack,
    materials::Stage,
    package_source::{Home, Revision},
    packages::{Host, Seasons},
    sand::Basin,
    timeline::{Session, Time},
    tools::{Controls, Inputs},
    Layout,
};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError, TrySendError},
        Arc,
    },
    thread::{self, Thread},
    time::Duration,
};

const POLL: Duration = Duration::from_millis(400);
type Outcome = Result<Box<Candidate>, String>;

pub(crate) struct Candidate {
    pub title: String,
    pub next_world: Basin,
    pub stage: Option<Stage>,
    pub session: Session,
    pub seasons: Option<Seasons>,
    pub inputs: Inputs,
    pub controls: Controls,
}

impl Candidate {
    fn read(home: &Home, layout: Layout, seed: Option<u32>, lab: bool) -> io::Result<Self> {
        let host = Host::installed(home)?;
        let title = home.title()?.unwrap_or_else(|| "Sand Host".to_string());
        let session = Session::load(Some(home))?;
        let inputs = Inputs::load(Some(home), &host.world)?;
        let mut controls = Controls::from_menu(&host.world, host.menu.as_deref())?;
        controls.configure(host.clock, host.weather, host.festival, host.enabled);
        let mut next_world =
            Basin::native(layout, seed.unwrap_or(host.world.scene.seed), host.world);
        if lab {
            host.stage
                .as_ref()
                .ok_or_else(|| io::Error::other("active lab still requires a stage"))?
                .place(&mut next_world);
        }
        Ok(Self {
            title,
            next_world,
            stage: host.stage,
            session,
            seasons: host.seasons,
            inputs,
            controls,
        })
    }

    /// Keep the grid when material slots and world geometry are compatible.
    pub(crate) fn apply_world(
        &mut self,
        current: &mut Basin,
        stage_unchanged: bool,
        time: Option<Time>,
    ) -> bool {
        let preserve = stage_unchanged
            && current.seed == self.next_world.seed
            && compatible(&current.pack, &self.next_world.pack);
        if preserve {
            let rule_change = current.pack.reactions != self.next_world.pack.reactions;
            std::mem::swap(&mut current.pack, &mut self.next_world.pack);
            if rule_change {
                current.rules_reloaded();
            }
        } else {
            self.next_world.time = current.time;
            std::mem::swap(current, &mut self.next_world);
        }
        if let Some(time) = time {
            current.time = time;
        }
        preserve
    }
}

pub(crate) fn compatible(current: &Pack, next: &Pack) -> bool {
    if current.materials.len() > next.materials.len() {
        return false;
    }
    for (old, new) in current.materials.iter().zip(&next.materials) {
        let mut candidate = new.clone();
        candidate.palette = old.palette.clone();
        if &candidate != old {
            return false;
        }
    }
    let mut same = next.clone();
    same.palette = current.palette.clone();
    same.materials = current.materials.clone();
    same.reactions = current.reactions.clone();
    same == *current
}

pub(crate) struct Watch {
    inbox: Receiver<Outcome>,
    stop: Arc<AtomicBool>,
    worker: Thread,
}

impl Watch {
    pub(crate) fn start(
        home: Home,
        layout: Layout,
        seed: Option<u32>,
        lab: bool,
    ) -> io::Result<Self> {
        let mut current = home.revision()?;
        let (out, inbox) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let worker = thread::Builder::new()
            .name("sand-mod-watch".into())
            .spawn(move || {
                let mut possible: Option<Revision> = None;
                let mut last_file_error: Option<String> = None;
                while !running.load(Ordering::Acquire) {
                    thread::park_timeout(POLL);
                    if running.load(Ordering::Acquire) {
                        break;
                    }
                    let revision = match home.revision() {
                        Ok(value) => {
                            last_file_error = None;
                            value
                        }
                        Err(e) => {
                            possible = None;
                            let msg = e.to_string();
                            if last_file_error.as_ref() != Some(&msg) {
                                match out.try_send(Err(msg.clone())) {
                                    Ok(()) => last_file_error = Some(msg),
                                    Err(TrySendError::Disconnected(_)) => break,
                                    Err(TrySendError::Full(_)) => {}
                                }
                            }
                            continue;
                        }
                    };
                    if revision == current {
                        possible = None;
                        continue;
                    }
                    if possible.as_ref() != Some(&revision) {
                        possible = Some(revision);
                        continue;
                    }
                    let candidate = Candidate::read(&home, layout, seed, lab)
                        .map(Box::new)
                        .map_err(|e| e.to_string());
                    // Atomic saves with several constituent files can overlap the
                    // validation. Never apply a candidate that straddled a write.
                    if home.revision().ok().as_ref() != Some(&revision) {
                        possible = None;
                        continue;
                    }
                    match out.try_send(candidate) {
                        Ok(()) => {
                            current = revision;
                            possible = None;
                        }
                        Err(TrySendError::Disconnected(_)) => break,
                        Err(TrySendError::Full(_)) => {}
                    }
                }
            })?;
        let worker = worker.thread().clone();
        Ok(Self {
            inbox,
            stop,
            worker,
        })
    }

    pub(crate) fn poll(&self) -> Option<Outcome> {
        match self.inbox.try_recv() {
            Ok(msg) => Some(msg),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.unpark();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn watches_valid_edits_and_rejects_incomplete_json() {
        let tmp = Temp(std::env::temp_dir().join(format!("sand-reload-{}", std::process::id())));
        fs::create_dir(&tmp.0).unwrap();
        for group in ["core", "modules"] {
            fs::create_dir(tmp.0.join(group)).unwrap();
            for entry in fs::read_dir(PathBuf::from("testdata/reference-home").join(group)).unwrap()
            {
                let entry = entry.unwrap();
                fs::copy(entry.path(), tmp.0.join(group).join(entry.file_name())).unwrap();
            }
        }
        let world_file = tmp.0.join("core/world.json");
        let before = fs::read(&world_file).unwrap();
        let home = Home::new(&tmp.0, None).unwrap();
        let mut active = Candidate::read(&home, Layout::WIDE, None, false)
            .unwrap()
            .next_world;
        let watch = Watch::start(home, Layout::WIDE, None, false).unwrap();
        let old_color = active.pack.palette.sky;
        let old_tick = active.tick;
        fs::write(&world_file, b"{").unwrap();
        assert!(watch
            .inbox
            .recv_timeout(Duration::from_secs(8))
            .unwrap()
            .is_err());
        assert_eq!(active.pack.palette.sky, old_color);
        let mut json: serde_json::Value = serde_json::from_slice(&before).unwrap();
        json["palette"]["sky"] = 17.into();
        let replacement = tmp.0.join("core/pending");
        fs::write(&replacement, serde_json::to_vec_pretty(&json).unwrap()).unwrap();
        fs::rename(&replacement, &world_file).unwrap();
        let mut ready = watch
            .inbox
            .recv_timeout(Duration::from_secs(8))
            .unwrap()
            .unwrap();
        let cells = active.cells.clone();
        assert!(ready.apply_world(&mut active, true, None));
        assert_eq!(active.pack.palette.sky, 17);
        assert!(active.cells == cells);
        assert_eq!(active.tick, old_tick);
        json["scene"]["seed"] = 7732.into();
        fs::write(&world_file, serde_json::to_vec_pretty(&json).unwrap()).unwrap();
        let mut ready = watch
            .inbox
            .recv_timeout(Duration::from_secs(8))
            .unwrap()
            .unwrap();
        assert!(!ready.apply_world(&mut active, true, None));
        assert_eq!(active.seed, 7732);
    }
}
