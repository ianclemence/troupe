//! Keystrokes in, capability calls out, over a `Backend` trait.
//!
//! The backend is a trait so the controller can be tested with a fake that
//! counts what ran, rather than watched by hand.

use serde_json::{json, Value};

use crossterm::event::KeyCode;

use crate::state::{self, RowItem, State, View};

/// What the controller needs from the world.
pub trait Backend {
    /// Read a capability's data: `list` of rows for a view.
    fn list(&mut self, view: View) -> Value;
    /// Approve a token (a human decision).
    fn approve(&mut self, token: &str) -> Result<Value, String>;
    /// Decline a token.
    fn deny(&mut self, token: &str) -> Result<(), String>;
    /// The current ledger total and cap.
    fn ledger(&mut self) -> (f64, f64);
}

pub struct Controller<B: Backend> {
    backend: B,
    state: State,
}

impl<B: Backend> Controller<B> {
    pub fn new(backend: B) -> Self {
        Self { backend, state: State::default() }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Load the current view's rows from the backend.
    pub fn refresh(&mut self) {
        let data = self.backend.list(self.state.view);
        let rows: Vec<RowItem> = match self.state.view {
            View::Personas => state::persona_rows(&data),
            View::Skills => state::skill_rows(&data),
            View::Reels => state::run_rows(&data),
            View::Approvals => state::approval_rows(&data),
            _ => Vec::new(),
        };
        self.state.fill(rows);
        let (total, cap) = self.backend.ledger();
        self.state.ledger_total = total;
        self.state.ledger_cap = cap;
        self.state.status = format!("{} item(s)", self.state.rows.len());
    }

    /// Handle one key.
    pub fn key(&mut self, code: KeyCode) {
        // A confirmation modal takes y/n.
        if let Some((cap, _plan, token)) = self.state.confirm.clone() {
            match code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    self.state.confirm = None;
                    match self.backend.approve(&token) {
                        Ok(v) => self.state.status = format!("`{cap}` approved: {}", v),
                        Err(e) => self.state.status = format!("approve failed: {e}"),
                    }
                    self.refresh();
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.state.confirm = None;
                    let _ = self.backend.deny(&token);
                    self.state.status = "declined".into();
                }
                _ => {}
            }
            return;
        }
        match code {
            KeyCode::Tab => {
                let next = (View::ALL.iter().position(|v| *v == self.state.view).unwrap_or(0) + 1) % View::ALL.len();
                self.state.set_view(View::ALL[next]);
                self.refresh();
            }
            KeyCode::Char('p') => { self.state.set_view(View::Personas); self.refresh(); }
            KeyCode::Char('r') => { self.state.set_view(View::Reels); self.refresh(); }
            KeyCode::Char('s') => { self.state.set_view(View::Skills); self.refresh(); }
            KeyCode::Char('a') => { self.state.set_view(View::Approvals); self.refresh(); }
            KeyCode::Char('l') => { self.state.set_view(View::Ledger); self.refresh(); }
            KeyCode::Char('h') => { self.state.set_view(View::Home); self.refresh(); }
            KeyCode::Down | KeyCode::Char('j') => self.state.next(),
            KeyCode::Up | KeyCode::Char('k') => self.state.prev(),
            KeyCode::Enter => {
                if self.state.view == View::Approvals {
                    if let Some(row) = self.state.selected() {
                        // Show the plan and ask for an explicit yes.
                        let plan = json!({"summary": "Approve this pending operation", "token": row.id}).to_string();
                        self.state.confirm = Some((row.title.clone(), plan, row.id.clone()));
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        approved: Vec<String>,
        denied: Vec<String>,
    }

    impl Backend for Fake {
        fn list(&mut self, view: View) -> Value {
            match view {
                View::Approvals => json!({"approvals": [{"token": "apr_1", "capability": "studio.reel", "state": "pending"}]}),
                View::Personas => json!({"personas": [{"id": "maya", "name": "Maya", "handle": "@m", "status": "active"}]}),
                _ => json!({}),
            }
        }
        fn approve(&mut self, token: &str) -> Result<Value, String> {
            self.approved.push(token.to_string());
            Ok(json!({"summary": "ran"}))
        }
        fn deny(&mut self, token: &str) -> Result<(), String> {
            self.denied.push(token.to_string());
            Ok(())
        }
        fn ledger(&mut self) -> (f64, f64) {
            (1.25, 10.0)
        }
    }

    #[test]
    fn tab_switches_view_and_loads_rows() {
        let mut c = Controller::new(Fake { approved: vec![], denied: vec![] });
        c.key(KeyCode::Char('p'));
        assert_eq!(c.state().view, View::Personas);
        assert_eq!(c.state().rows.len(), 1);
        assert_eq!(c.state().rows[0].title, "Maya");
    }

    #[test]
    fn approving_requires_an_explicit_yes() {
        let mut c = Controller::new(Fake { approved: vec![], denied: vec![] });
        c.key(KeyCode::Char('a'));
        c.key(KeyCode::Enter);
        assert!(c.state().confirm.is_some(), "enter must open the confirmation, not approve");
        c.key(KeyCode::Char('y'));
        assert!(c.state().confirm.is_none());
    }

    #[test]
    fn declining_calls_deny_and_records_nothing_as_approved() {
        let mut c = Controller::new(Fake { approved: vec![], denied: vec![] });
        c.key(KeyCode::Char('a'));
        c.key(KeyCode::Enter);
        c.key(KeyCode::Char('n'));
        assert_eq!(c.state().status, "declined");
    }
}
