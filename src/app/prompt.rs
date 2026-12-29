//! The command line's prompt as FAR makes it (`CommandLine::GetPrompt`, `DrawPrompt`): cmd's format
//! (`$p$g`), its folders cut when it takes more than its share of the line. On Linux far2l's: its own
//! codes, the whole prompt cut on the left. Colours in the format are not taken (ADR-0008).

use std::time::SystemTime;

use super::App;
use super::text_cut::{cells, truncate_left, truncate_path};
use crate::lang::msg;
use crate::platform::process::{PROMPT_AS_FAR2L, PROMPT_FORMAT, prompt_path};
use crate::platform::{self, locale};

/// Percent of the line the prompt takes at most, unless its format says another with `$#` (FAR's
/// `DEFAULT_CMDLINE_WIDTH`, and the bounds its `SetPromptSize` keeps).
const SHARE: usize = 50;
const SHARES: std::ops::RangeInclusive<usize> = 5..=95;

/// What a prompt says besides its format.
struct Facts<'a> {
    /// The command line's folder, whole.
    folder: &'a str,
    /// The folders `pushd` remembers.
    pushed: usize,
    now: SystemTime,
    /// Asked only when the format has a code for them.
    administrator: &'a dyn Fn() -> bool,
    share: &'a dyn Fn(&str) -> Option<String>,
}

/// A piece of the prompt; a folder's is cut when the prompt is too long (FAR's `Collapsible`).
#[derive(Debug, PartialEq, Eq)]
struct Piece {
    text: String,
    is_cut: bool,
}

struct Prompt {
    pieces: Vec<Piece>,
    share: usize,
}

impl Prompt {
    fn put(&mut self, text: &str) {
        match self.pieces.last_mut() {
            Some(piece) if !piece.is_cut => piece.text.push_str(text),
            _ => self.pieces.push(Piece {
                text: text.to_string(),
                is_cut: false,
            }),
        }
    }

    fn put_folder(&mut self, text: String) {
        self.pieces.push(Piece { text, is_cut: true });
    }

    /// `$H`: the character before goes.
    fn erase(&mut self) {
        let before = self.pieces.iter_mut().rev();
        if let Some(piece) = before.into_iter().find(|piece| !piece.text.is_empty()) {
            piece.text.pop();
        }
    }

    /// The prompt on a line of `columns`.
    fn fitted(self, columns: usize) -> String {
        let most = self.share * columns / 100;
        let whole: String = self
            .pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect();
        if cells(&whole) <= most {
            return whole;
        }
        if PROMPT_AS_FAR2L {
            return truncate_left(&whole, most);
        }
        let (cut, fixed): (Vec<_>, Vec<_>) = self.pieces.iter().partition(|piece| piece.is_cut);
        let fixed: usize = fixed.iter().map(|piece| cells(&piece.text)).sum();
        let room = most.saturating_sub(fixed) / cut.len().max(1);
        let mut shown = String::new();
        for piece in &self.pieces {
            let left = most.saturating_sub(cells(&shown));
            let width = if piece.is_cut { room.min(left) } else { left };
            shown.push_str(&truncate_path(&piece.text, width));
        }
        shown
    }
}

/// The codes that are one character (cmd's).
fn sign(code: char) -> Option<&'static str> {
    Some(match code {
        'A' => "&",
        'B' => "|",
        'C' => "(",
        'F' => ")",
        'G' => ">",
        'L' => "<",
        'Q' => "=",
        'S' => " ",
        '$' => "$",
        _ => return None,
    })
}

/// `format` read: a `$` begins a code, one that is none is nothing.
fn read(format: &str, facts: &Facts) -> Prompt {
    let mut prompt = Prompt {
        pieces: Vec::new(),
        share: SHARE,
    };
    let mut rest = format.chars();
    while let Some(ch) = rest.next() {
        let code = if ch == '$' { rest.next() } else { None };
        let Some(code) = code else {
            prompt.put(ch.encode_utf8(&mut [0; 4]));
            continue;
        };
        let code = code.to_ascii_uppercase();
        if let Some(sign) = sign(code) {
            prompt.put(sign);
            continue;
        }
        match code {
            'P' => prompt.put_folder(prompt_path(facts.folder).into_owned()),
            '+' => prompt.put(&"+".repeat(facts.pushed)),
            'H' => prompt.erase(),
            '@' => {
                if let (Some(left), Some(right)) = (rest.next(), rest.next())
                    && (facts.administrator)()
                {
                    let word = msg!(ConfigCmdlinePromptFormatAdmin, "Administrator").text();
                    prompt.put(&format!("{left}{word}{right}"));
                }
            }
            'D' => prompt.put(&locale::date_time(facts.now, true, 8).0),
            'T' => prompt.put(&locale::date_time(facts.now, true, 8).1),
            _ if PROMPT_AS_FAR2L => far2l_code(code, facts, &mut prompt),
            '#' => rest = share(rest.as_str(), &mut prompt).chars(),
            _ => far_code(code, facts, &mut prompt),
        }
    }
    prompt
}

/// The codes only FAR has.
fn far_code(code: char, facts: &Facts, prompt: &mut Prompt) {
    let folder = facts.folder;
    match code {
        'M' => {
            if let Some(share) = (facts.share)(folder) {
                prompt.put_folder(share);
            }
        }
        'N' => {
            let mut start = folder.trim_start_matches(r"\\?\").chars();
            let letter = start.next().filter(char::is_ascii_alphabetic);
            let drive = letter.filter(|_| start.next() == Some(':'));
            prompt.put(&drive.unwrap_or('?').to_ascii_uppercase().to_string());
        }
        'W' => {
            if let Some((_, name)) = folder.rsplit_once(['\\', '/']) {
                prompt.put_folder(name.to_string());
            }
        }
        _ => {}
    }
}

/// The codes only far2l has.
fn far2l_code(code: char, facts: &Facts, prompt: &mut Prompt) {
    match code {
        '#' if (facts.administrator)() => prompt.put("#"),
        '#' => prompt.put("$"),
        'R' => prompt.put_folder(facts.folder.to_string()),
        'U' => prompt.put(&platform::process::prompt_user()),
        'N' => prompt.put(&platform::process::prompt_host()),
        _ => {}
    }
}

/// `$#nn`: the prompt's share of the line, in percent; what comes after it.
fn share<'a>(rest: &'a str, prompt: &mut Prompt) -> &'a str {
    let digits = rest.len()
        - rest
            .trim_start_matches(|ch: char| ch.is_ascii_digit())
            .len();
    match rest[..digits].parse() {
        Ok(0) => prompt.share = SHARE,
        Ok(share) => prompt.share = usize::clamp(share, *SHARES.start(), *SHARES.end()),
        Err(_) => {}
    }
    &rest[digits..]
}

impl App {
    /// The prompt of the command line on the screen.
    pub fn prompt(&self) -> String {
        self.prompt_of(&self.command_folder())
    }

    /// The prompt with `folder` in it. FAR's line ends a column before the screen's edge.
    pub(super) fn prompt_of(&self, folder: &str) -> String {
        let settings = &self.config.command_line;
        let format = if settings.use_prompt_format {
            self.terminal.environment.expand(&settings.prompt_format)
        } else {
            PROMPT_FORMAT.to_string()
        };
        let facts = Facts {
            folder,
            pushed: self.terminal.environment.dirs_pushed(),
            now: SystemTime::now(),
            administrator: &platform::elevation::is_administrator,
            share: &platform::volumes::network_name,
        };
        read(&format, &facts).fitted(usize::from(self.layout.width).saturating_sub(1))
    }
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
