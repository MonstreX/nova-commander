//! The releases as GitHub's web pages give them, for when its REST API refuses (U8a: 60 requests an
//! hour from one address, used up behind a VPN or a shared network; the pages have no such limit): the
//! releases' Atom feed (`/releases.atom`: each one's tag and notes) and a release's files
//! (`/releases/expanded_assets/<tag>`: each one's name, address, size and SHA-256).

use std::io;

use semver::Version;

use super::release::Asset;

/// A release in the feed: its version, tag and notes as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub version: Version,
    pub tag: String,
    pub notes: String,
    /// The day it was last updated (`2026-12-03`), when told.
    pub date: Option<String>,
}

/// The newest release in `feed` (the Atom XML) above `current`; none when there is none.
pub fn newest_entry(feed: &[u8], current: &Version) -> io::Result<Option<Entry>> {
    let newest = (entries(feed)?.into_iter())
        .filter(|entry| entry.version > *current)
        .max_by(|one, other| one.version.cmp(&other.version));
    Ok(newest)
}

/// The releases of `feed` (the Atom XML) that name a version.
pub fn entries(feed: &[u8]) -> io::Result<Vec<Entry>> {
    let feed = std::str::from_utf8(feed)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if !feed.contains("<feed") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a releases' feed",
        ));
    }
    Ok(feed.split("<entry>").skip(1).filter_map(entry_of).collect())
}

/// An entry's tag (its link's last part after `/releases/tag/`) and notes; none without a version.
fn entry_of(entry: &str) -> Option<Entry> {
    let entry = entry.split("</entry>").next()?;
    let link = between(entry, "/releases/tag/", "\"")?;
    let tag = unescape(link);
    let version = Version::parse(tag.trim_start_matches('v')).ok()?;
    let notes = between(entry, "<content type=\"html\">", "</content>")
        .map(|html| text_of_html(&unescape(html)))
        .unwrap_or_default();
    let date = between(entry, "<updated>", "</updated>").and_then(super::release::day_of);
    Some(Entry {
        version,
        tag,
        notes,
        date,
    })
}

/// The file of `page` (a release's files, HTML) whose name ends with `package`, its address made whole
/// with `origin` (`https://github.com`); none when the page has no such file under `downloads` (the
/// repository's `/releases/download/` path).
pub fn asset_of(page: &str, package: &str, origin: &str, downloads: &str) -> Option<Asset> {
    let row = (page.split("Box-row").skip(1)).find_map(|row| {
        let path = between(row, "href=\"", "\"")?;
        (path.starts_with(downloads) && path.ends_with(package)).then_some((row, path))
    });
    let (row, path) = row?;
    let name = path.rsplit('/').next()?.to_string();
    let sha256 = (row.split("sha256:").skip(1))
        .map(|rest| rest.get(..64).unwrap_or_default())
        .find(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase);
    Some(Asset {
        name,
        size: size_of(row),
        url: format!("{origin}{path}"),
        sha256,
    })
}

/// A row's size as the page shows it ("15.2 MB", "152 MB"), in bytes rounded up past what it may have
/// been rounded down from - one more of its last digit shown (a download is bounded by it); 0 when it
/// shows none.
fn size_of(row: &str) -> u64 {
    let units = [
        ("Bytes", 1.0),
        ("KB", 1024.0),
        ("MB", 1_048_576.0),
        ("GB", 1_073_741_824.0),
    ];
    (row.split("</span>"))
        .filter_map(|part| part.rsplit('>').next())
        .find_map(|shown| {
            let (number, unit) = shown.trim().split_once(' ')?;
            let decimals = number.split_once('.').map_or(0, |(_, after)| after.len());
            let step = 10f64.powi(-i32::try_from(decimals).ok()?);
            let number: f64 = number.parse().ok()?;
            let (_, scale) = units.iter().find(|(name, _)| *name == unit)?;
            // "15.2 MB" may be 15.29 MB, "152 MB" 152.9 MB.
            let bytes = ((number + step) * scale).ceil();
            (bytes.is_finite() && bytes >= 0.0).then(|| format!("{bytes:.0}").parse().ok())?
        })
        .unwrap_or(0)
}

/// The text between the first `start` in `text` and the next `end` after it.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)?;
    Some(&text[from..from + to])
}

/// XML's and HTML's entities in `text` made characters (`&lt;`, `&#39;`, `&#x27;`...).
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        match character_of(&rest[1..end]) {
            Some(character) => {
                out.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// An entity's character by its name (`lt`) or number (`#39`, `#x27`).
fn character_of(name: &str) -> Option<char> {
    let named = [
        ("lt", '<'),
        ("gt", '>'),
        ("amp", '&'),
        ("quot", '"'),
        ("apos", '\''),
        ("nbsp", ' '),
    ];
    if let Some((_, character)) = named.iter().find(|(entity, _)| *entity == name) {
        return Some(*character);
    }
    let number = name.strip_prefix('#')?;
    let code = match number.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => number.parse().ok()?,
    };
    char::from_u32(code)
}

/// Release notes' HTML as the text the API's body would be: tags dropped, a list's item as `- `, the
/// lines the HTML has kept, blank lines no more than one in a row, entities made characters.
fn text_of_html(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        text.push_str(&rest[..at]);
        let Some(end) = rest[at..].find('>') else {
            rest = "";
            break;
        };
        let tag = &rest[at + 1..at + end];
        if tag == "li" || tag.starts_with("li ") {
            text.push_str("- ");
        }
        // Review U8: a block's end parts it from the next as markdown's blank line does.
        let blocks = [
            "/p",
            "/h1",
            "/h2",
            "/h3",
            "/h4",
            "/h5",
            "/h6",
            "/ul",
            "/ol",
            "/blockquote",
            "/pre",
        ];
        if blocks.contains(&tag) {
            text.push('\n');
        }
        rest = &rest[at + end + 1..];
    }
    text.push_str(rest);
    let text = unescape(&text);
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim_end) {
        if line.is_empty() && lines.last().is_none_or(|last| last.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|last| last.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "web_tests.rs"]
mod tests;
