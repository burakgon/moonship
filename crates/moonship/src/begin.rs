//! `moonship begin`: what a new workspace's Terminal runs first when its
//! project has a setup, such as installing its packages, and then the
//! agent, in the same Terminal. Ours alone, as `moonship chat` is. The
//! agent's arguments, environment, resume data and hooks are exactly as
//! without it: this program becomes the agent.

use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

const USAGE: &str = "moonship begin --setup COMMAND --root FOLDER --path FOLDER --name NAME -- PROGRAM [ARGS...]";

struct Setup<'a> {
    command: &'a str,
    root: &'a str,
    path: &'a str,
    name: &'a str,
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let at = args.iter().position(|a| *a == "--").ok_or(USAGE)?;
    let (flags, program) = (&args[..at], &args[at + 1..]);
    let mut setup = Setup { command: "", root: "", path: "", name: "" };
    for pair in flags.chunks(2) {
        match pair {
            ["--setup", v] => setup.command = v,
            ["--root", v] => setup.root = v,
            ["--path", v] => setup.path = v,
            ["--name", v] => setup.name = v,
            _ => return Err(USAGE.into()),
        }
    }
    let (first, rest) = program.split_first().ok_or(USAGE)?;
    // The program it becomes, by the name a person knows it by.
    let ours = first.ends_with("/moonship") || *first == "moonship";
    let app = match rest {
        ["exec-agent", agent, ..] if ours => agent,
        _ => first,
    };
    let app = std::path::Path::new(app).file_name().and_then(|n| n.to_str()).unwrap_or(app).to_owned();
    let title = crate::agents::Agent::named(&app).map_or_else(|| app.clone(), |agent| agent.title().to_owned());
    if !setup.command.trim().is_empty() {
        loop {
            status(&app, "working", &format!("Setting up: {}", crate::projects::setup::short(setup.command)));
            let ended = run_setup(&setup);
            if ended == Some(0) {
                break;
            }
            status(&app, "error", "Setup failed");
            let said = match ended {
                Some(code) => format!("Setup ended with {code}."),
                None => "Setup was stopped.".to_owned(),
            };
            let mut out = std::io::stdout().lock();
            let _ = write!(out, "\r\n\x1b[1m{said}\x1b[0m Press Return to start {title} anyway, R to run it again.\r\n");
            let _ = out.flush();
            drop(out);
            if !again() {
                break;
            }
        }
        status(&app, "idle", "");
    }
    crate::sys::ignore_interrupt(false);
    let error = Command::new(first).args(rest).exec();
    Err(format!("Could not start {title}. {error}"))
}

/// Says what this Terminal does now, as programs in it say their Status
/// (OSC 7501): the row of the workspace shows it.
fn status(app: &str, state: &str, msg: &str) {
    let app: String = app.chars().filter(|c| c.is_ascii_alphanumeric() || "_.+-".contains(*c)).take(32).collect();
    let msg = crate::resume::encoded(msg.chars().take(200).collect::<String>().as_bytes());
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "\x1b]7501;state={state}:app={app}:msg={msg}\x1b\\");
    let _ = out.flush();
}

/// Runs the setup with the person's shell, as the Terminal would, in the
/// workspace, its input nothing, so that what is typed meanwhile waits for
/// the agent. How it ended; none when a signal ended it.
fn run_setup(setup: &Setup<'_>) -> Option<i32> {
    let mut out = std::io::stdout().lock();
    for (k, line) in setup.command.lines().enumerate() {
        let _ = write!(out, "\x1b[2m{} {line}\x1b[0m\r\n", if k == 0 { "$" } else { " " });
    }
    let _ = out.flush();
    drop(out);
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/sh".into());
    let mut command = Command::new(shell);
    command.arg("-lc").arg(setup.command).stdin(Stdio::null());
    for (name, value) in [
        ("MOONSHIP_PROJECT_ROOT", setup.root),
        ("MOONSHIP_WORKSPACE_PATH", setup.path),
        ("MOONSHIP_WORKSPACE_NAME", setup.name),
        ("CONDUCTOR_ROOT_PATH", setup.root),
        ("CONDUCTOR_WORKSPACE_PATH", setup.path),
        ("CONDUCTOR_WORKSPACE_NAME", setup.name),
        ("ORCA_ROOT_PATH", setup.root),
        ("ORCA_WORKTREE_PATH", setup.path),
        ("ROOT_WORKTREE_PATH", setup.root),
        ("T3CODE_PROJECT_ROOT", setup.root),
        ("T3CODE_WORKTREE_PATH", setup.path),
    ] {
        command.env(name, value);
    }
    // Control-C ends the setup, not this program, which then asks.
    crate::sys::ignore_interrupt(true);
    crate::sys::interrupt_in_child(&mut command);
    match command.status() {
        Ok(status) => status.code(),
        Err(e) => {
            eprintln!("moonship: cannot run the setup: {e}");
            Some(127)
        }
    }
}

/// Whether to run the setup again: R; Return starts the agent anyway.
fn again() -> bool {
    let raw = crate::sys::RawMode::enter(0).ok();
    let mut byte = [0u8; 1];
    let answer = loop {
        match std::io::stdin().read(&mut byte) {
            Ok(1) => match byte[0] {
                b'r' | b'R' => break true,
                b'\r' | b'\n' => break false,
                _ => {}
            },
            // Nothing more can be typed: start it.
            _ => break false,
        }
    };
    drop(raw);
    answer
}
