use super::*;

#[test]
fn notifications_do_not_invoke_tools_and_errors_preserve_the_next_frame() {
    let mut bytes = vec![b'x'; MAX_LINE + 40];
    bytes.extend_from_slice(b"\n\xff\n");
    bytes.extend_from_slice(
        br#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"moonship_ask","arguments":{}}}
{"jsonrpc":"2.0","id":"one","method":"ping"}
{"jsonrpc":"2.0","id":2,"method":"ping","id":3}
{"jsonrpc":"2.0","id":4,"method":"ping"}
"#,
    );
    let mut out = vec![];
    serve(bytes.as_slice(), &mut out, Access::default()).unwrap();
    let reply = String::from_utf8(out).unwrap();
    assert_eq!(reply.lines().count(), 5);
    assert_eq!(reply.matches("-32700").count(), 3);
    assert!(reply.contains(r#""id":"one""#));
    assert!(
        reply
            .lines()
            .last()
            .unwrap()
            .contains(r#""id":4,"result":{}"#)
    );
}

#[test]
fn modern_requests_need_no_session_and_negotiate_per_call() {
    let mut session = Session::default();
    let call = |method: &str, version: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":"abc","method":"{method}","params":{{"_meta":{{"{VERSION}":"{version}","{CAPS}":{{}}}}}}}}"#
        )
    };
    for name in ["server/discover", "tools/list"] {
        let reply = session.handle(call(name, MODERN).as_bytes()).unwrap();
        let data = json::parse(&reply).unwrap();
        let result = data.get("result").unwrap();
        assert_eq!(result.get("resultType").unwrap().as_str(), Some("complete"));
        assert!(reply.contains("io.modelcontextprotocol/serverInfo"));
        if name == "server/discover" {
            assert!(reply.contains("supportedVersions") && reply.contains("private"));
        }
    }
    let wrong = session
        .handle(call("tools/call", "2099-05-06").as_bytes())
        .unwrap();
    assert!(json::parse(&wrong).is_some() && wrong.contains("-32022") && wrong.contains(MODERN));
    assert!(!session.ready);
    let invalid = session
        .handle(
            call("tools/list", MODERN)
                .replace(&format!(r#","{CAPS}":{{}}"#), "")
                .as_bytes(),
        )
        .unwrap();
    assert!(invalid.contains("-32602"));
}

#[test]
fn duplicate_fields_are_rejected_even_after_a_large_prefix() {
    let data = (0..10000)
        .map(|i| format!(r#""f{i}":{i}"#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(json::parse(&format!("{{{data}}}")).is_some());
    for n in [0, 15, 16, 9999] {
        assert!(json::parse(&format!(r#"{{{data},"f{n}":0}}"#)).is_none());
    }
}

#[test]
fn modern_and_legacy_requests_do_not_inherit_authority_from_each_other() {
    let mut session = Session::default();
    let mut handle = |msg: &str| {
        let out = session.handle(msg.as_bytes()).unwrap();
        assert!(json::parse(&out).is_some(), "{out}");
        out
    };
    assert!(handle(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"moonship_ask","arguments":{}}}"#).contains("-32600"));
    assert!(handle(r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-03-26","clientInfo":{"name":"test","version":"1"},"capabilities":{}}}"#).contains("2025-03-26"));
    assert!(handle(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#).contains("-32600"));
    assert!(handle(r#"{"jsonrpc":"2.0","id":4,"method":"ping","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}"#).contains("-32601"));
    assert!(handle(r#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#).contains(r#""result":{}"#));
}
