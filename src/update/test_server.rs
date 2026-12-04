//! A web server on this machine for the updater's tests: each path's answer, as many requests as come;
//! any other path is answered 404.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

/// The server started: its address (`http://127.0.0.1:<port>`), `routes` the paths and their bodies.
pub fn serve(routes: Vec<(String, Vec<u8>)>) -> String {
    let answers = (routes.into_iter())
        .map(|(path, body)| (path, "200 OK", body))
        .collect();
    serve_answers(answers)
}

/// The server started with each path's status line (`403 Forbidden`) besides its body.
pub fn serve_answers(routes: Vec<(String, &'static str, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let path = first.split(' ').nth(1).unwrap_or_default();
            let found = routes.iter().find(|(route, _, _)| route == path);
            let (status, body) = match found {
                Some((_, status, body)) => (*status, body.as_slice()),
                None => ("404 Not Found", b"none".as_slice()),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    address
}
