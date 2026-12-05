use std::cell::Cell;

use ratatui::{
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    style::Style,
};

use crate::ui::GlobalTheme;
use crate::ui::modal::base::{compute_area, fill_background, render_border};

/// A dialog that offers a list of mutually exclusive actions.
///
/// Used for client-error fallbacks, where each button triggers a different
/// recovery strategy (for example retrying over TCP or trusting a new key).
pub struct ChoiceDialog {
    pub is_open: bool,
    pub title: String,
    pub message: Vec<String>,
    pub options: Vec<String>,
    pub focus: usize,
    pub width: u16,
    pub height: u16,
    last_area: Cell<Option<Rect>>,
    submission: Option<usize>,
    cancelled: bool,
}

impl ChoiceDialog {
    pub fn new() -> Self {
        Self {
            is_open: false,
            title: String::new(),
            message: Vec::new(),
            options: Vec::new(),
            focus: 0,
            width: 60,
            height: 10,
            last_area: Cell::new(None),
            submission: None,
            cancelled: false,
        }
    }

    pub fn open(
        &mut self,
        title: impl Into<String>,
        message: impl IntoIterator<Item = String>,
        options: Vec<String>,
    ) {
        self.title = title.into();
        self.message = message.into_iter().collect();
        self.options = options;
        self.focus = 0;
        self.is_open = true;
        self.submission = None;
        self.cancelled = false;

        let title_w = self.title.chars().count() as u16 + 6;
        let longest = self
            .message
            .iter()
            .map(|line| line.chars().count() as u16)
            .max()
            .unwrap_or(0);

        self.width = longest.max(title_w).max(50).min(74);

        let inner = self.width.saturating_sub(4).max(1) as usize;
        let wrapped = self
            .message
            .iter()
            .map(|line| wrap(line, inner).len())
            .sum::<usize>() as u16;

        self.height = (wrapped + 4).max(8);
    }

    pub fn close(&mut self) {
        self.is_open = false;
    }

    pub fn take_submission(&mut self) -> Option<usize> {
        self.submission.take()
    }

    pub fn take_cancelled(&mut self) -> bool {
        let cancelled = self.cancelled;
        self.cancelled = false;
        cancelled
    }

    pub fn compute_area(&self, screen: Rect) -> Rect {
        compute_area(screen, self.width, self.height)
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        if !self.is_open {
            return false;
        }

        if !self.options.is_empty() {
            match (key.code, key.modifiers) {
                (KeyCode::Esc, _) | (KeyCode::Char('c'), KeyModifiers::CONTROL) => {
                    self.cancelled = true;
                    self.close();
                    return true;
                }
                (KeyCode::Left, _) | (KeyCode::Up, _) => {
                    self.focus = self.focus.saturating_sub(1);
                    return true;
                }
                (KeyCode::Right, _) | (KeyCode::Down, _) | (KeyCode::Tab, _) => {
                    self.focus = (self.focus + 1).min(self.options.len() - 1);
                    return true;
                }
                (KeyCode::Enter, _) => {
                    self.submission = Some(self.focus);
                    self.close();
                    return true;
                }
                _ => return false,
            }
        }

        false
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &GlobalTheme) {
        if area.width < 4 || area.height < 4 {
            return;
        }

        self.last_area.set(Some(area));

        let bg_style = Style::default().bg(theme.modal_bg).fg(theme.modal_fg);
        fill_background(area, buf, bg_style);

        let title = if self.title.is_empty() {
            None
        } else {
            Some((self.title.as_str(), &theme.title))
        };
        render_border(area, buf, &theme.border, title);

        let inner_x = area.x + 2;
        let inner_y = area.y + 1;
        let inner_w = area.width.saturating_sub(4).max(1);

        let mut row = inner_y;

        for line in &self.message {
            for part in wrap(line, inner_w as usize) {
                if row + 2 >= area.bottom() {
                    break;
                }
                buf.set_string(inner_x, row, &part, Style::default().fg(theme.modal_fg));
                row += 1;
            }
        }

        if self.options.is_empty() {
            return;
        }

        let labels: Vec<String> = self
            .options
            .iter()
            .map(|label| theme.button.format.replace("{}", label))
            .collect();

        let total: u16 = labels
            .iter()
            .map(|label| label.chars().count() as u16)
            .sum::<u16>()
            + 4 * labels.len().saturating_sub(1) as u16;

        let btn_y = area.y + area.height.saturating_sub(2);
        let mut btn_x = area.x + area.width.saturating_sub(total) / 2;

        for (index, label) in labels.iter().enumerate() {
            let style = if index == self.focus {
                Style::default()
                    .fg(theme.button.selected_fg)
                    .bg(theme.button.selected_bg)
            } else {
                Style::default().fg(theme.button.fg).bg(theme.button.bg)
            };

            buf.set_string(btn_x, btn_y, label, style);
            btn_x += label.chars().count() as u16 + 4;
        }
    }
}

impl Default for ChoiceDialog {
    fn default() -> Self {
        Self::new()
    }
}

fn wrap(line: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut current = String::new();

    for word in line.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            out.push(std::mem::take(&mut current));
            current.push_str(word);
        }

        while current.chars().count() > width {
            let mut split: String = current.chars().take(width).collect();
            let rest: String = current.chars().skip(width).collect();
            out.push(std::mem::take(&mut split));
            current = rest;
        }
    }

    if !current.is_empty() {
        out.push(current);
    }

    if out.is_empty() {
        out.push(String::new());
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_splits_long_lines() {
        assert_eq!(wrap("aaaa bbbb cccc", 9), vec!["aaaa bbbb", "cccc"]);
    }

    #[test]
    fn wrap_breaks_long_words() {
        assert_eq!(wrap("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
    }
}
