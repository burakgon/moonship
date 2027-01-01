//! The number of this Moonship, as a literal: `version!()` is "0.61.0", within `concat!` too.
//!
//! No package of the workspace has it. Cargo gives a package with another number another name, and
//! compiles it from nothing with all that stands on it: 96 seconds for every version, where 18 do
//! (1 January 2027). `tools/version.py` writes it here and in the workspace's Cargo.toml.
macro_rules! version {
    () => {
        "0.61.0" // version
    };
}
