//! The releases read from the API, else from the web pages when the API refuses (U8a).

use super::*;
use crate::update::test_server::serve_answers;

const SUM: &str = "be197942618983b9fd974ba11ad56435d44dca24292727dc67e0ae978b5271be";

/// The feed with 9.0.0 and 1.0.0.
fn feed() -> Vec<u8> {
    let entry = |tag: &str, notes: &str| {
        format!(
            "<entry><link rel=\"alternate\" type=\"text/html\" href=\"https://github.com/o/r/releases/tag/{tag}\"/>\
             <content type=\"html\">&lt;p&gt;{notes}&lt;/p&gt;</content></entry>"
        )
    };
    let entries = entry("v9.0.0", "Nine &amp;amp; more.") + &entry("v1.0.0", "One.");
    format!("<?xml version=\"1.0\"?><feed>{entries}</feed>").into_bytes()
}

/// 9.0.0's files page: this system's package under the server's `/web/releases/download/`.
fn page() -> Vec<u8> {
    let package = net::RELEASE_PACKAGE.unwrap_or("-windows-x64.zip");
    format!(
        "<li class=\"Box-row\"><a href=\"/web/releases/download/v9.0.0/nova-commander-9.0.0{package}\">p</a>\
         <span>sha256:{SUM}</span><span>1 KB</span></li>"
    )
    .into_bytes()
}

/// A server whose API answers `api` and whose web pages are there or not.
fn server(api: &'static str, pages: bool) -> (String, Source) {
    let mut routes = vec![("/releases".to_string(), api, b"[]".to_vec())];
    if pages {
        routes.push(("/web/releases.atom".to_string(), "200 OK", feed()));
        let assets = "/web/releases/expanded_assets/v9.0.0".to_string();
        routes.push((assets, "200 OK", page()));
    }
    let address = serve_answers(routes);
    let source = Source {
        api: format!("{address}/releases"),
        web: format!("{address}/web"),
    };
    (address, source)
}

#[test]
fn the_public_repositorys_source_is_its_api_and_its_pages() {
    let source = github();
    assert_eq!(source.api, RELEASES);
    assert_eq!(source.web, "https://github.com/MonstreX/nova-commander");
}

#[test]
fn an_api_that_refuses_is_gone_round_by_the_web_pages() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let (address, source) = server("403 rate limit exceeded", true);
    let found = newest(&source, &semver::Version::new(2, 0, 0), &|| false)
        .unwrap()
        .unwrap();
    assert_eq!(found.version, semver::Version::new(9, 0, 0));
    assert_eq!(
        found.notes, "Nine & more.",
        "the feed's and the HTML's escaping undone"
    );
    assert!(
        found
            .package
            .url
            .starts_with(&format!("{address}/web/releases/download/v9.0.0/")),
        "{}",
        found.package.url
    );
    assert_eq!(found.package.sha256.as_deref(), Some(SUM));
    assert_eq!(
        found.package.size, 2048,
        "1 KB and one more of its last digit"
    );

    let (_address, too_many) = server("429 Too Many Requests", true);
    let newest_there = newest(&too_many, &semver::Version::new(9, 0, 0), &|| false);
    assert_eq!(newest_there.unwrap(), None, "429 too; nothing newer");
}

#[test]
fn a_files_page_that_cannot_be_read_is_no_newest_version() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let routes = vec![
        ("/releases".to_string(), "403 Forbidden", b"[]".to_vec()),
        ("/web/releases.atom".to_string(), "200 OK", feed()),
        (
            "/web/releases/expanded_assets/v9.0.0".to_string(),
            "200 OK",
            b"<html>markup changed</html>".to_vec(),
        ),
    ];
    let address = serve_answers(routes);
    let source = Source {
        api: format!("{address}/releases"),
        web: format!("{address}/web"),
    };
    let error = check(&source, &semver::Version::new(2, 0, 0), &|| false).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("60 checks an hour"), "{text}");
    assert!(
        text.contains("the files of the release v9.0.0 could not be read"),
        "review U8: told, not \"the newest version\": {text}"
    );
}

#[test]
fn refused_with_no_pages_either_tells_githubs_limit() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let (_address, source) = server("403 Forbidden", false);
    let error = newest(&source, &semver::Version::new(2, 0, 0), &|| false).unwrap_err();
    let text = error.to_string();
    assert!(text.contains("403"), "{text}");
    assert!(text.contains("60 checks an hour"), "{text}");
    assert!(!net::is_stopped(&error));
}

#[test]
fn another_failure_of_the_api_is_told_as_it_is() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let (_address, source) = server("500 Internal Server Error", true);
    let error = newest(&source, &semver::Version::new(2, 0, 0), &|| false).unwrap_err();
    assert_eq!(
        net::status_of(&error),
        Some(500),
        "the pages not read: {error}"
    );
}

#[test]
fn the_web_pages_tell_this_versions_notes_besides_the_newer_one() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let (_address, source) = server("403 Forbidden", true);
    let checked = check(&source, &semver::Version::new(1, 0, 0), &|| false).unwrap();
    assert_eq!(
        checked.this,
        Some(release::Published {
            version: semver::Version::new(1, 0, 0),
            date: None,
            notes: "One.".to_string(),
        }),
        "this version's own entry"
    );
    let newer = checked.newer.unwrap();
    assert_eq!(newer.version, semver::Version::new(9, 0, 0));
    assert_eq!(newer.published, None, "the feed told no day");

    let (_address, source) = server("429 Too Many Requests", true);
    let newest = check(&source, &semver::Version::new(9, 0, 0), &|| false).unwrap();
    assert_eq!(newest.newer, None);
    assert_eq!(
        newest.this.map(|this| this.notes),
        Some("Nine & more.".to_string()),
        "the newest's own notes"
    );
}

#[test]
fn a_files_page_without_this_systems_package_is_no_newer_release_and_no_error() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let other = "<li class=\"Box-row\"><a href=\"/web/releases/download/v9.0.0/nova-commander-9.0.0-other.pkg\">p</a>\
                 <span>sha256:00</span><span>1 KB</span></li>";
    let routes = vec![
        ("/releases".to_string(), "403 Forbidden", b"[]".to_vec()),
        ("/web/releases.atom".to_string(), "200 OK", feed()),
        (
            "/web/releases/expanded_assets/v9.0.0".to_string(),
            "200 OK",
            other.as_bytes().to_vec(),
        ),
    ];
    let address = serve_answers(routes);
    let source = Source {
        api: format!("{address}/releases"),
        web: format!("{address}/web"),
    };
    let checked = check(&source, &semver::Version::new(2, 0, 0), &|| false).unwrap();
    assert_eq!(checked, Checked::default(), "nothing for this system");
}

#[test]
fn a_feed_that_is_no_feed_is_told_with_githubs_limit() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let routes = vec![
        (
            "/releases".to_string(),
            "429 Too Many Requests",
            b"[]".to_vec(),
        ),
        (
            "/web/releases.atom".to_string(),
            "200 OK",
            b"<html>sign in</html>".to_vec(),
        ),
    ];
    let address = serve_answers(routes);
    let source = Source {
        api: format!("{address}/releases"),
        web: format!("{address}/web"),
    };
    let text = check(&source, &semver::Version::new(2, 0, 0), &|| false)
        .unwrap_err()
        .to_string();
    assert!(text.contains("status 429"), "{text}");
    assert!(text.contains("not a releases' feed"), "{text}");
}

#[test]
fn an_api_that_answers_is_read_without_the_pages() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let list = r#"[{"tag_name": "v1.0.0", "body": "API's notes", "published_at": "2026-12-01T00:00:00Z"}]"#;
    let routes = vec![
        ("/releases".to_string(), "200 OK", list.as_bytes().to_vec()),
        ("/web/releases.atom".to_string(), "200 OK", feed()),
    ];
    let address = serve_answers(routes);
    let source = Source {
        api: format!("{address}/releases"),
        web: format!("{address}/web"),
    };
    let checked = check(&source, &semver::Version::new(1, 0, 0), &|| false).unwrap();
    assert_eq!(checked.newer, None, "the API lists nothing newer");
    let this = checked.this.unwrap();
    assert_eq!(this.notes, "API's notes", "not the feed's \"One.\"");
    assert_eq!(this.date.as_deref(), Some("2026-12-01"));
}

#[test]
fn a_stop_while_reading_the_pages_is_a_stop() {
    if net::RELEASE_PACKAGE.is_none() {
        return;
    }
    let (_address, source) = server("403 Forbidden", true);
    let asked = std::sync::atomic::AtomicU32::new(0);
    // The API's read, then the feed's stopped.
    let stop = || asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 0;
    let error = newest(&source, &semver::Version::new(2, 0, 0), &stop).unwrap_err();
    assert!(net::is_stopped(&error), "{error}");
}
