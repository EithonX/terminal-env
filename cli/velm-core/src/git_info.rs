use std::fs;
use std::path::{Path, PathBuf};

use crate::paths::{canonicalize_clean, read_trimmed_file};

#[derive(Debug, Clone)]
pub struct GitRepoInfo {
    pub name: String,
    pub root: PathBuf,
    pub branch: Option<String>,
    pub detached: bool,
    pub commit: Option<String>,
    pub full_commit: Option<String>,
}

pub fn discover_repo(start: &Path, read_head: bool) -> Option<GitRepoInfo> {
    let mut cur = start;
    loop {
        let dot_git = cur.join(".git");
        if dot_git.exists() {
            let root = canonicalize_clean(cur).unwrap_or_else(|_| cur.to_path_buf());
            let name = root
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !read_head {
                return Some(GitRepoInfo {
                    name,
                    root,
                    branch: None,
                    detached: false,
                    commit: None,
                    full_commit: None,
                });
            }
            let (git_dir, common_dir) = resolve_git_dirs(&root, &dot_git)?;
            let (branch, detached, full_commit) = read_head_state(&git_dir, &common_dir);
            let commit = full_commit.as_deref().map(short_sha);
            return Some(GitRepoInfo {
                name,
                root,
                branch,
                detached,
                commit,
                full_commit,
            });
        }
        match cur.parent() {
            Some(parent) if parent != cur => cur = parent,
            _ => return None,
        }
    }
}

fn resolve_git_dirs(root: &Path, dot_git: &Path) -> Option<(PathBuf, PathBuf)> {
    if dot_git.is_dir() {
        return Some((dot_git.to_path_buf(), dot_git.to_path_buf()));
    }
    if dot_git.is_file() {
        let content = fs::read_to_string(dot_git).ok()?;
        let line = content.lines().next()?.trim();
        let raw_dir = line.strip_prefix("gitdir:")?.trim();
        let candidate = Path::new(raw_dir);
        let git_dir = if candidate.is_absolute() {
            candidate.to_path_buf()
        } else {
            root.join(candidate)
        };
        let git_dir = canonicalize_clean(&git_dir).unwrap_or(git_dir);
        let common_dir = match read_trimmed_file(&git_dir.join("commondir")) {
            Some(rel) => {
                let p = Path::new(&rel);
                let joined = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    git_dir.join(p)
                };
                canonicalize_clean(&joined).unwrap_or(joined)
            }
            None => git_dir.clone(),
        };
        return Some((git_dir, common_dir));
    }
    None
}

fn read_head_state(git_dir: &Path, common_dir: &Path) -> (Option<String>, bool, Option<String>) {
    let Some(head) = read_trimmed_file(&git_dir.join("HEAD")) else {
        return (None, false, None);
    };
    if let Some(rest) = head.strip_prefix("ref:") {
        let ref_name = rest.trim();
        let branch = ref_name.strip_prefix("refs/heads/").map(str::to_string);
        let detached = branch.is_none();
        let sha = resolve_ref(git_dir, common_dir, ref_name, 0);
        return (branch, detached, sha);
    }
    if is_commit_hex(&head) {
        return (None, true, Some(head));
    }
    (None, false, None)
}

fn resolve_ref(git_dir: &Path, common_dir: &Path, ref_name: &str, depth: u8) -> Option<String> {
    if depth >= 4 {
        return None;
    }
    for base in [git_dir, common_dir] {
        let ref_path = base.join(ref_name);
        if let Some(val) = read_trimmed_file(&ref_path) {
            if let Some(target) = val.strip_prefix("ref:") {
                return resolve_ref(git_dir, common_dir, target.trim(), depth + 1);
            }
            if is_commit_hex(&val) {
                return Some(val);
            }
        }
    }
    let packed = fs::read_to_string(common_dir.join("packed-refs")).ok()?;
    for line in packed.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('^') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(sha) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        if name == ref_name && is_commit_hex(sha) {
            return Some(sha.to_string());
        }
    }
    None
}

fn is_commit_hex(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn short_sha(sha: &str) -> String {
    sha.chars().take(7).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("velm-git-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_branch_and_packed_ref_without_git_process() {
        let dir = temp_dir("packed");
        let git = dir.join(".git");
        fs::create_dir_all(&git).unwrap();
        let sha = "0123456789abcdef0123456789abcdef01234567";
        fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(git.join("packed-refs"), format!("# pack\n{sha} refs/heads/main\n")).unwrap();

        let sub = dir.join("nested").join("pkg");
        fs::create_dir_all(&sub).unwrap();
        let info = discover_repo(&sub, true).expect("repo detected");
        assert_eq!(info.branch.as_deref(), Some("main"));
        assert!(!info.detached);
        assert_eq!(info.full_commit.as_deref(), Some(sha));
        assert_eq!(info.commit.as_deref(), Some("0123456"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_detached_head() {
        let dir = temp_dir("detached");
        let git = dir.join(".git");
        fs::create_dir_all(&git).unwrap();
        let sha = "fedcba9876543210fedcba9876543210fedcba98";
        fs::write(git.join("HEAD"), format!("{sha}\n")).unwrap();

        let info = discover_repo(&dir, true).expect("repo detected");
        assert_eq!(info.branch, None);
        assert!(info.detached);
        assert_eq!(info.commit.as_deref(), Some("fedcba9"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_linked_worktree_gitfile() {
        let base = temp_dir("worktree");
        let main_git = base.join("main-repo").join(".git");
        let wt_git = main_git.join("worktrees").join("wt1");
        let wt_dir = base.join("wt1");
        fs::create_dir_all(&wt_git).unwrap();
        fs::create_dir_all(&wt_dir).unwrap();

        let sha = "abcdef0123456789abcdef0123456789abcdef01";
        fs::write(wt_git.join("commondir"), "../..\n").unwrap();
        fs::write(wt_git.join("HEAD"), "ref: refs/heads/feat\n").unwrap();
        fs::create_dir_all(main_git.join("refs").join("heads")).unwrap();
        fs::write(main_git.join("refs").join("heads").join("feat"), format!("{sha}\n")).unwrap();
        fs::write(wt_dir.join(".git"), format!("gitdir: {}\n", wt_git.display())).unwrap();

        let info = discover_repo(&wt_dir, true).expect("worktree detected");
        assert_eq!(info.branch.as_deref(), Some("feat"));
        assert!(!info.detached);
        assert_eq!(info.commit.as_deref(), Some("abcdef0"));

        let _ = fs::remove_dir_all(&base);
    }
}
