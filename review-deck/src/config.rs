use serde::Deserialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawConfig {
    repos: BTreeMap<String, String>,
    poll_minutes: Option<u64>,
    model: String,
    approve_body: Option<String>,
    editor: String,
    base_branch: Option<String>,
}

pub struct Config {
    pub repos: Vec<(String, PathBuf)>,
    pub poll_minutes: u64,
    pub model: String,
    pub approve_body: String,
    pub editor: String,
    pub base_branch: String,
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
            repos: raw.repos.into_iter().map(|(name, p)| (name, expand(&p))).collect(),
            poll_minutes: raw.poll_minutes.unwrap_or(30).max(1),
            model: raw.model,
            approve_body: raw.approve_body.unwrap_or_else(|| "LGTM, thanks!".into()),
            editor: raw.editor,
            base_branch: raw.base_branch.unwrap_or_else(|| "origin/master".into()),
            root,
            state_dir,
        })
    }

    pub fn repo_path(&self, repo: &str) -> Option<&Path> {
        self.repos.iter().find(|(name, _)| name == repo).map(|(_, p)| p.as_path())
    }

    pub fn editor(&self) -> String {
        if !self.editor.is_empty() {
            return self.editor.clone();
        }
        env::var("EDITOR").ok().filter(|e| !e.is_empty()).unwrap_or_else(|| "nvim".into())
    }

    pub fn style(&self) -> String {
        fs::read_to_string(self.root.join("style.md")).unwrap_or_default()
    }
}
