//! Debounced package watching shared by independent Core and scene runtimes.
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

pub struct StablePackageWatcher<T> {
    queue: mpsc::Receiver<io::Result<T>>,
    stop: Arc<AtomicBool>,
}

impl<T> StablePackageWatcher<T> {
    pub fn wait_for_change(&mut self, timeout: Duration) -> Option<io::Result<T>> {
        self.queue.recv_timeout(timeout).ok()
    }

    pub fn poll(&self) -> Option<io::Result<T>> {
        self.queue.try_recv().ok()
    }
}

impl<T> Drop for StablePackageWatcher<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn watch<T: Send + 'static>(
    name: &str,
    root: PathBuf,
    initial: u64,
    fingerprint: fn(&Path) -> io::Result<u64>,
    load: fn(&Path) -> io::Result<T>,
) -> io::Result<StablePackageWatcher<T>> {
    let (send, queue) = mpsc::sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new().name(name.into()).spawn(move || {
        let mut last = Ok(initial);
        let mut stable = None;
        while !flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(400));
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let now = fingerprint(&root).map_err(|error| error.to_string());
            if now == last {
                stable = None;
                continue;
            }
            if stable.as_ref() != Some(&now) {
                stable = Some(now);
                continue;
            }
            let candidate = match &now {
                Ok(expected) => {
                    let found = load(&root);
                    if fingerprint(&root).ok() != Some(*expected) {
                        stable = None;
                        continue;
                    }
                    found
                }
                Err(error) => Err(io::Error::new(io::ErrorKind::InvalidData, error.clone())),
            };
            match send.try_send(candidate) {
                Ok(()) => {
                    last = now;
                    stable = None;
                }
                Err(mpsc::TrySendError::Full(_)) => {}
                Err(mpsc::TrySendError::Disconnected(_)) => break,
            }
        }
    })?;
    Ok(StablePackageWatcher { queue, stop })
}
