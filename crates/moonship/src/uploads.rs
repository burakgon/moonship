//! Files a person sends to a computer for an agent there: with the first
//! words of a new workspace, or dropped into one of its Terminals from a
//! window of another computer. The same limits hold as for a chat's own
//! files.

/// The largest file, and the most that go with one message.
pub const FILE_MAX: u64 = 50 << 20;
pub const MOST: usize = 20;
