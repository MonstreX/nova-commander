use super::*;

#[test]
fn the_servers_list_is_read() {
    let line = "18311FDF6007S7         device usb:1-2 product:oriole model:Pixel_6 device:oriole";
    let pixel = Known {
        serial: "18311FDF6007S7".to_string(),
        state: "device".to_string(),
        model: "Pixel 6".to_string(),
    };
    assert_eq!(known(line), Some(pixel));
    let shut =
        known("R58M no permissions (user in plugdev group); see [http://x] usb:1-3").unwrap();
    assert_eq!(
        (shut.state.as_str(), shut.model.as_str()),
        ("no permissions", "")
    );
    assert_eq!(known(""), None);
}

#[test]
fn a_refusal_is_a_fault_of_the_phone() {
    assert_eq!(refused("device 'R58M' not found"), Fault::Gone);
    assert_eq!(refused("device offline"), Fault::Gone);
    let untrusted = "device unauthorized.\nThis adb server's $ADB_VENDOR_KEYS is not set";
    assert_eq!(refused(untrusted), Fault::Untrusted);
    assert_eq!(refused("odd"), Fault::Other("odd".to_string()));
}
