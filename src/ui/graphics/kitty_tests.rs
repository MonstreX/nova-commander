use super::*;

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn base64_pads_its_last_group() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64(&[255, 254, 253]), "//79");
}

#[test]
fn a_small_picture_goes_in_one_escape() {
    let kitty = text(&encode((1, 1), &[1, 2, 3, 4], (2, 1), 7));
    assert_eq!(
        kitty,
        "\x1b_Ga=T,f=32,s=1,v=1,c=2,r=1,i=7,q=2,C=1,m=0;AQIDBA==\x1b\\"
    );
}

#[test]
fn a_big_picture_goes_in_chunks() {
    // 4096 * 3 / 4 bytes fill one chunk exactly; one pixel more starts a second.
    let rgba = vec![0; 3072 + 4];
    let kitty = text(&encode((769, 1), &rgba, (10, 1), 1));
    let escapes: Vec<&str> = kitty.split("\x1b\\").filter(|s| !s.is_empty()).collect();
    assert_eq!(escapes.len(), 2);
    assert!(escapes[0].contains(",m=1;"), "more to come");
    assert_eq!(escapes[0].split(';').nth(1).unwrap().len(), 4096);
    assert_eq!(escapes[1], "\x1b_Gm=0;AAAAAA==");
}

#[test]
fn a_picture_is_deleted_by_its_id() {
    assert_eq!(text(&delete(3)), "\x1b_Ga=d,d=I,i=3,q=2\x1b\\");
}
