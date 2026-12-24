//! The try of a server: started, or asked at its address, once as a person
//! presses for it, for its tools or for why it does not answer.

use super::{Server, Tried};

/// Tries `server` and ends whatever it began. A minute at most.
pub fn tried(server: &Server) -> Result<Tried, String> {
    Err(format!("Moonship cannot try {} yet.", server.name))
}
