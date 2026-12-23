//! The fence, in a process of its own: once shut, nothing opens, nothing
//! starts, and pictures are still made.
#[test]
fn a_program_shut_off_opens_and_starts_nothing_and_still_draws() {
    let ask = r##"{"id":7,"what":"diagram","text":"flowchart LR\n  App --> Core","dark":true,"paper":"0b0b0c","ink":"e8e8ed","accent":"4f7dff"}"##;
    let here = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener");
    let door = here.local_addr().expect("its address");
    // One name, for it stays behind: nothing is deleted from within.
    let own = std::env::temp_dir().join("moonship-draw-fence");
    std::fs::write(&own, "x").expect("a file of its own");
    assert!(std::fs::read("/etc/hosts").is_ok() && std::net::TcpStream::connect(door).is_ok(), "open before");

    assert!(moonship_draw::fence::close());

    assert!(std::fs::read("/etc/hosts").is_err(), "a file opened");
    assert!(std::fs::write(&own, "y").is_err(), "a file was written");
    assert!(std::fs::remove_file(&own).is_err(), "a file was deleted");
    assert!(std::fs::create_dir(own.with_extension("folder")).is_err(), "a folder was made");
    assert!(std::net::TcpStream::connect(door).is_err(), "a connection opened");
    assert!(std::process::Command::new("/bin/sh").arg("-c").arg("true").status().is_err(), "a program started");
    let said = moonship_draw::answer(ask);
    assert!(said.contains(r#""kind":"flowchart""#) && said.contains(r#""id":7"#), "{said}");
}
