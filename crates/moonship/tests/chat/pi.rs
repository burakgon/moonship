//! A chat with Pi over its RPC, through a stand-in (`pi.pl`). Pi is not
//! offered until a real turn has run.
use super::claude::{quiet, send};
use super::*;

#[test]
fn pi_streams_back_its_tools_and_stops_and_is_not_offered_until_proven() {
    let ms = Moonship::with_agents();
    let out = ms.run(&["chat", "--agent", "pi"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("once a real turn has run"), "{out:?}");
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "pi", "--unproven"]);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let message = send(&mut client, "tool and words");
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""id":"{message}""#)) && turn.contains(r#""state":"sent""#), "{turn}");
    assert!(turn.contains(r#""title":"Ran""#) && turn.contains(r#""what":"ls""#) && turn.contains("You said: tool and words"), "{turn}");
    send(&mut client, "wait now");
    client.until(|l| l.contains(r#""text":"Working""#));
    let stopped = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
    assert!(stopped.contains(r#""end":"stopped""#), "{stopped}");
    let log = std::fs::read_to_string(ms.dir.join("home/pi.log")).unwrap();
    assert!(log.contains("got clear_queue") && log.contains("got abort"), "{log}");
}
