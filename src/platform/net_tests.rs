use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::atomic::Ordering;
use std::sync::mpsc;

/// A server on this machine giving `answers` to its requests in turn; each request's head is told.
fn serve(answers: Vec<Vec<u8>>) -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (heads, told) = mpsc::channel();
    std::thread::spawn(move || {
        for answer in answers {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            let _ = heads.send(head);
            let _ = stream.write_all(&answer);
        }
    });
    (address, told)
}

fn answer(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let length = body.len();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{headers}\r\n"
    );
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

/// `url`'s body as the updater asks for it: how it went, the bytes, the count.
fn fetch(url: &str, stop: &dyn Fn() -> bool) -> (io::Result<()>, Vec<u8>, u64) {
    let request = Request {
        url,
        agent: "nova-test/1",
        headers: &[("Accept", "application/json")],
    };
    let mut body = Vec::new();
    let done = AtomicU64::new(0);
    let result = get(&request, &mut body, &done, stop);
    (result, body, done.load(Ordering::Relaxed))
}

#[test]
fn a_body_comes_whole_and_counted_asked_with_the_programs_name_and_headers() {
    let (address, heads) = serve(vec![answer("200 OK", "", b"hello")]);
    let (result, body, done) = fetch(&format!("{address}/a?x=1"), &|| false);
    result.unwrap();
    assert_eq!(body, b"hello");
    assert_eq!(done, 5);
    let head = heads.recv().unwrap();
    assert!(head.starts_with("GET /a?x=1 HTTP/1.1\r\n"), "{head}");
    let head = head.to_ascii_lowercase();
    assert!(head.contains("user-agent: nova-test/1\r\n"), "{head}");
    assert!(head.contains("accept: application/json\r\n"), "{head}");
}

#[test]
fn a_redirect_is_followed() {
    let (address, heads) = serve(vec![
        answer("302 Found", "Location: /moved\r\n", b""),
        answer("200 OK", "", b"there"),
    ]);
    let (result, body, _) = fetch(&format!("{address}/first"), &|| false);
    result.unwrap();
    assert_eq!(body, b"there");
    assert!(heads.recv().unwrap().starts_with("GET /first "));
    assert!(heads.recv().unwrap().starts_with("GET /moved "));
}

#[test]
fn an_answer_other_than_2xx_is_an_error_naming_its_status() {
    let (address, _heads) = serve(vec![answer("404 Not Found", "", b"no such")]);
    let (result, _, _) = fetch(&format!("{address}/none"), &|| false);
    let error = result.unwrap_err();
    assert!(!is_stopped(&error));
    assert!(error.to_string().contains("404"), "{error}");
    assert_eq!(
        status_of(&error),
        Some(404),
        "the status kept for the caller"
    );
    assert_eq!(
        status_of(&io::Error::other("404")),
        None,
        "another error has none"
    );
}

#[test]
fn a_stop_ends_the_download_as_stopped() {
    let big = vec![b'x'; 1 << 20];
    let (address, _heads) = serve(vec![answer("200 OK", "", &big)]);
    let (result, body, _) = fetch(&format!("{address}/big"), &|| true);
    assert!(is_stopped(&result.unwrap_err()));
    assert!(body.len() < big.len());
}

#[test]
fn nothing_but_a_web_address_is_taken() {
    let url = parse_url("https://api.github.com/repos/a/b/releases?per_page=20").unwrap();
    assert_eq!(
        url,
        Url {
            secure: true,
            host: "api.github.com",
            port: 443,
            path: "/repos/a/b/releases?per_page=20",
        }
    );
    let url = parse_url("http://127.0.0.1:8080").unwrap();
    assert_eq!(
        (url.secure, url.host, url.port, url.path),
        (false, "127.0.0.1", 8080, "/")
    );
    for wrong in [
        "ftp://host/x",
        "https://",
        "https://user@host/",
        "https://host:port/",
        "host/x",
    ] {
        assert!(parse_url(wrong).is_err(), "{wrong}");
    }
}
