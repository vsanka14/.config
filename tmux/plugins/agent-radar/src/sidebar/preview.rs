use crate::Tmux;
use ansi_to_tui::IntoText;
use ratatui::text::{Line, Text};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// Fast j/k movement sends many requests; only the last one in this window is captured.
const SETTLE: Duration = Duration::from_millis(40);

/// Captures panes on a background thread, so keys never wait for tmux.
pub struct Previewer {
    requests: mpsc::Sender<String>,
    results: mpsc::Receiver<(String, Vec<Line<'static>>)>,
}

impl Previewer {
    pub fn spawn(tmux: Tmux) -> Self {
        let (requests, wanted) = mpsc::channel::<String>();
        let (send, results) = mpsc::channel();
        std::thread::spawn(move || loop {
            let Ok(mut pane) = wanted.recv() else {
                return;
            };
            loop {
                match wanted.recv_timeout(SETTLE) {
                    Ok(newer) => pane = newer,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            let raw = tmux
                .output(&["capture-pane", "-e", "-p", "-t", &pane])
                .unwrap_or_default();
            if send.send((pane, lines(&raw))).is_err() {
                return;
            }
        });
        Self { requests, results }
    }

    pub fn request(&self, pane: &str) {
        let _ = self.requests.send(pane.to_owned());
    }

    /// The newest capture since the last call: the pane and its lines.
    pub fn latest(&self) -> Option<(String, Vec<Line<'static>>)> {
        self.results.try_iter().last()
    }
}

/// The captured screen as styled lines, without the empty lines at the bottom.
pub fn lines(raw: &str) -> Vec<Line<'static>> {
    let text = sanitize(raw, true)
        .into_text()
        .unwrap_or_else(|_| Text::raw(sanitize(raw, false)));
    let mut lines = text.lines;
    while lines
        .last()
        .is_some_and(|line| line.spans.iter().all(|span| span.content.trim().is_empty()))
    {
        lines.pop();
    }
    lines
}

/// Keeps printable text and, when `colour` is set, SGR colour sequences. Every other escape sequence and control
/// character is dropped, so pane content can never move the cursor or change the terminal.
pub fn sanitize(raw: &str, colour: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\x1b' => match chars.next() {
                Some('[') => {
                    let mut body = String::new();
                    let mut last = None;
                    for next in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&next) {
                            last = Some(next);
                            break;
                        }
                        body.push(next);
                    }
                    let sgr = last == Some('m')
                        && body
                            .chars()
                            .all(|c| c.is_ascii_digit() || c == ';' || c == ':');
                    if colour && sgr {
                        out.push_str("\x1b[");
                        out.push_str(&body);
                        out.push('m');
                    }
                }
                // OSC, DCS, APC, PM, and SOS strings end with BEL or ST.
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    while let Some(next) = chars.next() {
                        if next == '\x07' {
                            break;
                        }
                        if next == '\x1b' {
                            if chars.peek() == Some(&'\\') {
                                chars.next();
                            }
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\n' => out.push('\n'),
            '\t' => out.push(' '),
            character if character.is_control() => {}
            character => out.push(character),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;

    #[test]
    fn keeps_colours_and_drops_every_other_escape() {
        let raw = "\x1b[31mred\x1b[0m \x1b]0;title\x07\x1b[2J\x1b[H\x1bcok\r\x07\u{9b}\n";
        assert_eq!(sanitize(raw, true), "\x1b[31mred\x1b[0m ok\n");
        assert_eq!(sanitize(raw, false), "red ok\n");
        assert_eq!(
            sanitize("a\x1bP1;2|data\x1b\\b\x1b_apc\x1b\\c", true),
            "abc"
        );
    }

    #[test]
    fn styles_the_lines_and_drops_the_empty_bottom() {
        let lines = lines("\x1b[31mred\x1b[0m plain\nsecond\n\n   \n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].spans[0].content, "red");
        assert_eq!(lines[0].spans[0].style.fg, Some(Color::Red));
        assert_eq!(lines[1].to_string(), "second");
    }
}
