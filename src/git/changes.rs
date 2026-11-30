use super::hidden_command;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

const REFRESH_INTERVAL: Duration = Duration::from_secs(3);
const CACHE_CAPACITY: usize = 32;
const QUEUE_CAPACITY: usize = 8;

pub struct BranchChanges {
    queue: mpsc::SyncSender<PathBuf>,
    cache: Arc<Mutex<Cache>>,
}

type Cache = HashMap<PathBuf, Entry>;

struct Entry {
    checked_at: Option<Instant>,
    last_read: Instant,
    pending: bool,
    result: Option<CommittedChanges>,
}

#[derive(Clone)]
struct CommittedChanges {
    head: String,
    base: String,
    lines: LineChanges,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineChanges {
    additions: u64,
    deletions: u64,
}

impl std::fmt::Display for LineChanges {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.additions == 0 && self.deletions == 0 {
            f.write_str("No changes")
        } else {
            write!(f, "+{} -{}", self.additions, self.deletions)
        }
    }
}

impl BranchChanges {
    pub fn start() -> Option<Self> {
        let (queue, jobs) = mpsc::sync_channel(QUEUE_CAPACITY);
        let cache = Arc::new(Mutex::new(Cache::new()));
        let worker_cache = Arc::clone(&cache);
        thread::Builder::new()
            .name("statusline-git".to_owned())
            .spawn(move || refresh(jobs, worker_cache))
            .ok()?;
        Some(Self { queue, cache })
    }

    pub fn get(&self, cwd: &Path) -> Option<LineChanges> {
        self.get_at(cwd, Instant::now())
    }

    fn get_at(&self, cwd: &Path, now: Instant) -> Option<LineChanges> {
        let mut cache = self.cache.lock().ok()?;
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
            && self.queue.try_send(cwd.to_owned()).is_ok()
        {
            entry.pending = true;
        }
        entry.result.as_ref().map(|result| result.lines)
    }
}

fn refresh(jobs: mpsc::Receiver<PathBuf>, cache: Arc<Mutex<Cache>>) {
    for cwd in jobs {
        let previous = cache
            .lock()
            .ok()
            .and_then(|entries| entries.get(&cwd)?.result.clone());
        // Run every Git subprocess outside the lock used by the MCP read path.
        let result = committed_changes(&cwd, previous);
        if let Ok(mut entries) = cache.lock()
            && let Some(entry) = entries.get_mut(&cwd)
        {
            entry.result = result;
            entry.pending = false;
            entry.checked_at = Some(Instant::now());
        }
    }
}

fn committed_changes(cwd: &Path, previous: Option<CommittedChanges>) -> Option<CommittedChanges> {
    let head = resolve_commit(cwd, "HEAD")?;
    let base = default_branch(cwd)?;
    if let Some(previous) = previous
        && previous.head == head
        && previous.base == base
    {
        return Some(previous);
    }
    let merge_base = git(cwd, &["merge-base", &base, &head])?;
    let merge_base = merge_base.trim();
    if !is_object_id(merge_base) {
        return None;
    }
    let diff = git(
        cwd,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--numstat",
            merge_base,
            &head,
            "--",
        ],
    )?;
    let lines = diff.lines().fold(
        LineChanges {
            additions: 0,
            deletions: 0,
        },
        |mut total, line| {
            let mut columns = line.split('\t');
            let count = |column: Option<&str>| {
                column
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(0)
            };
            total.additions = total.additions.saturating_add(count(columns.next()));
            total.deletions = total.deletions.saturating_add(count(columns.next()));
            total
        },
    );
    Some(CommittedChanges { head, base, lines })
}

fn default_branch(cwd: &Path) -> Option<String> {
    // Prefer locally available symbolic remote HEADs, with origin first.
    let remotes = git(cwd, &["remote"]).unwrap_or_default();
    for remote in
        std::iter::once("origin").chain(remotes.lines().filter(|remote| *remote != "origin"))
    {
        let prefix = format!("refs/remotes/{remote}/");
        let Some(reference) = git(cwd, &["symbolic-ref", "--quiet", &format!("{prefix}HEAD")])
        else {
            continue;
        };
        let reference = reference.trim();
        if reference.starts_with(&prefix)
            && let Some(base) = resolve_commit(cwd, reference)
        {
            return Some(base);
        }
    }
    ["refs/heads/main", "refs/heads/master"]
        .into_iter()
        .find_map(|reference| resolve_commit(cwd, reference))
}

fn resolve_commit(cwd: &Path, reference: &str) -> Option<String> {
    let output = git(
        cwd,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("{reference}^{{commit}}"),
        ],
    )?;
    let commit = output.trim();
    is_object_id(commit).then(|| commit.to_owned())
}

fn is_object_id(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = hidden_command("git")
        .args(["--no-optional-locks", "-c", "safe.bareRepository=explicit"])
        .args(args)
        .current_dir(cwd)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::fs;
    use std::io::ErrorKind;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    pub(crate) struct RepoFixture(pub(crate) PathBuf);

    impl RepoFixture {
        pub(crate) fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir();
            let pid = std::process::id();
            loop {
                let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                let path = root.join(format!("codex-branch-{pid}-{nonce}-{id}"));
                match fs::create_dir(&path) {
                    Ok(()) => return Self(path),
                    Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                    Err(err) => panic!("could not create test directory {path:?}: {err}"),
                }
            }
        }
    }

    impl Drop for RepoFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn run(cwd: &Path, args: &[&str]) {
        let result = Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.autocrlf=false",
            ])
            .args(args)
            .current_dir(cwd)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    fn wait_for(cache: &BranchChanges, cwd: &Path, expected: LineChanges) {
        let until = Instant::now() + Duration::from_secs(8);
        while Instant::now() < until {
            if cache.get(cwd) == Some(expected) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("branch stats did not refresh to {expected}");
    }

    #[test]
    fn refreshes_committed_worktree_diff_when_head_or_default_ref_moves() {
        let fixture = RepoFixture::new();
        let main = fixture.0.join("main-checkout");
        let feature = fixture.0.join("feature-checkout");
        fs::create_dir(&main).unwrap();
        run(&main, &["init", "-b", "main"]);
        fs::write(main.join("numbered.txt"), "old\nkeep\n").unwrap();
        run(&main, &["add", "numbered.txt"]);
        run(&main, &["commit", "-m", "Base"]);
        run(
            &main,
            &["update-ref", "refs/remotes/upstream/trunk", "HEAD"],
        );
        run(
            &main,
            &[
                "symbolic-ref",
                "refs/remotes/upstream/HEAD",
                "refs/remotes/upstream/trunk",
            ],
        );
        run(
            &main,
            &[
                "remote",
                "add",
                "upstream",
                "https://example.invalid/no-network",
            ],
        );
        run(
            &main,
            &["worktree", "add", "-b", "topic", feature.to_str().unwrap()],
        );
        fs::write(feature.join("numbered.txt"), "new\nkeep\nextra\n").unwrap();
        run(&feature, &["commit", "-am", "Topic"]);
        // Local main and the remote HEAD disagree. Use the remote-tracking ref.
        run(&main, &["merge", "--ff-only", "topic"]);
        fs::write(feature.join("numbered.txt"), "staged and unstaged edits\n").unwrap();
        run(&feature, &["add", "numbered.txt"]);
        fs::write(feature.join("numbered.txt"), "unstaged edit\n").unwrap();
        fs::write(feature.join("untracked.txt"), "untracked\n").unwrap();

        let cache = BranchChanges::start().unwrap();
        assert_eq!(cache.get(&feature), None);
        wait_for(
            &cache,
            &feature,
            LineChanges {
                additions: 2,
                deletions: 1,
            },
        );

        run(&feature, &["commit", "-m", "Commit staged edit"]);
        cache.get_at(&feature, Instant::now() + REFRESH_INTERVAL);
        wait_for(
            &cache,
            &feature,
            LineChanges {
                additions: 1,
                deletions: 2,
            },
        );

        run(
            &feature,
            &["update-ref", "refs/remotes/upstream/trunk", "HEAD"],
        );
        cache.get_at(&feature, Instant::now() + REFRESH_INTERVAL);
        wait_for(
            &cache,
            &feature,
            LineChanges {
                additions: 0,
                deletions: 0,
            },
        );
    }

    #[test]
    fn hides_committed_stats_if_no_local_default_ref_is_known() {
        let fixture = RepoFixture::new();
        run(&fixture.0, &["init", "-b", "topic"]);
        run(
            &fixture.0,
            &["commit", "--allow-empty", "-m", "Initial commit"],
        );
        assert!(committed_changes(&fixture.0, None).is_none());
    }
}
