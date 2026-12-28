//! What the person is to do outside the conversation, as its agent says it:
//! told in the chat until they say Done, which wakes the agent, until the
//! agent says so or until its program is gone.
use super::claude::{STAND_IN, send};
use super::follow::say;
use super::joined::turn;
use super::own::{chat, stand_in};
use super::secret::{begins, said};
use super::*;

/// What `path` holds once `wanted` is in it.
fn written(path: &std::path::Path, wanted: &str) -> String {
    let deadline = patience();
    loop {
        let said = std::fs::read_to_string(path).unwrap_or_default();
        if said.contains(wanted) {
            return said;
        }
        assert!(Instant::now() < deadline, "no {wanted}: {said}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The next state that says that something waits, in the words `wanted`.
fn waits(client: &mut Client, wanted: &str) -> String {
    client.until(|line| line.contains(r#""state":{"#) && line.contains(r#""waits":["#) && line.contains(wanted)).pop().unwrap()
}

/// The next state in which nothing waits any more.
fn none_waits(client: &mut Client) {
    client.until(|line| line.contains(r#""state":{"#) && !line.contains(r#""waits":"#));
}

#[test]
fn done_wakes_the_agent_that_waits_for_what_the_person_does_elsewhere() {
    let ms = agents();
    stand_in(&ms);
    // The server that runs what every Codex runs was started for another.
    let (_, mut other, _) = chat(&ms, &[]);
    send(&mut other, "hello");
    turn(&mut other, "done");
    let (id, mut client, _) = chat(&ms, &[]);
    send(&mut client, "hello");
    turn(&mut client, "done");
    let go = ms.dir.join("go");
    let opens = "moonship signal open form-742 --says 'Sign in at App Store Connect' --url https://appstoreconnect.apple.com";
    let waits_for = |seconds: u32| format!("moonship signal wait form-742 {seconds}; echo \"exit $?\"");
    begins(&mut client, &format!("{opens}; until [ -e '{}' ]; do sleep 0.05; done; moonship signal open form-742 --says 'Sign in and accept the terms'; {}; {}; {opens}; echo \"exit $?\"", go.display(), waits_for(1), waits_for(60)));
    let told = waits(&mut client, "form-742");
    assert!(told.contains(r#""waits":[{"id":"form-742","says":"Sign in at App Store Connect","since":"#) && told.contains(r#","url":"https://appstoreconnect.apple.com"}]"#), "{told}");
    let row = ms.ok(&["agents", "--json"]);
    assert!(row.contains(r#""openAsyncQuestions":1"#), "{row}");
    // One that comes now is told it, too; the chat beside it says nothing.
    let hello = r#"{"hello":1,"app":"test","last":0}"#;
    assert!(Client::hello(&ms, &id, hello).1.join("\n").contains(r#""waits":[{"id":"form-742""#));
    assert!(!other.ask(r#"{"do":"draft","text":"x"}"#).contains("form-742"));
    // Said again in other words it is the same.
    std::fs::write(go, "").unwrap();
    waits(&mut client, "accept the terms");
    // No program says that a person did it.
    let line = format!("{{ printf '%s\\n' '{hello}' '{{\"key\":\"k1\",\"do\":\"waited\",\"id\":\"form-742\"}}'; sleep 2; }} | moonship chat connect {id} | grep -o '\"re\":\"k1\",\"error\":\"[^\"]*'; echo over; sleep 300");
    let elsewhere = ms.open(&["sh", "-c", &line]);
    ms.wait_for_screen(&elsewhere, |rows| rows.contains(&"over"));
    assert!(ms.ok(&["read", &elsewhere]).replace('\n', "").contains("may read, send and stop"));
    assert!(Client::hello(&ms, &id, hello).1.join("\n").contains("accept the terms"));
    assert!(client.ask(r#"{"do":"waited","id":"form-742"}"#).contains(r#""ok":true"#));
    // The agent hears it, and one that is over is opened no more.
    assert_eq!(said(&mut client), ["timed out", "exit 4", "done", "exit 0", "moonship: form-742 is over already: open another, with an id of its own", "exit 1"]);
    assert!(!Client::hello(&ms, &id, hello).1.join("\n").contains(r#""waits":"#));
    // A second press is no fault.
    assert!(client.ask(r#"{"do":"waited","id":"form-742"}"#).contains(r#""ok":true"#));
}

/// What a program in the Terminal of an agent's own program says stands in
/// the chat over it, and goes as the agent says so, or with the program that
/// said it.
#[test]
fn what_waits_ends_as_the_agent_says_so_and_with_its_program() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let (woke, next) = (ms.dir.join("woke"), ms.dir.join("next"));
    // A program of its own beside Claude Code: a shell is none that says it.
    write_program(&ms.dir.join("bin/form"), "#!/usr/bin/perl\nmy ($path, $next) = @ARGV; sub does { system '/bin/sh', '-c', @_ }\nsub comes { until (-e \"$next-$_[0]\") { select undef, undef, undef, 0.05 } }\ncomes('1'); does(\"moonship signal open code --says 'Type the code from your phone'; { moonship signal wait code 60; echo \\\"ended \\$?\\\"; } > '$path' 2>&1 &\");\ncomes('2'); does('moonship signal resolve code');\ncomes('3'); does(\"moonship signal open page --says 'Allow it in the browser'\");\ncomes('4');\n".as_bytes());
    let id = ms.open(&["sh", "-c", &format!("form '{}' '{}' > /dev/null 2>&1 & exec claude", woke.display(), next.display())]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    let (mut client, _) = Client::reach(&ms, &id);
    let step = |n: usize| std::fs::write(format!("{}-{n}", next.display()), "").unwrap();
    step(1);
    waits(&mut client, r#""says":"Type the code from your phone""#);
    step(2);
    none_waits(&mut client);
    assert_eq!(written(&woke, "ended"), "resolved\nended 0\n");
    step(3);
    waits(&mut client, "Allow it in the browser");
    step(4);
    none_waits(&mut client);
}
