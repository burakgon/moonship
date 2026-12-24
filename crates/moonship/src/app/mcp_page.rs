//! The page of the MCP servers there are for every agent.

/// Where the page opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Show {
    /// At a server, by its name.
    Server(String),
    /// With the form that adds one.
    Add,
}
