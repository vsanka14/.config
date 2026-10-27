//! Run headless Copilot CLI turns in one persistent session per PR.

use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

/// The agent only reads and talks. review-deck itself posts, approves, and checks out,
/// and only after the user confirms.
pub const DENY_TOOLS: &[&str] = &[
    "write",
    "shell(gh pr review)",
    "shell(gh pr comment)",
    "shell(gh pr merge)",
    "shell(gh pr edit)",
    "shell(gh pr close)",
    "shell(gh pr ready)",
    "shell(gh pr checkout)",
    "shell(git push)",
    "shell(git commit)",
    "shell(git checkout)",
    "shell(git switch)",
    "shell(git reset)",
    "shell(git stash)",
    "shell(git rebase)",
    "shell(git merge)",
];

pub fn build_command(
    prompt: &str,
    session_id: &str,
    resume: bool,
    cwd: &Path,
    model: &str,
    name: &str,
) -> Vec<String> {
    let mut cmd: Vec<String> = [
        "copilot",
        "-p",
        prompt,
        "--allow-all-tools",
        "--output-format",
        "json",
        "-C",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    cmd.push(cwd.display().to_string());
    cmd.extend(DENY_TOOLS.iter().map(|t| format!("--deny-tool={t}")));
    // --session-id resumes the session when it exists and creates it otherwise.
    cmd.push(format!("--session-id={session_id}"));
    if !resume {
        cmd.push(format!("--name={name}"));
    }
    if !model.is_empty() {
        cmd.push(format!("--model={model}"));
    }
    cmd
}

#[derive(Debug, Default)]
pub struct AgentResult {
    pub text: String,
    pub messages: usize,
    pub error: String,
}

fn first_line(s: &str, max: usize) -> String {
    s.trim()
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(max)
        .collect()
}

fn describe_tool(data: &Value) -> String {
    let name = data["toolName"].as_str().unwrap_or("tool");
    let args = &data["arguments"];
    let detail = ["description", "name", "skill", "path", "pattern", "command"]
        .iter()
        .find_map(|k| args[*k].as_str().filter(|s| !s.is_empty()))
        .unwrap_or("");
    format!("{name}: {}", first_line(detail, 100))
}

pub fn run_turn(cmd: &[String], cwd: &Path, mut progress: impl FnMut(String)) -> AgentResult {
    let mut result = AgentResult::default();
    let mut child = match Command::new(&cmd[0])
        .args(&cmd[1..])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            result.error = format!("cannot start copilot: {e}");
            return result;
        }
    };
    let mut stderr = child.stderr.take().expect("stderr");
    let err_thread = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf);
        buf
    });
    let mut last = String::new();
    for line in BufReader::new(child.stdout.take().expect("stdout"))
        .lines()
        .map_while(Result::ok)
    {
        let Ok(event) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let data = &event["data"];
        match event["type"].as_str().unwrap_or("") {
            "tool.execution_start" => progress(describe_tool(data)),
            "assistant.message" => {
                let content = data["content"].as_str().unwrap_or("");
                if !content.trim().is_empty() && data["parentToolCallId"].is_null() {
                    result.messages += 1;
                    last = content.to_string();
                    progress(first_line(content, 120));
                }
            }
            "session.error" | "error" => {
                result.error = data["message"]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        let raw = data.to_string();
                        raw.chars().take(300).collect()
                    });
            }
            _ => {}
        }
    }
    let status = child.wait();
    let stderr = err_thread.join().unwrap_or_default();
    if result.error.is_empty() && !status.as_ref().map(|s| s.success()).unwrap_or(false) {
        let tail: String = stderr
            .trim()
            .chars()
            .rev()
            .take(500)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        result.error = if tail.is_empty() {
            format!("copilot failed: {status:?}")
        } else {
            tail
        };
    }
    result.text = last;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_denies_mutations_and_names_new_sessions() {
        let first = build_command("p", "sid", false, Path::new("/tmp"), "", "name");
        let later = build_command("p", "sid", true, Path::new("/tmp"), "m", "name");
        assert!(first.contains(&"--session-id=sid".to_string()));
        assert!(first.contains(&"--name=name".to_string()));
        assert!(!later.iter().any(|a| a.starts_with("--name")));
        assert_eq!(later.last().unwrap(), "--model=m");
        for rule in [
            "write",
            "shell(gh pr review)",
            "shell(git push)",
            "shell(git checkout)",
        ] {
            assert!(first.contains(&format!("--deny-tool={rule}")));
        }
    }
}
