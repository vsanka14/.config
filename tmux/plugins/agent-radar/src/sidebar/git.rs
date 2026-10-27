use std::fs;
use std::path::Path;

/// Branch (or short detached commit) for the repository that contains `path`.
pub fn branch(path: &Path) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    for directory in path.ancestors() {
        let dot_git = directory.join(".git");
        if dot_git.is_dir() {
            return head(&dot_git);
        }
        if dot_git.is_file() {
            // Worktrees and submodules point at their real git directory.
            let text = fs::read_to_string(&dot_git).ok()?;
            let target = text.strip_prefix("gitdir:")?.trim();
            return head(&directory.join(target));
        }
    }
    None
}

fn head(git_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let text = text.trim();
    match text.strip_prefix("ref:") {
        Some(reference) => {
            let reference = reference.trim();
            Some(
                reference
                    .strip_prefix("refs/heads/")
                    .unwrap_or(reference)
                    .to_owned(),
            )
        }
        None if !text.is_empty() => Some(text.chars().take(7).collect()),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(label: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("agent-radar-git-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        path
    }

    #[test]
    fn reads_branches_detached_heads_and_worktrees_from_nested_paths() {
        let root = temp("branches");
        let repo = root.join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("src/deep")).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/vsankar/sidebar\n").unwrap();
        assert_eq!(
            branch(&repo.join("src/deep")).as_deref(),
            Some("vsankar/sidebar")
        );

        let worktree = root.join("worktree");
        let worktree_git = repo.join(".git/worktrees/wt");
        fs::create_dir_all(&worktree).unwrap();
        fs::create_dir_all(&worktree_git).unwrap();
        fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", worktree_git.display()),
        )
        .unwrap();
        fs::write(worktree_git.join("HEAD"), "0123456789abcdef\n").unwrap();
        assert_eq!(branch(&worktree).as_deref(), Some("0123456"));

        assert_eq!(branch(Path::new("relative")), None);
        let _ = fs::remove_dir_all(root);
    }
}
