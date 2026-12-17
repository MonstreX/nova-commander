//! What a torrent tells, as the text of its info file, and its magnet link.

use nc_plugin_sdk::system::{LocalTime, local_time};
use nc_plugin_sdk::{Msg, msg};

use crate::torrent::Torrent;

/// The 100 ns units between 1601 and 1970.
const EPOCH_TICKS: i64 = 116_444_736_000_000_000;

/// The moment `seconds` after 1970 in the user's formats.
pub fn moment(seconds: i64) -> Option<String> {
    let ticks = seconds.checked_mul(10_000_000)?.checked_add(EPOCH_TICKS)?;
    let LocalTime { date, time, .. } = local_time(ticks).filter(|_| ticks >= 0)?;
    Some(format!("{date} {time}"))
}

/// `text` as a link's parameter holds it.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            byte => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The link a torrent program finds the same torrent by (BEP 9; a v2 hash as its multihash, BEP 52).
pub fn magnet(torrent: &Torrent) -> String {
    let v1 = torrent.v1.iter().map(|sum| format!("xt=urn:btih:{sum}"));
    let v2 = torrent.v2.iter();
    let v2 = v2.map(|sum| format!("xt=urn:btmh:1220{sum}"));
    let name = (!torrent.name.is_empty()).then(|| format!("dn={}", escaped(&torrent.name)));
    let size = format!("xl={}", torrent.size());
    let trackers = torrent.trackers.iter().flatten();
    let trackers = trackers.map(|url| format!("tr={}", escaped(url)));
    let seeds = torrent.web_seeds.iter();
    let seeds = seeds.map(|url| format!("ws={}", escaped(url)));
    let parameters: Vec<String> = (v1.chain(v2).chain(name).chain([size]))
        .chain(trackers)
        .chain(seeds)
        .collect();
    format!("magnet:?{}", parameters.join("&"))
}

/// A line of one value; nothing without it.
fn line(out: &mut String, title: Msg, value: &str) {
    if !value.is_empty() {
        out.push_str(&format!("{title}: {value}\n"));
    }
}

/// The values under their title, a line each; nothing without them.
fn block(out: &mut String, title: Msg, values: &[String]) {
    if values.is_empty() {
        return;
    }
    out.push_str(&format!("\n{title}:\n"));
    for value in values {
        out.push_str(&format!("  {value}\n"));
    }
}

/// The info file's text.
pub fn text(torrent: &Torrent) -> String {
    let mut out = String::new();
    line(&mut out, msg!(Name, "Name"), &torrent.name);
    let bytes = msg!(Bytes, "{0} bytes").fill(&[&torrent.size()]);
    line(&mut out, msg!(Size, "Size"), &bytes);
    let files = torrent.files.len().to_string();
    line(&mut out, msg!(Files, "Files"), &files);
    let pieces = msg!(PiecesOf, "{0} of {1} bytes");
    let pieces = pieces.fill(&[&torrent.pieces, &torrent.piece_length]);
    line(&mut out, msg!(Pieces, "Pieces"), &pieces);
    let created = torrent.created.and_then(moment).unwrap_or_default();
    line(&mut out, msg!(Created, "Created"), &created);
    let program = &torrent.created_by;
    line(&mut out, msg!(CreatedBy, "Created by"), program);
    line(&mut out, msg!(Source, "Source"), &torrent.source);
    if torrent.private {
        let private = msg!(PrivateYes, "yes, peers from its trackers only");
        line(&mut out, msg!(Private, "Private"), private.text());
    }
    let first = torrent.v1.as_deref().unwrap_or_default();
    line(&mut out, msg!(Hash, "Info hash"), first);
    let second = torrent.v2.as_deref().unwrap_or_default();
    line(&mut out, msg!(Hash2, "Info hash v2"), second);
    let magnet = [magnet(torrent)];
    block(&mut out, msg!(Magnet, "Magnet link"), &magnet);
    let comment: Vec<String> = torrent.comment.lines().map(str::to_string).collect();
    block(&mut out, msg!(Comment, "Comment"), &comment);
    // The tiers apart, as they are tried.
    let tiers: Vec<String> = (torrent.trackers.iter().enumerate())
        .flat_map(|(at, tier)| tier.iter().map(move |url| format!("{}. {url}", at + 1)))
        .collect();
    block(&mut out, msg!(Trackers, "Trackers"), &tiers);
    let seeds = &torrent.web_seeds;
    block(&mut out, msg!(WebSeeds, "Web seeds"), seeds);
    block(&mut out, msg!(Nodes, "DHT nodes"), &torrent.nodes);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::torrent::{self, tests::full};

    #[test]
    fn the_whole_text() {
        let torrent = torrent::parse(&full()).unwrap();
        let created = moment(1_600_000_000).unwrap();
        let expected = format!(
            "Name: Some name
Size: 5000000010 bytes
Files: 2
Pieces: 3 of 16384 bytes
Created: {created}
Created by: a program
Source: here
Private: yes, peers from its trackers only
Info hash: {}

Magnet link:
  {}

Comment:
  A comment
  of two lines

Trackers:
  1. http://one/announce
  1. udp://two:80
  2. http://three/

Web seeds:
  http://seed/

DHT nodes:
  host:6881
",
            torrent.v1.as_deref().unwrap(),
            magnet(&torrent),
        );
        assert_eq!(text(&torrent), expected);
    }

    #[test]
    fn a_magnet_link_by_both_hashes() {
        let torrent = Torrent {
            name: "a b&ї".to_string(),
            v1: Some("11".to_string()),
            v2: Some("22".to_string()),
            trackers: vec![vec!["http://t/?a=1".to_string()]],
            web_seeds: vec!["http://s/".to_string()],
            ..Torrent::default()
        };
        let expected = "magnet:?xt=urn:btih:11&xt=urn:btmh:122022&dn=a%20b%26%D1%97&xl=0\
                        &tr=http%3A%2F%2Ft%2F%3Fa%3D1&ws=http%3A%2F%2Fs%2F";
        assert_eq!(magnet(&torrent), expected);
        assert_eq!(magnet(&Torrent::default()), "magnet:?xl=0");
    }

    #[test]
    fn a_moment_out_of_the_calendar_is_none() {
        assert!(moment(1_600_000_000).is_some_and(|text| text.contains("20")));
        assert_eq!(moment(i64::MAX), None);
        assert_eq!(moment(i64::MIN), None);
        assert_eq!(moment(-20_000_000_000), None);
    }
}
