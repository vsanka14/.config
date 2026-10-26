//! A small Markdown renderer for agent replies: headings, code blocks, quotes, rules, `code`, and **bold**.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

fn inline(text: &str, base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut buf = String::new();
    let (mut code, mut bold) = (false, false);
    let mut chars = text.chars().peekable();
    let style = |code: bool, bold: bool| {
        if code {
            Style::default().fg(Color::Yellow)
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
fn diff_line(raw: &str) -> Line<'static> {
    let style = match raw.chars().next() {
        Some('+') => Style::default().fg(Color::Green),
        Some('-') => Style::default().fg(Color::Red),
        Some('@') => Style::default().fg(Color::DarkGray).add_modifier(Modifier::ITALIC),
        _ => Style::default().fg(Color::Gray),
    };
    match raw.split_once('│') {
        Some((gutter, code)) => {
            let marked = gutter.contains('▶');
            let code_style = if marked { style.add_modifier(Modifier::BOLD).bg(Color::Indexed(236)) } else { style };
            let gutter_style = if marked { Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD) } else { Style::default().fg(Color::DarkGray) };
            Line::from(vec![Span::styled(gutter.to_string(), gutter_style), Span::styled(format!("│{code}"), code_style)])
        }
        None => Line::styled(raw.to_string(), style),
    }
}

pub fn render(text: &str) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let (mut in_code, mut in_diff) = (false, false);
    let dim = Style::default().fg(Color::DarkGray);
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            let was_diff = in_diff;
            in_code = !in_code;
            in_diff = in_code && trimmed == "```diff";
            if !in_diff && !was_diff {
                lines.push(Line::styled(raw.to_string(), dim));
            }
        } else if in_diff {
            lines.push(diff_line(raw));
        } else if in_code {
            lines.push(Line::styled(raw.to_string(), Style::default().fg(Color::Cyan)));
        } else if let Some(level) = trimmed.strip_prefix('#').map(|_| trimmed.chars().take_while(|c| *c == '#').count())
        {
            let title = trimmed[level..].trim().to_string();
            let color = if level <= 2 { Color::Magenta } else { Color::Blue };
            lines.push(Line::from(inline(&title, Style::default().fg(color).add_modifier(Modifier::BOLD))));
        } else if trimmed == "---" || trimmed == "***" {
            lines.push(Line::styled("─".repeat(40), dim));
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            lines.push(Line::from(inline(&format!("▎{quote}"), dim.add_modifier(Modifier::ITALIC))));
        } else if trimmed.starts_with('<') && trimmed.ends_with('>') {
            lines.push(Line::styled(raw.to_string(), dim));
        } else {
            lines.push(Line::from(inline(raw, Style::default())));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_inline_and_blocks() {
        let lines = render("## Title\nuse `x` and **y**\n```js\nlet a\n```");
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0].spans[0].content, "Title");
        let spans: Vec<_> = lines[1].spans.iter().map(|s| s.content.to_string()).collect();
        assert_eq!(spans, vec!["use ", "x", " and ", "y"]);
    }

    #[test]
    fn diff_blocks_hide_fences() {
        let lines = render("```diff\n+  120▶│ a\n-  119 │ b\n```\nafter");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].spans[0].content, "+  120▶");
    }
}
