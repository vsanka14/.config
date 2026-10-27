//! A small Markdown renderer for agent replies: headings, code blocks, quotes, rules, `code`, and **bold**.

use crate::theme::{BLUE, COMMENT, CYAN, FG_DARK, GREEN, HIGHLIGHT, LINE, MAGENTA, RED, YELLOW};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

fn inline(text: &str, base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut buf = String::new();
    let (mut code, mut bold) = (false, false);
    let mut chars = text.chars().peekable();
    let style = |code: bool, bold: bool| {
        if code {
            Style::default().fg(YELLOW)
        } else if bold {
            base.add_modifier(Modifier::BOLD)
        } else {
            base
        }
    };
    while let Some(c) = chars.next() {
        let toggle_bold = c == '*' && chars.peek() == Some(&'*') && !code;
        if c == '`' || toggle_bold {
            if !buf.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut buf), style(code, bold)));
            }
            if toggle_bold {
                chars.next();
                bold = !bold;
            } else {
                code = !code;
            }
        } else {
            buf.push(c);
        }
    }
    if !buf.is_empty() {
        spans.push(Span::styled(buf, style(code, bold)));
    }
    spans
}

/// A diff line: `+` green, `-` red, `@` dim, and the marked line (`▶`) bold on a dark background.
/// `raw` cut to `width` columns, with `…` at the end when it is cut.
fn cut(raw: &str, width: usize) -> String {
    if raw.chars().count() > width && width > 1 {
        format!("{}…", raw.chars().take(width - 1).collect::<String>())
    } else {
        raw.to_string()
    }
}

fn diff_line(raw: &str, width: usize) -> Line<'static> {
    let raw = &cut(raw, width);
    let style = match raw.chars().next() {
        Some('+') => Style::default().fg(GREEN),
        Some('-') => Style::default().fg(RED),
        Some('@') => Style::default().fg(COMMENT).add_modifier(Modifier::ITALIC),
        _ => Style::default().fg(FG_DARK),
    };
    match raw.split_once('│') {
        Some((gutter, code)) => {
            let marked = gutter.contains('▶');
            let code_style = if marked {
                style.add_modifier(Modifier::BOLD).bg(HIGHLIGHT)
            } else {
                style
            };
            let gutter_style = if marked {
                Style::default().fg(YELLOW).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(COMMENT)
            };
            Line::from(vec![
                Span::styled(gutter.to_string(), gutter_style),
                Span::styled(format!("│{code}"), code_style),
            ])
        }
        None => Line::styled(raw.to_string(), style),
    }
}

pub fn render(text: &str) -> Vec<Line<'static>> {
    render_marked(text, usize::MAX).0
}

/// The lines, and the index of each line that starts a section: a heading, a rule, a diff, or a line that starts
/// with bold text (for example `**Impact:**`). Code and diff lines longer than `width` are cut, so diagrams and
/// gutters do not wrap.
pub fn render_marked(text: &str, width: usize) -> (Vec<Line<'static>>, Vec<usize>) {
    let mut lines = Vec::new();
    let mut marks: Vec<usize> = Vec::new();
    let mut mark = |at: usize| {
        if marks.last() != Some(&at) {
            marks.push(at);
        }
    };
    let (mut in_code, mut in_diff) = (false, false);
    let dim = Style::default().fg(COMMENT);
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            in_diff = in_code && trimmed == "```diff";
            if in_diff {
                mark(lines.len());
            }
        } else if in_diff {
            lines.push(diff_line(raw, width));
        } else if in_code {
            lines.push(Line::from(vec![
                Span::styled("▏ ", dim),
                Span::styled(cut(raw, width.saturating_sub(2)), Style::default().fg(CYAN)),
            ]));
        } else if let Some(level) = trimmed
            .strip_prefix('#')
            .map(|_| trimmed.chars().take_while(|c| *c == '#').count())
        {
            mark(lines.len());
            let title = trimmed[level..].trim().to_string();
            let color = if level <= 2 { MAGENTA } else { BLUE };
            lines.push(Line::from(inline(
                &title,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )));
        } else if trimmed == "---" || trimmed == "***" {
            mark(lines.len());
            lines.push(Line::styled("─".repeat(40), Style::default().fg(LINE)));
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            lines.push(Line::from(inline(
                &format!("▎{quote}"),
                dim.add_modifier(Modifier::ITALIC),
            )));
        } else if trimmed.starts_with('<') && trimmed.ends_with('>') {
            lines.push(Line::styled(raw.to_string(), dim));
        } else {
            if trimmed.starts_with("**") {
                mark(lines.len());
            }
            lines.push(Line::from(inline(raw, Style::default())));
        }
    }
    (lines, marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_inline_and_blocks() {
        let lines = render("## Title\nuse `x` and **y**\n```js\nlet a\n```");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2].spans[1].content, "let a");
        assert_eq!(lines[0].spans[0].content, "Title");
        let spans: Vec<_> = lines[1]
            .spans
            .iter()
            .map(|s| s.content.to_string())
            .collect();
        assert_eq!(spans, vec!["use ", "x", " and ", "y"]);
    }

    #[test]
    fn marks_sections() {
        let (_, marks) = render_marked(
            "## T\ntext\n```diff\n+ 1▶│ a\n```\n---\n**Impact:** x\nplain **b**",
            80,
        );
        assert_eq!(marks, vec![0, 2, 3, 4]);
    }

    #[test]
    fn diff_blocks_hide_fences() {
        let lines = render("```diff\n+  120▶│ a\n-  119 │ b\n```\nafter");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].spans[0].content, "+  120▶");
    }

    #[test]
    fn long_code_lines_are_cut() {
        let (lines, _) = render_marked("```text\n┌──────────────┐\n```", 8);
        assert_eq!(lines[0].width(), 8);
    }

    #[test]
    fn long_diff_lines_are_cut() {
        let (lines, _) = render_marked("```diff\n+  1 │ abcdefghij\n```", 10);
        assert_eq!(lines[0].width(), 10);
    }
}
