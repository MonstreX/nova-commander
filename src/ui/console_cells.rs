//! The screen's cells as the console writes them: a cell of a letter with combining marks ("и" +
//! U+0306) took a cell for each of its characters in Windows' console and shifted the rest of its row
//! (the owner's friend 2026-12-08: a file named "ВнешнийОтчет1.erf" broke the panels' frames on its
//! row until they were drawn anew); such a cell gets the letter composed ("й"), or its first character
//! where none composes it (`platform::console_cell`). FAR writes each character to a cell of its own
//! and shows the mark apart; the letter composed reads better.

use ratatui::buffer::Buffer;

use crate::platform;

/// Every cell of `buffer` made one the console writes in one cell.
pub fn console_cells(buffer: &mut Buffer) {
    for cell in &mut buffer.content {
        if let Some(symbol) = platform::console_cell(cell.symbol()) {
            cell.set_symbol(&symbol);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    use crate::platform;

    #[test]
    fn a_letter_with_its_mark_is_written_as_the_system_writes_one_cell() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 8, 1));
        buffer.set_string(0, 0, "\u{438}\u{438}\u{306}q\u{301}x", Style::new());
        let before: Vec<String> = (buffer.content.iter())
            .map(|cell| cell.symbol().to_string())
            .collect();
        assert_eq!(
            before[1], "\u{438}\u{306}",
            "one cell, the letter and its mark"
        );
        super::console_cells(&mut buffer);
        for (cell, was) in buffer.content.iter().zip(&before) {
            let wanted = platform::console_cell(was).unwrap_or_else(|| was.clone());
            assert_eq!(cell.symbol(), wanted);
        }
        assert_eq!(buffer.content[0].symbol(), "\u{438}", "a plain letter kept");
        assert_eq!(buffer.content[3].symbol(), "x");
    }
}
