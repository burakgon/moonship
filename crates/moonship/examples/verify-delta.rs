//! Release check only. Rebuild a candidate from the published app using
//! the updater's decoder. The publisher compares and verifies the result.
#![deny(unsafe_code)]

#[path = "../src/update/delta.rs"]
mod delta;
#[allow(dead_code)]
#[path = "../src/sys.rs"]
mod sys;

use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Command;

fn main() -> io::Result<()> {
    let [before, patch, output]: [PathBuf; 3] = std::env::args_os().skip(1).map(PathBuf::from)
        .collect::<Vec<_>>().try_into().expect("expected base app, patch and fresh output directory");
    fs::create_dir(&output)?;
    let copy = output.join("Moonship.app");
    let status = Command::new("/usr/bin/ditto").arg(before).arg(&copy).status()?;
    if !status.success() || fs::metadata(&patch)?.len() > delta::MAX_DOWNLOAD as u64 {
        return Err(io::Error::other("could not stage update"));
    }
    delta::apply(&copy, &fs::read(patch)?)
}
