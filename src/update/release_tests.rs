use super::*;

const SUM: &str = "73f4d804a1ddfb606fb98fc75a2251804d25ae2becf4e66381bcbea8a2dab8d5";
const WINDOWS: &str = "-windows-x64.zip";

fn asset(name: &str, digest: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "size": 13_901_902,
        "browser_download_url": format!("https://github.com/o/r/releases/download/x/{name}"),
        "digest": digest,
        "content_type": "application/zip",
    })
}

fn release(tag: &str, draft: bool, assets: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "tag_name": tag,
        "draft": draft,
        "prerelease": true,
        "body": "First line\r\nSecond line",
        "assets": assets,
    })
}

fn package(version: &str) -> serde_json::Value {
    let digest = format!("sha256:{}", SUM.to_ascii_uppercase());
    asset(&format!("nova-commander-{version}{WINDOWS}"), Some(&digest))
}

fn newest_of(list: &serde_json::Value, current: &str) -> Option<Release> {
    let bytes = serde_json::to_vec(list).unwrap();
    newest(&bytes, &Version::parse(current).unwrap(), WINDOWS).unwrap()
}

#[test]
fn the_newest_release_above_the_programs_version_is_chosen_by_semvers_order() {
    let list = serde_json::json!([
        release("v0.1.0-alpha.9", false, vec![package("0.1.0-alpha.9")]),
        release("v0.1.0-alpha.10", false, vec![package("0.1.0-alpha.10")]),
        release("v0.1.0-alpha.8", false, vec![package("0.1.0-alpha.8")]),
    ]);
    let found = newest_of(&list, "0.1.0-alpha.8").unwrap();
    assert_eq!(
        found.version,
        Version::parse("0.1.0-alpha.10").unwrap(),
        "10 above 9"
    );
    assert_eq!(found.notes, "First line\nSecond line");
    assert_eq!(
        found.package.name,
        "nova-commander-0.1.0-alpha.10-windows-x64.zip"
    );
    assert_eq!(found.package.size, 13_901_902);
    assert_eq!(found.package.sha256.as_deref(), Some(SUM), "lower-case");
    assert!(found.package.url.starts_with("https://github.com/"));
    assert_eq!(
        newest_of(&list, "0.1.0-alpha.10"),
        None,
        "this one is the newest"
    );
    assert_eq!(
        newest_of(&list, "0.1.0"),
        None,
        "a release above its pre-releases"
    );
}

#[test]
fn drafts_bad_tags_and_releases_without_this_systems_package_are_passed_over() {
    let list = serde_json::json!([
        release("v0.2.0", true, vec![package("0.2.0")]),
        release("latest", false, vec![package("9.9.9")]),
        release(
            "v0.1.5",
            false,
            vec![asset("nova-commander-0.1.5-linux-x86_64.tar.gz", None)]
        ),
        release("v0.1.4", false, vec![package("0.1.4")]),
    ]);
    let found = newest_of(&list, "0.1.0").unwrap();
    assert_eq!(found.version, Version::new(0, 1, 4));
}

#[test]
fn a_digest_other_than_sha256s_or_malformed_is_none() {
    assert_eq!(sha256_of(&format!("sha256:{SUM}")).as_deref(), Some(SUM));
    assert_eq!(sha256_of(&format!("sha512:{SUM}")), None);
    assert_eq!(sha256_of("sha256:abc"), None);
    assert_eq!(
        sha256_of(&format!("sha256:{}", SUM.replace('7', "x"))),
        None
    );
    let list = serde_json::json!([release(
        "v1.0.0",
        false,
        vec![asset("a-windows-x64.zip", None)]
    )]);
    assert_eq!(newest_of(&list, "0.1.0").unwrap().package.sha256, None);
}

#[test]
fn a_package_not_served_over_https_is_not_taken() {
    let mut plain = package("1.0.0");
    plain["browser_download_url"] =
        "http://example.com/nova-commander-1.0.0-windows-x64.zip".into();
    let list = serde_json::json!([release("v1.0.0", false, vec![plain])]);
    assert_eq!(newest_of(&list, "0.1.0"), None);
}

#[test]
fn a_tag_without_its_v_counts_and_a_digest_too_long_is_none() {
    let list = serde_json::json!([release("1.2.3", false, vec![package("1.2.3")])]);
    let found = newest_of(&list, "0.1.0").unwrap();
    assert_eq!(found.version, Version::new(1, 2, 3));
    assert_eq!(sha256_of(&format!("sha256:{SUM}0")), None, "65 digits");
    assert_eq!(
        sha256_of(&format!("sha256:{}", &SUM[1..])),
        None,
        "63 digits"
    );
}

#[test]
fn of_a_releases_files_the_https_one_of_this_system_is_taken() {
    let mut plain = package("1.0.0");
    plain["browser_download_url"] =
        "http://example.com/nova-commander-1.0.0-windows-x64.zip".into();
    let list = serde_json::json!([release(
        "v1.0.0",
        false,
        vec![
            asset("nova-commander-1.0.0-linux-x86_64.tar.gz", None),
            plain,
            package("1.0.0"),
        ]
    )]);
    let found = newest_of(&list, "0.1.0").unwrap();
    assert!(found.package.url.starts_with("https://"), "{found:?}");
    assert_eq!(found.package.name, "nova-commander-1.0.0-windows-x64.zip");
    assert_eq!(found.package.sha256.as_deref(), Some(SUM));
}

#[test]
fn a_list_that_is_not_the_apis_is_an_error() {
    let current = Version::new(0, 1, 0);
    let error = newest(
        b"{\"message\": \"API rate limit exceeded\"}",
        &current,
        WINDOWS,
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(newest(b"[]", &current, WINDOWS).unwrap(), None);
}

#[test]
fn a_versions_day_and_notes_are_told_drafts_left_out() {
    let list = br#"[
        {"tag_name": "v1.2.0", "draft": true, "body": "draft", "published_at": "2026-12-01T00:00:00Z"},
        {"tag_name": "v1.2.0", "body": "Notes\r\nmore", "published_at": "2026-12-04T06:55:00Z"},
        {"tag_name": "v1.1.0", "body": "old"}
    ]"#;
    let found = published(list, &Version::new(1, 2, 0)).unwrap().unwrap();
    assert_eq!(found.date.as_deref(), Some("2026-12-04"));
    assert_eq!(found.notes, "Notes\nmore");
    let old = published(list, &Version::new(1, 1, 0)).unwrap().unwrap();
    assert_eq!(old.date, None, "no day told");
    assert_eq!(published(list, &Version::new(9, 0, 0)).unwrap(), None);
    assert!(published(b"{}", &Version::new(1, 2, 0)).is_err());
}

#[test]
fn a_github_time_gives_its_day() {
    assert_eq!(
        day_of("2026-12-04T06:55:00Z").as_deref(),
        Some("2026-12-04")
    );
    assert_eq!(day_of(" 2026-12-03 ").as_deref(), Some("2026-12-03"));
    assert_eq!(day_of("yesterday"), None);
    assert_eq!(day_of("2026/12/04"), None);
    assert_eq!(day_of("20261204"), None, "too short");
}

#[test]
fn a_day_needs_every_digit_and_both_dashes() {
    let day = "2026-12-04T06:55:00Z";
    for at in [0, 1, 2, 3, 5, 6, 8, 9] {
        let mut broken = day.as_bytes().to_vec();
        broken[at] = b'x';
        let broken = String::from_utf8(broken).unwrap();
        assert_eq!(day_of(&broken), None, "no digit at {at}: {broken}");
    }
    assert_eq!(day_of("2026/12-04"), None, "the first dash");
    assert_eq!(day_of("2026-12/04"), None, "the second dash");
    assert_eq!(day_of("2026-12-0"), None, "nine characters");
    assert_eq!(day_of("2026-12-04").as_deref(), Some("2026-12-04"));
}

#[test]
fn a_newer_releases_day_is_told_from_its_published_time() {
    let list = br#"[
        {"tag_name": "v2.0.0", "published_at": "2026-12-04T06:55:00Z",
         "assets": [{"name": "nc-windows-x64.zip", "size": 5,
                     "browser_download_url": "https://example.com/nc-windows-x64.zip"}]},
        {"tag_name": "v1.5.0", "published_at": "soon",
         "assets": [{"name": "nc-windows-x64.zip", "size": 5,
                     "browser_download_url": "https://example.com/nc-windows-x64.zip"}]}
    ]"#;
    let found = newest(list, &Version::new(1, 0, 0), WINDOWS)
        .unwrap()
        .unwrap();
    assert_eq!(found.version, Version::new(2, 0, 0));
    assert_eq!(found.published.as_deref(), Some("2026-12-04"));
    let only = br#"[{"tag_name": "v1.5.0", "published_at": "soon",
         "assets": [{"name": "nc-windows-x64.zip", "size": 5,
                     "browser_download_url": "https://example.com/nc-windows-x64.zip"}]}]"#;
    let found = newest(only, &Version::new(1, 0, 0), WINDOWS)
        .unwrap()
        .unwrap();
    assert_eq!(found.published, None, "a time that is no day");
}

#[test]
fn this_versions_entry_is_found_with_or_without_its_v() {
    let list = br#"[
        {"tag_name": "1.3.0", "body": "no v"},
        {"tag_name": "nightly", "body": "no version"},
        {"tag_name": "v1.2.0"}
    ]"#;
    let found = published(list, &Version::new(1, 3, 0)).unwrap().unwrap();
    assert_eq!(found.notes, "no v");
    assert_eq!(found.version, Version::new(1, 3, 0));
    let bare = published(list, &Version::new(1, 2, 0)).unwrap().unwrap();
    assert_eq!(bare.notes, "", "no body: no notes");
}
