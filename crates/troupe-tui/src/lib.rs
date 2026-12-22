//! The troupe terminal dashboard.
//!
//! The dashboard is a fourth view of the same registry: every panel is filled
//! by dispatching a capability, and every action is a capability call. It is
//! split so the behaviour that matters is testable: `state` is plain data,
//! `view` is a pure function from state to a frame, and only `run` owns a
//! terminal.

pub mod controller;
pub mod state;
pub mod view;

pub use controller::{Backend, Controller};
pub use state::State;

use std::io;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

/// Own the terminal and run the dashboard until the user quits.
pub fn run<B: Backend>(mut backend: B) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;

    let mut controller = Controller::new(backend);
    controller.refresh();

    let result = loop {
        terminal.draw(|f| view::render(f, controller.state()))?;
        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') if controller.state().confirm.is_none() => break Ok(()),
                        KeyCode::Char('c') if key.modifiers.contains(crossterm::event::KeyModifiers::CONTROL) => break Ok(()),
                        code => {
                            controller.key(code);
                        }
                    }
                }
            }
        }
    };

    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;
    result
}

pub use crossterm::event::KeyCode as Key;
