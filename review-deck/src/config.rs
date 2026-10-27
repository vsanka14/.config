use serde::Deserialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawConfig {
    repos: BTreeMap<String, String>,
    poll_minutes: Option<u64>,
    model: String,
    approve_body: Option<String>,
    editor: String,
    base_branch: Option<String>,
    code_dir: Option<String>,
    worktree_root: Option<String>,
    width: Option<u16>,
    team_requests: Option<bool>,
    ignore_authors: Option<Vec<String>>,
    ignore_repos: Vec<String>,
}

pub struct Config {
    pub repos: Vec<(String, PathBuf)>,
    pub poll_minutes: u64,
    pub model: String,
    pub approve_body: String,
    pub editor: String,
    pub base_branch: String,
    pub code_dir: PathBuf,
    pub worktree_root: PathBuf,
    pub width: u16,
    pub team_requests: bool,
    pub ignore: Ignore,
    pub root: PathBuf,
    pub state_dir: PathBuf,
}

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

pub fn expand(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(path),
    }
}

/// Review requests to skip: author and `owner/repo` globs, where `*` matches any text. Case is ignored.
#[derive(Clone, Default)]
pub struct Ignore {
    pub authors: Vec<String>,
    pub repos: Vec<String>,
}

impl Ignore {
    pub fn skips(&self, repo: &str, author: &str) -> bool {
        self.authors.iter().any(|p| glob(p, author)) || self.repos.iter().any(|p| glob(p, repo))
    }
}

pub fn glob(pattern: &str, text: &str) -> bool {
    let (p, t) = (pattern.to_lowercase(), text.to_lowercase());
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == t;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !t.starts_with(first)
        || !t[first.len()..].ends_with(last)
        || t.len() < first.len() + last.len()
    {
        return false;
    }
    let mut rest = &t[first.len()..t.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    true
}

impl Config {
    pub fn load() -> Result<Self, String> {
        let root = env::var_os("REVIEW_DECK_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".config/review-deck"));
        let state_dir = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/state"))
            .join("review-deck");
        let path = root.join("config.toml");
        let raw: RawConfig = match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
            Err(_) => RawConfig::default(),
        };
        Ok(Config {
            repos: raw
                .repos
                .into_iter()
                .map(|(name, p)| (name.to_lowercase(), expand(&p)))
                .collect(),
            poll_minutes: raw.poll_minutes.unwrap_or(30).max(1),
            model: raw.model,
            approve_body: raw.approve_body.unwrap_or_else(|| "LGTM, thanks!".into()),
            editor: raw.editor,
            base_branch: raw.base_branch.unwrap_or_else(|| "origin/master".into()),
            code_dir: expand(raw.code_dir.as_deref().unwrap_or("~/code")),
            width: raw.width.unwrap_or(120),
            team_requests: raw.team_requests.unwrap_or(false),
            ignore: Ignore {
                authors: raw.ignore_authors.unwrap_or_else(|| {
                    ["svc-*", "app/*", "*[bot]", "*-bot", "*-bot_*"]
                        .map(String::from)
                        .to_vec()
                }),
                repos: raw.ignore_repos,
            },
            worktree_root: expand(raw.worktree_root.as_deref().unwrap_or("~/code/.reviews")),
            root,
            state_dir,
        })
    }

    /// Clones for each `owner/repo`: the clones found in `code_dir`, then the `[repos]` overrides.
    pub fn clones(&self) -> BTreeMap<String, PathBuf> {
        let mut found = crate::worktree::discover(&self.code_dir);
        found.extend(self.repos.iter().cloned());
        found
    }

    pub fn editor(&self) -> String {
        if !self.editor.is_empty() {
            return self.editor.clone();
        }
        env::var("EDITOR")
            .ok()
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| "nvim".into())
    }

    pub fn style(&self) -> String {
        fs::read_to_string(self.root.join("style.md")).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob("svc-*", "svc-gha-ci-bot_LinkedIn"));
        assert!(glob("*[bot]", "li-dep-eng[bot]"));
        assert!(glob("app/*", "app/li-dep-eng"));
        assert!(glob("*-bot_*", "svc-jkeeper-bot_LinkedIn"));
        assert!(glob("linkedin-context/*", "linkedin-context/core"));
        assert!(!glob("svc-*", "vsankar_LinkedIn"));
        assert!(!glob("*-bot", "robot"));
        assert!(glob("a*a", "aa") && !glob("a*a", "a"));
    }
}
