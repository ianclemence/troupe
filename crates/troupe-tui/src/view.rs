//! A pure function from state to a ratatui frame.

use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};
use ratatui::Frame;

use crate::state::{State, View};

const ACCENT: Color = Color::Rgb(250, 204, 21);
const DIM: Color = Color::Rgb(161, 161, 170);
const BORDER: Color = Color::Rgb(63, 63, 70);

pub fn render(frame: &mut Frame, state: &State) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(4), Constraint::Length(3)])
        .split(area);

    // Header: tabs.
    let mut header = vec![Span::styled(" troupe ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))];
    for v in View::ALL {
        let on = v == state.view;
        header.push(Span::raw(" "));
        header.push(Span::styled(
            v.title(),
            if on { Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD) } else { Style::default().fg(DIM) },
        ));
    }
    header.push(Span::styled("  [tab] next", Style::default().fg(DIM)));
    frame.render_widget(
        Paragraph::new(Line::from(header)).block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(BORDER))),
        chunks[0],
    );

    // Body: list or home.
    let body = chunks[1];
    if state.view == View::Home {
        let lines = vec![
            Line::from(Span::styled("troupe", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))),
            Line::from(""),
            Line::from("AI UGC studio — personas, reels, skills, rendering, publishing."),
            Line::from(""),
            Line::from("  p  Personas"),
            Line::from("  r  Reels"),
            Line::from("  s  Skills"),
            Line::from("  a  Approvals"),
            Line::from("  l  Ledger"),
            Line::from(""),
            Line::from(Span::styled(
                format!("  pending approvals: {}   ledger: ${:.2} / ${:.2}", state.pending.len(), state.ledger_total, state.ledger_cap),
                Style::default().fg(DIM),
            )),
        ];
        frame.render_widget(Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title("Home")), body);
    } else {
        let items: Vec<ListItem> = if state.rows.is_empty() {
            vec![ListItem::new(Line::from(Span::styled("  (nothing here yet)", Style::default().fg(DIM))))]
        } else {
            state
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let style = if i == state.cursor { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default() };
                    ListItem::new(Line::from(vec![
                        Span::styled(format!(" {:<22}", r.title), style),
                        Span::styled(format!(" {}", r.subtitle), if i == state.cursor { style } else { Style::default().fg(DIM) }),
                    ]))
                })
                .collect()
        };
        let list = List::new(items).block(
            Block::default().borders(Borders::ALL).title(format!(" {} — {} ", state.view.title(), state.rows.len())),
        );
        frame.render_widget(list, body);
    }

    // Footer.
    let footer = if let Some((cap, plan, _)) = &state.confirm {
        format!(" Approve `{cap}`? {plan}   [y] yes  [n] no")
    } else {
        format!(" {}   ↑/↓ select  tab view  y approve  n decline  q quit", state.status)
    };
    frame.render_widget(
        Paragraph::new(footer).block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(BORDER))),
        chunks[2],
    );

    // A modal confirmation on top when there is one.
    if state.confirm.is_some() {
        let popup = Rect {
            x: area.x + area.width.saturating_sub(2) / 4,
            y: area.y + area.height.saturating_sub(2) / 3,
            width: area.width / 2,
            height: 3,
        };
        let msg = format!(" Approve `{}`?  [y] yes  [n] no ", state.confirm.as_ref().unwrap().0);
        frame.render_widget(
            Paragraph::new(msg)
                .style(Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD))
                .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(ACCENT))),
            popup,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn the_dashboard_draws_all_views_without_panicking() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        for v in View::ALL {
            let state = State { view: v, ..State::default() };
            terminal.draw(|f| render(f, &state)).unwrap();
        }
    }

    #[test]
    fn a_row_appears_in_the_list() {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let state = State {
            view: View::Personas,
            rows: vec![crate::state::RowItem { id: "maya".into(), title: "Maya".into(), subtitle: "@maya.makes · active".into() }],
            ..State::default()
        };
        terminal.draw(|f| render(f, &state)).unwrap();
        let buf = terminal.backend().buffer();
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("Maya"), "the persona row must be drawn");
    }
}
