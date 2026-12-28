use std::io::{Read, Write};

use serde_json::json;

use super::*;
use crate::agent::tests::Counter;

/// All that comes back for what is sent, until the server or `last` ends it.
fn told(server: &Server, sent: &str) -> String {
    let mut caller = TcpStream::connect(server.address).unwrap();
    caller.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    caller.write_all(sent.as_bytes()).unwrap();
    caller.shutdown(std::net::Shutdown::Write).unwrap();
    let mut back = String::new();
    caller.read_to_string(&mut back).unwrap();
    back
}

fn post(allowed: &str, body: &str) -> String {
    let length = body.len();
    format!("POST / HTTP/1.1\r\nHost: here\r\nauthorization: {allowed}\r\nContent-Length: {length}\r\n\r\n{body}")
}

#[test]
fn whoever_has_the_key_can_use_the_tools_and_nobody_else() {
    let server = Server::start(Arc::new(Counter)).unwrap();
    let ask = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call",
                      "params": { "name": "count", "arguments": { "what": "vias" } } });
    let back = told(&server, &post(&server.allowed(), &ask.to_string()));
    assert!(
        back.starts_with("HTTP/1.1 200 OK\r\n") && back.contains("vias: 183"),
        "{back}"
    );
    for wrong in ["", "Bearer ", "Bearer 1234"] {
        let back = told(&server, &post(wrong, &ask.to_string()));
        assert!(back.starts_with("HTTP/1.1 401 ") && !back.contains("183"), "{back}");
    }
    let other = Server::start(Arc::new(Counter)).unwrap();
    let back = told(&server, &post(&other.allowed(), &ask.to_string()));
    assert!(back.starts_with("HTTP/1.1 401 "), "each has a key of its own");
    assert!(server.address.ip().is_loopback());
}

#[test]
fn one_caller_can_ask_again_and_again() {
    let server = Server::start(Arc::new(Counter)).unwrap();
    let list = post(&server.allowed(), r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let tells = post(
        &server.allowed(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    let odd = post(&server.allowed(), "{");
    let stream = format!("GET / HTTP/1.1\r\nAuthorization: {}\r\n\r\n", server.allowed());
    let back = told(&server, &[list.as_str(), &tells, &odd, &stream, &list].concat());
    let codes: Vec<&str> = back.split("HTTP/1.1 ").skip(1).map(|one| &one[..3]).collect();
    assert_eq!(codes, ["200", "202", "400", "405", "200"], "{back}");
}

#[test]
fn what_is_no_request_ends_the_call_and_not_the_server() {
    let server = Server::start(Arc::new(Counter)).unwrap();
    let allowed = server.allowed();
    let endless = format!("POST / HTTP/1.1\r\nX: {}", "x".repeat(100_000));
    let long = format!("POST / HTTP/1.1\r\nAuthorization: {allowed}\r\nContent-Length: 99999999999\r\n\r\n");
    let pieces = format!("POST / HTTP/1.1\r\nAuthorization: {allowed}\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n");
    for odd in ["\u{1}\r\n\r\n", "POST / HTTP/1.1\r\nno colon\r\n\r\n", &long, &pieces] {
        assert!(!told(&server, odd).contains("200 OK"), "{odd}");
    }
    let mut caller = TcpStream::connect(server.address).unwrap();
    // It may hang up before it has been sent all of it.
    let _ = caller.write_all(endless.as_bytes());
    let ping = post(&allowed, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#);
    assert!(told(&server, &ping).contains("200 OK"));
}

#[test]
fn it_ends_with_the_conversation() {
    let server = Server::start(Arc::new(Counter)).unwrap();
    let address = server.address;
    drop(server);
    let is_gone = || TcpStream::connect(address).is_err();
    assert!((0..100).any(|_| is_gone() || {
        thread::sleep(Duration::from_millis(20));
        false
    }));
}
