//! One detached git worktree per PR, made from a local clone that is found under `code_dir`.

use crate::gh::run;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// `owner/repo` from a GitHub remote URL (ssh://, scp-like, or https), in lower case.
pub fn repo_from_url(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    let mut parts = url.rsplit(['/', ':']);
    let repo = parts.next().filter(|s| !s.is_empty())?;
    let owner = parts.next().filter(|s| !s.is_empty() && !s.contains('@'))?;
    Some(format!("{owner}/{repo}").to_lowercase())
}

fn origin_url(git_config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in git_config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line == r#"[remote "origin"]"#;
        } else if in_origin {
            if let Some(url) = line
                .strip_prefix("url")
                .map(str::trim_start)
                .and_then(|l| l.strip_prefix('='))
            {
                return Some(url.trim().to_string());
            }
        }
    }
    None
}

/// Map `owner/repo` (lower case) to a clone in `code_dir`. Only main clones count (a `.git` folder).
/// When more than one clone has the same origin, the folder with the repository name wins.
pub fn discover(code_dir: &Path) -> BTreeMap<String, PathBuf> {
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    let Ok(entries) = fs::read_dir(code_dir) else {
        return found;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with('.'))
        })
        .collect();
    dirs.sort();
    for dir in dirs {
        let Ok(config) = fs::read_to_string(dir.join(".git/config")) else {
            continue;
        };
        let Some(repo) = origin_url(&config).as_deref().and_then(repo_from_url) else {
            continue;
        };
        let named = dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| repo.ends_with(&format!("/{}", n.to_lowercase())));
        if named || !found.contains_key(&repo) {
            found.insert(repo, dir);
        }
    }
    found
}

pub fn path(root: &Path, repo: &str, number: u64) -> PathBuf {
    root.join(repo.rsplit('/').next().unwrap_or(repo))
        .join(format!("pr-{number}"))
}

fn pr_ref(number: u64) -> String {
    format!("refs/review-deck/pr-{number}")
}

/// Git with hooks turned off, so that repository hooks (for example husky) do not run in review worktrees.
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut full = vec!["git", "-c", "core.hooksPath=/dev/null"];
    full.extend_from_slice(args);
    run(&full, Some(dir), None)
}

fn is_dirty(wt: &Path) -> Result<bool, String> {
    Ok(
        !git(wt, &["status", "--porcelain", "--untracked-files=no"])?
            .trim()
            .is_empty(),
    )
}

/// Make the worktree for the PR. When `update` is true, also move an existing worktree to the latest PR head.
/// Return the worktree HEAD. Refuse to move a worktree that has changes to tracked files.
pub fn sync(
    clone: &Path,
    wt: &Path,
    number: u64,
    base_ref: &str,
    update: bool,
) -> Result<String, String> {
    let exists = wt.join(".git").exists();
    if exists && !update {
        return Ok(git(wt, &["rev-parse", "HEAD"])?.trim().to_string());
    }
    let pr_ref = pr_ref(number);
    let mut fetch = vec![
        "fetch".to_string(),
        "-q".into(),
        "origin".into(),
        format!("+pull/{number}/head:{pr_ref}"),
    ];
    if !base_ref.is_empty() {
        fetch.push(format!(
            "+refs/heads/{base_ref}:refs/remotes/origin/{base_ref}"
        ));
    }
    git(clone, &fetch.iter().map(String::as_str).collect::<Vec<_>>())?;
    if exists {
        if is_dirty(wt)? {
            return Err(format!(
                "{} has changes to tracked files; it stays at the old head",
                wt.display()
            ));
        }
        git(wt, &["checkout", "-q", "--detach", &pr_ref])?;
    } else {
        if let Some(parent) = wt.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        git(clone, &["worktree", "prune"])?;
        git(
            clone,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &wt.to_string_lossy(),
                &pr_ref,
            ],
        )?;
    }
    Ok(git(wt, &["rev-parse", "HEAD"])?.trim().to_string())
}

/// Remove the worktree and its ref. Git refuses when the worktree has changes or untracked files.
pub fn remove(clone: &Path, wt: &Path, number: u64) -> Result<(), String> {
    if wt.exists() {
        git(clone, &["worktree", "remove", &wt.to_string_lossy()])?;
    }
    let _ = git(clone, &["update-ref", "-d", &pr_ref(number)]);
    if let Some(parent) = wt.parent() {
        let _ = fs::remove_dir(parent);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_remote_urls() {
        for url in [
            "ssh://org-1@github.com/linkedin-multiproduct/campaign-manager-web",
            "ssh://org-1@github.com/linkedin-multiproduct/campaign-manager-web.git",
            "org-1@github.com:linkedin-multiproduct/campaign-manager-web.git",
            "https://github.com/LinkedIn-Multiproduct/campaign-manager-web/",
        ] {
            assert_eq!(
                repo_from_url(url).as_deref(),
                Some("linkedin-multiproduct/campaign-manager-web"),
                "{url}"
            );
        }
        assert_eq!(repo_from_url("git@github.com:repo.git"), None);
    }

    #[test]
    fn reads_origin_and_prefers_named_folder() {
        let config = "[core]\n\turl = x\n[remote \"upstream\"]\n\turl = https://github.com/a/b\n[remote \"origin\"]\n\turl = https://github.com/o/r.git\n";
        assert_eq!(
            origin_url(config).as_deref(),
            Some("https://github.com/o/r.git")
        );

        let dir = std::env::temp_dir().join(format!("rd-discover-{}", std::process::id()));
        for name in ["r-2", "r", ".reviews", "other"] {
            fs::create_dir_all(dir.join(name).join(".git")).unwrap();
            fs::write(dir.join(name).join(".git/config"), config).unwrap();
        }
        let found = discover(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found["o/r"], dir.join("r"));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(path(Path::new("/w"), "o/r", 7), PathBuf::from("/w/r/pr-7"));
    }
}
