use std::path::{Path, PathBuf};

/// A project folder that can become a tmux session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Project {
    pub dir: PathBuf,
    /// The folder name, as the list shows it.
    pub label: String,
    /// The session name that the folder gets: the folder name with dots as underscores.
    pub session: String,
}

impl Project {
    fn new(dir: PathBuf) -> Option<Self> {
        let label = dir.file_name()?.to_str()?.to_owned();
        Some(Self {
            session: label.replace('.', "_"),
            label,
            dir,
        })
    }
}

/// Reads the space-separated `spec`: `DIR/*` gives each folder in DIR, `DIR` gives DIR. `~/` is the home folder.
pub fn discover(spec: &str, home: &Path) -> Vec<Project> {
    let mut projects = Vec::new();
    for word in spec.split_whitespace() {
        let path = match word.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(word),
        };
        if path.file_name().is_some_and(|name| name == "*") {
            let Some(parent) = path.parent() else {
                continue;
            };
            let Ok(entries) = std::fs::read_dir(parent) else {
                continue;
            };
            let mut dirs: Vec<_> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .filter(|path| {
                    !path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
                })
                .collect();
            dirs.sort();
            projects.extend(dirs.into_iter().filter_map(Project::new));
        } else if path.is_dir() {
            projects.extend(Project::new(path));
        }
    }
    projects
}

/// Each word of `query` occurs in `text`, without regard to case.
pub fn matches(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|word| text.contains(&word.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_folders_and_names_their_sessions() {
        let root =
            std::env::temp_dir().join(format!("agent-radar-projects-{}", std::process::id()));
        for dir in ["code/web.app", "code/api", "code/.hidden", "notes"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("code/file.txt"), "").unwrap();

        let projects = discover("~/code/* ~/notes ~/missing", &root);
        std::fs::remove_dir_all(&root).unwrap();

        let names: Vec<_> = projects
            .iter()
            .map(|p| (p.label.as_str(), p.session.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![("api", "api"), ("web.app", "web_app"), ("notes", "notes")]
        );
    }

    #[test]
    fn matches_every_word_without_case() {
        assert!(matches("", "anything"));
        assert!(matches("CAMP web", "campaign-manager-web"));
        assert!(!matches("camp api", "campaign-manager-web"));
    }
}
