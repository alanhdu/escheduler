use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use eyre::Context;
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, KeyCode},
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Style, Stylize},
    widgets::{Block, Borders, Cell, Row, Table},
};

use crate::config::{Config, ExerciseIndex, SessionKind};
use crate::db::{Database, Record, normalize};

pub(crate) struct Exercise<'id> {
    pub(crate) idx: ExerciseIndex<'id>,
    pub(crate) previous: Option<u16>,
    pub(crate) best: u16,
}

pub(crate) struct App<'a, 'id> {
    pub(crate) config: &'a Config<'id>,
    pub(crate) db: Database,
    pub(crate) input_buffer: String,
    pub(crate) queue: VecDeque<Exercise<'id>>,
    pub(crate) start: Instant,
    pub(crate) session: SessionKind,
}

impl<'a, 'id> App<'a, 'id> {
    pub(crate) fn run(
        &mut self,
        terminal: &mut DefaultTerminal,
    ) -> eyre::Result<bool> {
        loop {
            terminal.draw(|f| self.render(f))?;
            let next = 1000 - self.start.elapsed().subsec_millis();

            if !(event::poll(Duration::from_millis(next.into()))?) {
                continue;
            }
            while event::poll(Duration::ZERO)?
                && let event::Event::Key(key) = event::read()?
            {
                if !key.is_press() {
                    continue;
                }
                match key.code {
                    KeyCode::Backspace => {
                        self.input_buffer.pop();
                    }
                    KeyCode::Enter => {
                        if self.input_buffer.is_empty() {
                            continue;
                        }
                        let Some(exercise) = self.queue.pop_front() else {
                            return Ok(true);
                        };
                        let reps = self.input_buffer.parse()?;
                        let record = Record {
                            name: self.config.get_name(exercise.idx),
                            weight: self.config.get_weight(exercise.idx),
                            reps,
                        };
                        self.db.write(&record).wrap_err_with(|| {
                            format!("Could not insert {:?}", record)
                        })?;
                        for next in &mut self.queue {
                            if self.config.get_weight(next.idx) == record.weight
                                && normalize(self.config.get_name(next.idx))
                                    == normalize(record.name)
                            {
                                next.previous = Some(reps);
                                next.best = next.best.max(reps);
                            }
                        }
                        self.input_buffer.clear();
                        if self.queue.is_empty() {
                            return Ok(true);
                        }
                    }
                    KeyCode::Char('q') | KeyCode::Esc => {
                        return Ok(self.start.elapsed() >= self.config.duration);
                    }
                    KeyCode::Char(c) if c.is_ascii_digit() => {
                        self.input_buffer.push(c);
                    }
                    _ => {}
                }
            }
        }
    }

    pub(crate) fn render(&self, frame: &mut Frame) {
        let panels = Layout::default()
            .direction(Direction::Horizontal)
            .spacing(2)
            .constraints([Constraint::Min(25), Constraint::Percentage(80)])
            .split(frame.area());

        // 1. Information Display
        let remaining =
            self.config.duration.saturating_sub(self.start.elapsed()).as_secs();
        let rows = [
            Row::new([
                Cell::from("Time Remaining").bold(),
                Cell::from(format!(
                    "{:02}:{:02}",
                    remaining / 60,
                    remaining % 60
                )),
            ])
            .red(),
            Row::new([
                Cell::from("Target").bold(),
                Cell::from(match self.session {
                    SessionKind::Heavy => "Heavy (3-6)",
                    SessionKind::Light => "Light (7-10)",
                }),
            ]),
        ];
        let block = Block::default()
            .title_alignment(Alignment::Center)
            .borders(Borders::ALL);
        frame.render_widget(
            Table::new(rows, [Constraint::Length(15), Constraint::Fill(1)])
                .block(block.clone().title("Status")),
            panels[0],
        );

        // 2. Main Area
        let rows = self.queue.iter().enumerate().map(|(i, exercise)| {
            let name = Cell::new(self.config.get_name(exercise.idx).replace(
                "{}",
                &self.config.get_weight(exercise.idx).to_string(),
            ));

            let previous =
                exercise.previous.map(|n| n.to_string()).unwrap_or_default();
            let best = Cell::new(exercise.best.to_string());
            let count = if i == 0 {
                Cell::new(&*self.input_buffer).style(Style::new().reversed())
            } else {
                Cell::new("")
            };
            let row = Row::new([name, Cell::new(previous), best, count]);
            if i == 0 {
                row.style(Style::new().underlined().italic())
            } else {
                row
            }
        });

        let table = Table::new(
            rows,
            [
                Constraint::Length(35),
                Constraint::Length(8),
                Constraint::Length(5),
                Constraint::Length(10),
            ],
        )
        .column_spacing(1)
        .header(
            Row::new(["Exercise", "Previous", "Best", "Count"])
                .style(Style::new().bold()),
        );
        frame.render_widget(table, panels[1]);
    }
}
