mod changes;

pub use changes::BranchChanges;
#[cfg(test)]
pub(crate) use changes::tests::{RepoFixture, run as run_test_git};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const MAX_METADATA_BYTES: u64 = 4096;

pub fn branch(cwd: &Path) -> Option<String> {
    let (_, dir) = repository(cwd)?;
    let head = read_metadata(&dir.join("HEAD"))?;
    let name = head
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("ref: refs/heads/")?;
    if name.is_empty()
        || name
            .chars()
            .any(|ch| ch.is_control() || ch.is_ascii_whitespace())
    {
        return None;
    }
    Some(name.to_owned())
}

pub fn project_name(cwd: &Path) -> Option<String> {
    let (root, _) = repository(cwd)?;
    root.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

pub fn hostname() -> Option<&'static str> {
    static HOST: OnceLock<Option<String>> = OnceLock::new();
    HOST.get_or_init(|| {
        #[cfg(target_os = "linux")]
        let name = fs::read_to_string("/proc/sys/kernel/hostname").ok();
        // Plain hostname reads the local OS value without a DNS lookup.
        #[cfg(not(target_os = "linux"))]
        let name = {
            let output = hidden_command("hostname").output().ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
        };
        let name = name?;
        let name = name.trim().trim_end_matches('.');
        (!name.is_empty()).then(|| name.to_ascii_lowercase())
    })
    .as_deref()
}

fn hidden_command(program: &str) -> Command {
    // Mutability is needed for the platform-specific command flag on Windows.
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn repository(cwd: &Path) -> Option<(&Path, PathBuf)> {
    if !cwd.is_dir() {
        return None;
    }
    for ancestor in cwd.ancestors() {
        let dot_git = ancestor.join(".git");
        match fs::metadata(&dot_git) {
            Ok(metadata) if metadata.is_dir() => return Some((ancestor, dot_git)),
            Ok(metadata) if metadata.is_file() => {
                // Linked worktrees and submodules store the Git directory in this file.
                let pointer = read_metadata(&dot_git)?;
                let dir = pointer
                    .trim_end_matches(['\r', '\n'])
                    .strip_prefix("gitdir: ")?;
                return Some((ancestor, ancestor.join(dir)));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            _ => return None,
        }
    }
    None
}

fn read_metadata(path: &Path) -> Option<String> {
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut content = String::new();
    File::open(path)
        .ok()?
        .take(MAX_METADATA_BYTES + 1)
        .read_to_string(&mut content)
        .ok()?;
    (content.len() <= MAX_METADATA_BYTES as usize).then_some(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn reads_checkout_and_linked_worktree_heads() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("statusline-git-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join("repo/.git/worktrees/linked")).unwrap();
        fs::create_dir_all(root.join("repo/src")).unwrap();
        fs::create_dir_all(root.join("linked")).unwrap();
        fs::write(root.join("repo/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(
            root.join("linked/.git"),
            "gitdir: ../repo/.git/worktrees/linked\r\n",
        )
        .unwrap();
        let linked_head = root.join("repo/.git/worktrees/linked/HEAD");
        fs::write(&linked_head, "ref: refs/heads/feature/layout\n").unwrap();
        let main = branch(&root.join("repo/src"));
        let linked = branch(&root.join("linked"));
        assert_eq!(
            project_name(&root.join("repo/src")).as_deref(),
            Some("repo")
        );
        assert_eq!(
            project_name(&root.join("linked")).as_deref(),
            Some("linked")
        );
        assert_eq!(project_name(&root.join("missing")), None);
        fs::write(linked_head, "8717ca7cc936f7131e0f40daba54c4b6e1e056dd\n").unwrap();
        let detached = branch(&root.join("linked"));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(main.as_deref(), Some("main"));
        assert_eq!(linked.as_deref(), Some("feature/layout"));
        assert_eq!(detached, None);
    }
}
