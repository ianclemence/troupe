//! Plain state for the dashboard: no terminal types here.

use serde_json::Value;

/// Which screen is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Home,
    Personas,
    Reels,
    Skills,
    Approvals,
    Ledger,
}

impl View {
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Personas => "Personas",
            Self::Reels => "Reels",
            Self::Skills => "Skills",
            Self::Approvals => "Approvals",
            Self::Ledger => "Ledger",
        }
    }
    pub const ALL: [View; 6] = [View::Home, View::Personas, View::Reels, View::Skills, View::Approvals, View::Ledger];
}

/// A row for the current list screen.
#[derive(Debug, Clone)]
pub struct RowItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
}

/// The whole dashboard state.
#[derive(Debug, Clone)]
pub struct State {
    pub view: View,
    pub cursor: usize,
    pub rows: Vec<RowItem>,
    pub status: String,
    pub pending: Vec<RowItem>,
    pub ledger_total: f64,
    pub ledger_cap: f64,
    /// A confirmation prompt: the capability id and its plan summary.
    pub confirm: Option<(String, String, String)>,
    pub input: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            view: View::Home,
            cursor: 0,
            rows: Vec::new(),
            status: String::new(),
            pending: Vec::new(),
            ledger_total: 0.0,
            ledger_cap: 10.0,
            confirm: None,
            input: String::new(),
        }
    }
}

impl State {
    pub fn set_view(&mut self, view: View) {
        self.view = view;
        self.cursor = 0;
    }

    pub fn next(&mut self) {
        if !self.rows.is_empty() {
            self.cursor = (self.cursor + 1) % self.rows.len();
        }
    }

    pub fn prev(&mut self) {
        if !self.rows.is_empty() {
            self.cursor = (self.cursor + self.rows.len() - 1) % self.rows.len();
        }
    }

    pub fn selected(&self) -> Option<&RowItem> {
        self.rows.get(self.cursor)
    }

    /// Fill the list for the current view from capability data.
    pub fn fill(&mut self, rows: Vec<RowItem>) {
        self.rows = rows;
        if self.cursor >= self.rows.len() {
            self.cursor = 0;
        }
    }
}

/// Parse a `persona.list` outcome into rows.
pub fn persona_rows(data: &Value) -> Vec<RowItem> {
    data.get("personas")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|p| RowItem {
                    id: p.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                    title: p.get("name").and_then(Value::as_str).unwrap_or("?").to_string(),
                    subtitle: format!(
                        "{} · {}",
                        p.get("handle").and_then(Value::as_str).unwrap_or(""),
                        p.get("status").and_then(Value::as_str).unwrap_or("")
                    ),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parse a `skills.list` outcome into rows.
pub fn skill_rows(data: &Value) -> Vec<RowItem> {
    data.get("skills")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|s| RowItem {
                    id: s.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    title: s.get("name").and_then(Value::as_str).unwrap_or("?").to_string(),
                    subtitle: s.get("description").and_then(Value::as_str).unwrap_or("").chars().take(80).collect(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parse a `runs` list into rows.
pub fn run_rows(data: &Value) -> Vec<RowItem> {
    data.get("runs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|r| RowItem {
                    id: r.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                    title: r.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
                    subtitle: format!(
                        "{} · ${:.2} · {}",
                        r.get("state").and_then(Value::as_str).unwrap_or(""),
                        r.get("cost_usd").and_then(Value::as_f64).unwrap_or(0.0),
                        r.get("goal").and_then(Value::as_str).unwrap_or("")
                    ),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parse an approvals list into rows.
pub fn approval_rows(data: &Value) -> Vec<RowItem> {
    data.get("approvals")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| RowItem {
                    id: x.get("token").and_then(Value::as_str).unwrap_or("").to_string(),
                    title: x.get("capability").and_then(Value::as_str).unwrap_or("").to_string(),
                    subtitle: format!(
                        "{} · {}",
                        x.get("state").and_then(Value::as_str).unwrap_or(""),
                        x.get("token").and_then(Value::as_str).unwrap_or("")
                    ),
                })
                .collect()
        })
        .unwrap_or_default()
}
