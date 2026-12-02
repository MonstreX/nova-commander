use nc_plugin_sdk::{ItemKind, Value};

use super::*;

#[test]
fn the_dialog_offers_every_sum_and_the_size() {
    let shown = dialog();
    for check in &shown.items[..ALL.len()] {
        assert_eq!(check.kind, ItemKind::Check);
        assert_eq!(check.state, 1, "on");
    }
    assert_eq!(shown.items[item::SIZE].kind, ItemKind::Fixed);
    assert_eq!(shown.items[item::SIZE].text, "1024");
    assert_eq!(shown.items[item::OK].kind, ItemKind::Button);
    let mut values: Vec<Value> = (shown.items.iter())
        .map(|item| Value {
            state: item.state,
            text: item.text.clone(),
        })
        .collect();
    values[0].state = 0;
    values[item::SIZE].text = " 16 ".to_string();
    let ok = Closed {
        button: Some(item::OK),
        values,
    };
    let (chosen, size) = from_dialog(&ok).unwrap();
    assert_eq!(chosen.len(), ALL.len() - 1);
    assert!(!chosen.contains(&Algorithm::Crc32));
    assert_eq!(size, 16);
    let cancel = Closed {
        button: Some(item::OK + 1),
        ..ok
    };
    assert_eq!(from_dialog(&cancel), None);
}

#[test]
fn a_sum_is_timed_over_the_bytes_and_may_be_stopped() {
    let block = random_block();
    assert_eq!(block.len(), BLOCK);
    assert!(
        block.iter().any(|byte| *byte != block[0]),
        "not all one byte"
    );
    let mut told = Vec::new();
    let mut tick = |done| {
        told.push(done);
        true
    };
    assert!(time_of(Algorithm::Crc32, &block, 2 * 1024 * 1024, &mut tick).is_some());
    assert_eq!(told, [0, 1024 * 1024], "each megabyte");
    assert_eq!(
        time_of(Algorithm::Md5, &block, 1024 * 1024, &mut |_| false),
        None
    );
    let line = result_line(
        Algorithm::Sha256,
        Duration::from_millis(500),
        1024 * 1024 * 1024,
    );
    assert_eq!(line, "  SHA-256 : 500 ms, 2.0 Gb/s");
    let instant = result_line(Algorithm::Md5, Duration::ZERO, 10);
    assert_eq!(instant, "      MD5 : 0 ms, 0b/s");
}
