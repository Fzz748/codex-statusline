use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const MAX_METADATA_BYTES: u64 = 4096;

pub fn branch(cwd: &Path) -> Option<String> {
    if !cwd.is_dir() {
        return None;
    }
    let dir = git_dir(cwd)?;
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

fn git_dir(cwd: &Path) -> Option<PathBuf> {
    for ancestor in cwd.ancestors() {
        let dot_git = ancestor.join(".git");
        match fs::metadata(&dot_git) {
            Ok(metadata) if metadata.is_dir() => return Some(dot_git),
            Ok(metadata) if metadata.is_file() => {
                // Linked worktrees and submodules store the Git directory in this file.
                let pointer = read_metadata(&dot_git)?;
                let dir = pointer
                    .trim_end_matches(['\r', '\n'])
                    .strip_prefix("gitdir: ")?;
                return Some(ancestor.join(dir));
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
        fs::write(linked_head, "8717ca7cc936f7131e0f40daba54c4b6e1e056dd\n").unwrap();
        let detached = branch(&root.join("linked"));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(main.as_deref(), Some("main"));
        assert_eq!(linked.as_deref(), Some("feature/layout"));
        assert_eq!(detached, None);
    }
}
