use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub(super) const REFRESH_INTERVAL: Duration = Duration::from_secs(3);
const CACHE_CAPACITY: usize = 32;
const QUEUE_CAPACITY: usize = 8;

// The MCP loop owns the cache. Even a worker stuck in the filesystem cannot
// hold a lock or make the reader wait for a job or a result.
pub struct DirectoryCache<T> {
    jobs: mpsc::SyncSender<(PathBuf, Option<T>)>,
    completed: mpsc::Receiver<(PathBuf, Option<T>, Instant)>,
    entries: RefCell<HashMap<PathBuf, Entry<T>>>,
}

struct Entry<T> {
    checked_at: Option<Instant>,
    last_read: Instant,
    pending: bool,
    result: Option<T>,
}

impl<T: Clone + Send + 'static> DirectoryCache<T> {
    pub(super) fn with_worker(
        name: &str,
        read: impl Fn(&Path, Option<T>) -> Option<T> + Send + 'static,
    ) -> Option<Self> {
        let (jobs, requests) = mpsc::sync_channel::<(PathBuf, Option<T>)>(QUEUE_CAPACITY);
        let (results, completed) = mpsc::sync_channel(QUEUE_CAPACITY);
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                for (cwd, previous) in requests {
                    let result = read(&cwd, previous);
                    if results.send((cwd, result, Instant::now())).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            jobs,
            completed,
            entries: RefCell::new(HashMap::new()),
        })
    }

    pub fn get(&self, cwd: &Path) -> Option<T> {
        self.get_at(cwd, Instant::now())
    }

    pub(super) fn get_at(&self, cwd: &Path, now: Instant) -> Option<T> {
        let mut cache = self.entries.borrow_mut();
        for (path, result, checked_at) in self.completed.try_iter() {
            if let Some(entry) = cache.get_mut(&path) {
                entry.result = result;
                entry.pending = false;
                entry.checked_at = Some(checked_at);
            }
        }
        if cache.len() >= CACHE_CAPACITY && !cache.contains_key(cwd) {
            let oldest = cache
                .iter()
                .filter(|(_, entry)| !entry.pending)
                .min_by_key(|(_, entry)| entry.last_read)
                .map(|(path, _)| path.clone())?;
            cache.remove(&oldest);
        }
        let entry = cache.entry(cwd.to_owned()).or_insert(Entry {
            checked_at: None,
            last_read: now,
            pending: false,
            result: None,
        });
        entry.last_read = now;
        if !entry.pending
            && entry
                .checked_at
                .is_none_or(|at| now.saturating_duration_since(at) >= REFRESH_INTERVAL)
            && self
                .jobs
                .try_send((cwd.to_owned(), entry.result.clone()))
                .is_ok()
        {
            entry.pending = true;
        }
        entry.result.clone()
    }
}
