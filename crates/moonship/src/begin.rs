//! `moonship begin`: what a new workspace's Terminal runs first when its
//! project has a setup, such as installing its packages, and then the
//! agent, in the same Terminal. Of several repositories each one's, one
//! after the other, in its own folder. Ours alone, as `moonship chat` is.
//! The agent's arguments, environment, resume data and hooks are exactly as
//! without it: this program becomes the agent.

use crate::chat::SetupPlan;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::Command;

const USAGE: &str = "moonship begin --setup COMMAND --root FOLDER --path FOLDER --name NAME [--setup COMMAND ...] -- PROGRAM [ARGS...]";

pub fn run(args: &[&str]) -> Result<(), String> {
    let at = args.iter().position(|a| *a == "--").ok_or(USAGE)?;
    let (flags, program) = (&args[..at], &args[at + 1..]);
    let mut setups = Vec::new();
    for pair in flags.chunks(2) {
        if !matches!(pair, [flag, value] if SetupPlan::take(&mut setups, flag, value)) {
            return Err(USAGE.into());
        }
    }
    let (first, rest) = program.split_first().ok_or(USAGE)?;
    // The program it becomes, by the name a person knows it by.
    let ours = first.ends_with("/moonship") || *first == "moonship";
    let app = match rest {
        ["exec-agent", "--here", agent, ..] | ["exec-agent", agent, ..] if ours => agent,
        _ => first,
    };
    let app = std::path::Path::new(app).file_name().and_then(|n| n.to_str()).unwrap_or(app).to_owned();
    let title = crate::agents::Agent::named(&app).map_or_else(|| app.clone(), |agent| agent.title().to_owned());
    let setups = SetupPlan::named(setups);
    for (at, setup) in setups.iter().enumerate() {
        // The others wait for it, as the agent does.
        let next = setups.get(at + 1).map_or_else(|| format!("start {title} anyway"), |next| format!("go on with {}", next.repository));
        loop {
            status(&app, "working", &setup.doing());
            let ended = run_setup(setup);
            if ended == Some(0) {
                break;
            }
            status(&app, "error", &setup.failed());
            let mut out = std::io::stdout().lock();
            let _ = write!(out, "\r\n\x1b[1m{}\x1b[0m Press Return to {next}, R to run it again.\r\n", setup.ended(ended));
            let _ = out.flush();
            drop(out);
            if !again() {
                break;
            }
        }
    }
    if !setups.is_empty() {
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

/// Runs the setup with the person's shell, as their own Terminal would
/// (`projects::setup::runner`), in the front of this Terminal as a shell
/// runs a program, so that Control-C ends it and all it started, and this
/// program then asks. How it ended; none when it was stopped. Its command
/// is shown as a shell shows one, after the name of the repository where the
/// work has several.
fn run_setup(setup: &SetupPlan) -> Option<i32> {
    let mut out = std::io::stdout().lock();
    let of = if setup.repository.is_empty() { String::new() } else { format!("{} ", setup.repository) };
    for (k, line) in setup.command.lines().enumerate() {
        let _ = write!(out, "\x1b[2m{} {line}\x1b[0m\r\n", if k == 0 { format!("{of}$") } else { " ".to_owned() });
    }
    let _ = out.flush();
    drop(out);
    let mut command = crate::projects::setup::runner(&setup.command, &setup.root, &setup.path, &setup.name);
    // Control-C is for the setup, never this program, which then asks.
    crate::sys::ignore_interrupt(true);
    let ended = crate::sys::in_front(&mut command).and_then(|mut child| child.wait());
    // A shell that ends leaves the Terminal to none: it is this one's again.
    let _ = crate::sys::foreground(0, crate::sys::own_group());
    match ended {
        Ok(status) if crate::projects::setup::stopped(status) => None,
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
