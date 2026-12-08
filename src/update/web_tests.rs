use super::*;

/// A feed as GitHub's `/releases.atom` gives it (cut from alpha.11's): its notes escaped HTML.
const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:lang="en-US">
  <title>Release notes from nova-commander</title>
  <entry>
    <id>tag:github.com,2008:Repository/1/v0.1.0-alpha.11</id>
    <link rel="alternate" type="text/html" href="https://github.com/MonstreX/nova-commander/releases/tag/v0.1.0-alpha.11"/>
    <title>Nova Commander 0.1.0-alpha.11</title>
    <content type="html">&lt;p&gt;Nova Commander 0.1.0-alpha.11: a file manager.&lt;/p&gt;
&lt;h2&gt;What&#39;s new&lt;/h2&gt;
&lt;ul&gt;
&lt;li&gt;&lt;strong&gt;Pictures&lt;/strong&gt; in the &quot;classic&quot; console&lt;br&gt;
over its cells.&lt;/li&gt;
&lt;li&gt;Tables &amp;amp; code pages.&lt;/li&gt;
&lt;/ul&gt;</content>
  </entry>
  <entry>
    <updated>2026-12-04T06:55:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/MonstreX/nova-commander/releases/tag/v0.1.0-alpha.12"/>
    <content type="html">&lt;p&gt;Twelve.&lt;/p&gt;</content>
  </entry>
  <entry>
    <link rel="alternate" type="text/html" href="https://github.com/MonstreX/nova-commander/releases/tag/nightly"/>
  </entry>
  <entry>
    <link rel="alternate" type="text/html" href="https://github.com/MonstreX/nova-commander/releases/tag/v0.1.0-alpha.9"/>
  </entry>
</feed>
"#;

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

#[test]
fn the_feeds_newest_release_above_this_one_is_found_by_semver() {
    let found = newest_entry(FEED.as_bytes(), &version("0.1.0-alpha.10"))
        .unwrap()
        .unwrap();
    assert_eq!(
        found.version,
        version("0.1.0-alpha.12"),
        "12 over 11 and 9, a tag not a version skipped"
    );
    assert_eq!(found.tag, "v0.1.0-alpha.12");
    assert_eq!(found.notes, "Twelve.");
    assert_eq!(found.date.as_deref(), Some("2026-12-04"), "its <updated>");
    let all = entries(FEED.as_bytes()).unwrap();
    assert_eq!(all.len(), 3, "the tag that is no version left out");
    assert_eq!(all[0].date, None, "none told");

    let none = newest_entry(FEED.as_bytes(), &version("0.1.0-alpha.12")).unwrap();
    assert_eq!(none, None, "nothing newer");
}

#[test]
fn a_releases_notes_are_its_html_as_text() {
    let found = newest_entry(FEED.as_bytes(), &version("0.1.0-alpha.10"))
        .unwrap()
        .map(|entry| entry.version);
    assert_eq!(found, Some(version("0.1.0-alpha.12")));
    let entry = entry_of(FEED.split("<entry>").nth(1).unwrap()).unwrap();
    assert_eq!(entry.tag, "v0.1.0-alpha.11");
    assert_eq!(
        entry.notes,
        "Nova Commander 0.1.0-alpha.11: a file manager.\n\
         \n\
         What's new\n\
         \n\
         - Pictures in the \"classic\" console\n\
         over its cells.\n\
         - Tables & code pages.",
        "tags dropped, items marked, the feed's escaping undone, then the HTML's"
    );
}

#[test]
fn what_is_no_feed_is_an_error() {
    let page = newest_entry(b"<html><body>Rate limited</body></html>", &version("0.1.0"));
    assert_eq!(page.unwrap_err().kind(), io::ErrorKind::InvalidData);
    let binary = newest_entry(&[0xFF, 0xFE, 0x00], &version("0.1.0"));
    assert_eq!(binary.unwrap_err().kind(), io::ErrorKind::InvalidData);
}

/// A release's files as `/releases/expanded_assets/<tag>` gives them (cut from alpha.11's).
const PAGE: &str = r#"<div class="Box Box--condensed mt-3">
  <ul data-view-component="true">
        <li data-view-component="true" class="Box-row d-flex flex-column flex-md-row">
          <a href="/MonstreX/nova-commander/releases/download/v0.1.0-alpha.11/nova-commander-0.1.0-alpha.11-linux-x86_64.tar.gz" rel="nofollow" data-turbo="false" class="wb-break-all">
            <span class="text-bold">nova-commander-0.1.0-alpha.11-linux-x86_64.tar.gz</span>
          </a>
    <span data-view-component="true" class="Truncate-text">sha256:8bc8a3511bad0c99452b8a53779c17b96b7f64b64131cfa37001a7c75b9e9d57</span>
          <span style="white-space: nowrap;" class="color-fg-muted text-right">17.5 MB</span>
        </li>
        <li data-view-component="true" class="Box-row d-flex flex-column flex-md-row">
          <a href="/MonstreX/nova-commander/releases/download/v0.1.0-alpha.11/nova-commander-0.1.0-alpha.11-windows-x64.zip" rel="nofollow" data-turbo="false" class="wb-break-all">
            <span class="text-bold">nova-commander-0.1.0-alpha.11-windows-x64.zip</span>
          </a>
    <span data-view-component="true" class="Truncate-text">sha256:BE197942618983B9FD974BA11AD56435D44DCA24292727DC67E0AE978B5271BE</span>
  <clipboard-copy value="sha256:be197942618983b9fd974ba11ad56435d44dca24292727dc67e0ae978b5271be"></clipboard-copy>
          <span style="white-space: nowrap;" class="color-fg-muted text-right">15.2 MB</span>
        </li>
        <li data-view-component="true" class="Box-row d-flex flex-column flex-md-row">
          <a href="/MonstreX/nova-commander/archive/refs/tags/v0.1.0-alpha.11.zip" rel="nofollow">
            <span class="text-bold">Source code</span> (zip)
          </a>
        </li>
  </ul>
</div>"#;

const DOWNLOADS: &str = "/MonstreX/nova-commander/releases/download/";

#[test]
fn a_releases_package_is_read_from_its_files_page() {
    let asset = asset_of(PAGE, "-windows-x64.zip", "https://github.com", DOWNLOADS).unwrap();
    assert_eq!(asset.name, "nova-commander-0.1.0-alpha.11-windows-x64.zip");
    assert_eq!(
        asset.url,
        "https://github.com/MonstreX/nova-commander/releases/download/v0.1.0-alpha.11/nova-commander-0.1.0-alpha.11-windows-x64.zip"
    );
    assert_eq!(
        asset.sha256.as_deref(),
        Some("be197942618983b9fd974ba11ad56435d44dca24292727dc67e0ae978b5271be"),
        "its own row's, lower case"
    );
    assert_eq!(
        asset.size, 16_043_213,
        "15.3 MB rounded up: the real 15,960,994 fits"
    );

    let linux = asset_of(
        PAGE,
        "-linux-x86_64.tar.gz",
        "https://github.com",
        DOWNLOADS,
    )
    .unwrap();
    assert_eq!(
        linux.sha256.as_deref(),
        Some("8bc8a3511bad0c99452b8a53779c17b96b7f64b64131cfa37001a7c75b9e9d57")
    );
    assert_eq!(linux.size, 18_454_938);
}

#[test]
fn a_page_without_the_systems_package_or_off_the_downloads_gives_none() {
    assert_eq!(
        asset_of(PAGE, "-macos.zip", "https://github.com", DOWNLOADS),
        None
    );
    assert_eq!(
        asset_of(
            PAGE,
            ".zip",
            "https://github.com",
            "/Other/repo/releases/download/"
        ),
        None,
        "another repository's file is never taken"
    );
    assert_eq!(
        asset_of(
            "<html>no rows</html>",
            ".zip",
            "https://github.com",
            DOWNLOADS
        ),
        None
    );
}

#[test]
fn a_row_without_a_sum_or_a_size_says_so() {
    let row = r#"<li class="Box-row"><a href="/MonstreX/nova-commander/releases/download/v1/p-windows-x64.zip">p</a>
    <span>sha256:short</span><span>about a lot</span></li>"#;
    let asset = asset_of(row, "-windows-x64.zip", "http://127.0.0.1:1", DOWNLOADS).unwrap();
    assert_eq!(asset.sha256, None, "no sum: the update refuses it later");
    assert_eq!(asset.size, 0, "no size: no bound");
    assert_eq!(
        asset.url,
        "http://127.0.0.1:1/MonstreX/nova-commander/releases/download/v1/p-windows-x64.zip"
    );
}

#[test]
fn sizes_in_each_unit_are_rounded_up_a_tenth() {
    assert_eq!(size_of("<span>812 Bytes</span>"), 813);
    assert_eq!(size_of("<span>3.4 KB</span>"), 3584);
    assert_eq!(
        size_of("<span>1 GB</span>"),
        2_147_483_648,
        "one more of its last digit"
    );
    assert_eq!(
        size_of("<span>152 MB</span>"),
        160_432_128,
        "review U8: 152.4 MB fits"
    );
    assert_eq!(size_of("<span>2 TB</span>"), 0, "a unit not known");
}

#[test]
fn entities_named_and_numbered_become_characters() {
    assert_eq!(
        unescape("a &lt;b&gt; &amp; &quot;c&quot; &apos;d&#39; &#x41;&#X42;"),
        "a <b> & \"c\" 'd' AB"
    );
    assert_eq!(
        unescape("AT&T &unknown; & alone &#xZZ;"),
        "AT&T &unknown; & alone &#xZZ;",
        "kept as they are"
    );
    assert_eq!(unescape("&amp;lt;"), "&lt;", "once");
}

#[test]
fn an_entity_is_read_up_to_its_tenth_character_and_nbsp_is_a_space() {
    assert_eq!(
        unescape("&#x0000041;"),
        "A",
        "its `;` the tenth character after `&`"
    );
    assert_eq!(
        unescape("&#x00000041;"),
        "&#x00000041;",
        "its `;` past the tenth: no entity"
    );
    assert_eq!(unescape("a&nbsp;b"), "a b");
    assert_eq!(unescape("&#xD800;"), "&#xD800;", "no character: kept");
    assert_eq!(unescape("&#65;&#x42;"), "AB");
}

#[test]
fn every_blocks_end_parts_it_from_the_next() {
    let html = "<h1>A</h1><h2>B</h2><h3>C</h3><h4>D</h4><h5>E</h5><h6>F</h6>\
                <ol><li>G</li></ol><blockquote>H</blockquote><pre>I</pre>\
                <ul><li class=\"x\">J</li></ul><link>K<p>L</p>M";
    assert_eq!(
        text_of_html(html),
        "A\nB\nC\nD\nE\nF\n- G\nH\nI\n- J\nKL\nM",
        "an item with attributes marked too; a tag that only starts with `li` is no item"
    );
}

#[test]
fn notes_entities_are_undone_after_the_tags_are_dropped() {
    assert_eq!(
        text_of_html("<p>1 &lt; 2 &amp;&amp; &lt;b&gt;</p>"),
        "1 < 2 && <b>",
        "an escaped `<` is text, not a tag"
    );
}

#[test]
fn blank_lines_are_one_at_most_none_at_either_end_and_lines_lose_trailing_spaces() {
    assert_eq!(text_of_html("\n\n<p>a  </p>\n\n\n<p>b</p>\n\n"), "a\n\nb");
    assert_eq!(text_of_html("one\n  two  \n"), "one\n  two");
    assert_eq!(text_of_html(""), "");
}

#[test]
fn an_entry_without_notes_has_none_and_keeps_its_tag() {
    let all = entries(FEED.as_bytes()).unwrap();
    let tags: Vec<&str> = all.iter().map(|entry| entry.tag.as_str()).collect();
    assert_eq!(
        tags,
        ["v0.1.0-alpha.11", "v0.1.0-alpha.12", "v0.1.0-alpha.9"],
        "in the feed's order"
    );
    assert_eq!(all[2].notes, "", "no <content>");
    assert_eq!(all[2].date, None);
    assert_eq!(
        all[1].notes, "Twelve.",
        "its own, not the next entry's (none)"
    );
}

#[test]
fn the_newest_of_several_above_is_the_highest_wherever_it_stands() {
    let entry = |tag: &str| {
        format!("<entry><link href=\"https://github.com/o/r/releases/tag/{tag}\"/></entry>")
    };
    let feed = format!(
        "<feed>{}{}{}</feed>",
        entry("v2.0.0"),
        entry("v3.0.0"),
        entry("v2.5.0")
    );
    let newest = newest_entry(feed.as_bytes(), &version("1.0.0"))
        .unwrap()
        .unwrap();
    assert_eq!(newest.version, version("3.0.0"));
    let above = newest_entry(feed.as_bytes(), &version("2.9.9"))
        .unwrap()
        .unwrap();
    assert_eq!(above.version, version("3.0.0"));
    assert_eq!(
        newest_entry(feed.as_bytes(), &version("3.0.0")).unwrap(),
        None,
        "this one itself is not newer"
    );
}

#[test]
fn a_rows_sum_is_its_first_true_one_and_never_another_rows() {
    let good = "ab".repeat(32);
    let row = format!(
        "<li class=\"Box-row\"><a href=\"{DOWNLOADS}v1/p-windows-x64.zip\">p</a>\
         <span>sha256:{}</span><span>sha256:{good}</span><span>1 KB</span></li>",
        "z".repeat(64)
    );
    let asset = asset_of(&row, "-windows-x64.zip", "https://github.com", DOWNLOADS).unwrap();
    assert_eq!(
        asset.sha256.as_deref(),
        Some(good.as_str()),
        "64 characters that are no hex skipped"
    );

    let page = format!(
        "<li class=\"Box-row\"><a href=\"{DOWNLOADS}v1/p-windows-x64.zip\">p</a><span>1 KB</span></li>\
         <li class=\"Box-row\"><a href=\"{DOWNLOADS}v1/p-linux.tar.gz\">q</a>\
         <span>sha256:{good}</span><span>2 KB</span></li>"
    );
    let asset = asset_of(&page, "-windows-x64.zip", "https://github.com", DOWNLOADS).unwrap();
    assert_eq!(asset.sha256, None, "the next row's sum is not its own");
    assert_eq!(asset.size, 2048, "its own row's size: 1 KB and one more");
    let linux = asset_of(&page, "-linux.tar.gz", "https://github.com", DOWNLOADS).unwrap();
    assert_eq!(linux.size, 3072);
    assert_eq!(linux.name, "p-linux.tar.gz");
}

#[test]
fn a_size_with_two_decimals_is_bounded_by_its_hundredth() {
    assert_eq!(size_of("<span>1.25 KB</span>"), 1291, "(1.25 + 0.01) KB");
    assert_eq!(
        size_of("<span>v1 notes</span><span>3 KB</span>"),
        4096,
        "the first part that is a size"
    );
}
