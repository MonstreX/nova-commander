//! What the screen shows of a pseudo terminal: its rows and where its cursor stands among them.

/// The terminal's screen and the rows of it to show.
pub struct ShellView<'a> {
    pub screen: &'a vt100::Screen,
    /// Screen rows to show, top to bottom.
    pub rows: Vec<u16>,
}

impl ShellView<'_> {
    /// The cursor as (place in `rows`, column); `None` while its row is hidden.
    pub fn cursor(&self) -> Option<(u16, u16)> {
        let (row, col) = self.screen.cursor_position();
        let index = self.rows.iter().position(|&shown| shown == row)?;
        Some((u16::try_from(index).ok()?, col))
    }
}
