mod agent;
mod app;
mod config;
mod gh;
mod md;
mod prompts;
mod store;
mod ui;
mod worktree;

use app::App;
use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind};
use ratatui::crossterm::execute;
use ratatui::DefaultTerminal;
use std::io::{self, stdout, Write};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = config::Config::load()?;
    let store = store::Store::load(cfg.state_dir.clone())?;
    let (tx, rx) = mpsc::channel();
    let mut app = App::new(cfg, store, tx);
    let mut terminal = ratatui::init();
    execute!(stdout(), EnableBracketedPaste)?;
    let result = run(&mut terminal, &mut app, &rx);
    let _ = execute!(stdout(), DisableBracketedPaste);
    ratatui::restore();
    Ok(result?)
}

fn run(terminal: &mut DefaultTerminal, app: &mut App, rx: &Receiver<app::Msg>) -> io::Result<()> {
    loop {
        app.clamp();
        terminal.draw(|f| ui::draw(f, app))?;
        if app.bell {
            app.bell = false;
            print!("\x07");
            stdout().flush()?;
        }
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(k) if k.kind == KeyEventKind::Press => app.on_key(k),
                Event::Paste(text) => app.on_paste(&text),
                _ => {}
            }
        }
        while let Ok(msg) = rx.try_recv() {
            app.on_msg(msg);
        }
        app.tick();
        if let Some(job) = app.editor.take() {
            let initial = app.editor_text(&job);
            if let Some(text) = edit(terminal, &app.cfg.editor(), &initial)? {
                app.editor_done(job, text);
            }
        }
        if app.quit {
            return Ok(());
        }
    }
}

/// Suspend the TUI, edit `initial` in the editor, and return the new text (None when the editor fails).
fn edit(terminal: &mut DefaultTerminal, editor: &str, initial: &str) -> io::Result<Option<String>> {
    let path = std::env::temp_dir().join(format!("review-deck-{}.md", uuid::Uuid::new_v4()));
    std::fs::write(&path, initial)?;
    let _ = execute!(stdout(), DisableBracketedPaste);
    ratatui::restore();
    let mut parts = editor.split_whitespace();
    let status = Command::new(parts.next().unwrap_or("nvim")).args(parts).arg(&path).status();
    *terminal = ratatui::init();
    execute!(stdout(), EnableBracketedPaste)?;
    terminal.clear()?;
    let text = std::fs::read_to_string(&path).ok();
    let _ = std::fs::remove_file(&path);
    Ok(if status.is_ok_and(|s| s.success()) { text } else { None })
}
