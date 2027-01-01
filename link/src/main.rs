//! `moonship-link`: holds the one endpoint of this computer. Moonship begins
//! it where a phone or another computer is connected, and ends it where none
//! is; nobody else has to know that it is there.
//!
//! `moonship-link run HOME RUNTIME PROGRAM VERSION`: what it keeps is in HOME,
//! it is asked in RUNTIME, and PROGRAM is the Moonship that does the work of
//! each stream.

#[path = "helper/guests.rs"]
mod guests;
#[path = "helper/home.rs"]
mod home;
#[path = "helper/local.rs"]
mod local;
#[path = "helper/rooms.rs"]
mod rooms;

use guests::Guests;
use home::{Home, Plan};
use local::{Door, Local};
use moonship_link::road::{Road, Settings};
use moonship_link::way::{Name, PORT, is_name};
use rooms::Rooms;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::Notify;

/// The longest that another one takes leave: it waits a while for each other
/// side to have heard it.
const LEAVES: Duration = Duration::from_secs(10);

/// The one that took leave may have its port so much longer.
const LETS_GO: Duration = Duration::from_secs(1);
/// Where another program has the port, how many seconds lie between two looks
/// whether it still has.
const LOOKS: u32 = 5;
/// After so many, ten minutes, it is taken to keep it.
const KEEPS: u32 = 120;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [run, home, runtime, program, version] = words.as_slice() else { return usage() };
    if run != "run" {
        return usage();
    }
    let runtime_folder = PathBuf::from(runtime);
    let built = tokio::runtime::Builder::new_multi_thread().worker_threads(3).enable_all().build();
    let done = built.map_err(|why| why.to_string()).and_then(|threads| {
        let ran = threads.block_on(run_until_told(PathBuf::from(home), runtime_folder, PathBuf::from(program), version.clone()));
        // The key is given back last: whoever has it next finds the port free
        // as well.
        threads.shutdown_timeout(Duration::from_secs(1));
        ran.map(drop)
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("moonship-link: {why}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("moonship-link: Moonship begins this by itself, where a phone or another computer is connected.");
    ExitCode::from(2)
}

/// Holds the endpoint until another one is to take its place. What that one
/// waits for is given back.
async fn run_until_told(home: PathBuf, runtime: PathBuf, program: PathBuf, version: String) -> Result<Option<Home>, String> {
    let folder = home;
    let words = |why: std::io::Error| why.to_string();
    let until = Instant::now() + LEAVES;
    let home = loop {
        if let Some(home) = Home::take(&folder, &version).map_err(words)? {
            break home;
        }
        // Another one has the key, and is asked instead of this one. Where it
        // answers no more it is taking leave, and this one follows it.
        if Door::answers(&runtime) || Instant::now() >= until {
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // While that does not read the router is asked for nothing: a person may
    // have said so.
    let plan = home.plan().unwrap_or(Plan { port: PORT, relay: None, mapper: false, alone: false });
    // Once found on another port than the usual one it stays there: that is
    // where the others look for it.
    let port = home.port();
    let (known, reads) = (port.as_ref().ok().copied().flatten(), port.is_ok());
    let wanted = known.unwrap_or(plan.port);
    let settings = Settings {
        secret: home.secret().map_err(words)?,
        port: to_ask_for(wanted, &plan).await,
        relay: plan.relay.clone(),
        mapper: plan.mapper && !plan.alone,
        alone: plan.alone,
    };
    let guests = folder.join("in");
    let rooms = Rooms::new(Guests::new(guests), program, runtime.join("link-screens"));
    let road = Road::begin(settings, Some(Arc::new(rooms))).await?;
    let taken = wanted != 0 && wanted != road.port();
    if reads && !taken && known != Some(road.port()) {
        home.keep_port(road.port());
    }
    let names = if plan.alone { Vec::new() } else { names(road.port()) };
    let before = AtomicU16::new(if taken { wanted } else { 0 });
    let local = Arc::new(Local { road: road.clone(), names, before, version, leave: Notify::new() });
    let door = Door::open(&runtime).map_err(words)?;
    let told = async {
        let (Ok(mut end), Ok(mut stop)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) else {
            return std::future::pending().await;
        };
        tokio::select! { _ = end.recv() => {}, _ = stop.recv() => {} }
    };
    let look = async {
        let (mut turn, mut kept) = (0_u32, 0_u32);
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            road.sort_out();
            turn += 1;
            // What it stands on is gone, or a person set something else:
            // Moonship begins it anew where it is needed.
            if !home.is_ours() || !door.stands() || turn.is_multiple_of(4) && home.plan().is_some_and(|now| now != plan) {
                return;
            }
            if local.before.load(Ordering::Relaxed) == 0 || !turn.is_multiple_of(LOOKS) {
                continue;
            }
            // Another program had the port as this one began. Whoever is away
            // looks for it there: once it is free it is begun there anew, where
            // that cuts nobody off, or at the latest by the next that begins.
            let free = is_free(wanted, plan.alone);
            if free && road.connected().as_array().is_none_or(Vec::is_empty) {
                return;
            }
            kept = if free { 0 } else { kept + 1 };
            if kept == KEEPS && reads {
                home.keep_port(road.port());
                local.before.store(0, Ordering::Relaxed);
            }
        }
    };
    tokio::select! {
        () = door.serve(local.clone()) => {}
        () = local.leave.notified() => {}
        () = told => {}
        () = look => {}
    }
    drop(door);
    road.close().await;
    Ok(Some(home))
}

/// The port to ask for: the one where everybody looks for this computer, and
/// where another program has that the usual one.
async fn to_ask_for(wanted: u16, plan: &Plan) -> u16 {
    let until = Instant::now() + LETS_GO;
    while wanted != plan.port && !is_free(wanted, plan.alone) {
        if Instant::now() >= until {
            return plan.port;
        }
        tokio::time::sleep(LETS_GO / 20).await;
    }
    wanted
}

/// Whether no program has this port now.
fn is_free(port: u16, alone: bool) -> bool {
    UdpSocket::bind((if alone { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }, port)).is_ok()
}

/// What this computer is called in its own network, where a name leads to it
/// with no server that knows it: by that it is found after its address
/// changed.
fn names(port: u16) -> Vec<Name> {
    let said = |program: &str, words: &[&str]| {
        let said = Command::new(program).args(words).output().ok()?;
        Some(String::from_utf8(said.stdout).ok()?.trim().to_owned())
    };
    let name = if cfg!(target_os = "macos") {
        said("/usr/sbin/scutil", &["--get", "LocalHostName"])
    } else {
        std::fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|name| name.trim().to_owned())
    };
    let name = name.map(|name| name.split('.').next().unwrap_or_default().to_owned());
    name.filter(|name| is_name(name) && name != "localhost").map(|name| (format!("{name}.local"), port)).into_iter().collect()
}
