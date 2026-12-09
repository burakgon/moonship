//! The byte-level state machine every DEC-compatible terminal shares, after
//! Paul Williams' description at <https://vt100.net/emu/dec_ansi_parser>. It
//! only splits bytes into actions; what an action means is the screen's job.

/// The most parameters one sequence may carry; any beyond are ignored.
pub const MAX_PARAMS: usize = 16;

/// What the parser found in the byte stream.
pub trait Actions {
    fn print(&mut self, c: char);
    fn execute(&mut self, control: u8);
    fn csi(&mut self, seq: &Csi, action: u8);
}

/// A complete control sequence: `ESC [`, optional private marker,
/// parameters, intermediates, then the final byte given separately.
#[derive(Debug, Default)]
pub struct Csi {
    pub private: Option<u8>,
    params: [u16; MAX_PARAMS],
    len: usize,
}

impl Csi {
    /// Parameter `i`, or `default` when it was left out or given as 0.
    pub fn param(&self, i: usize, default: u16) -> u16 {
        match self.params.get(i) {
            Some(&p) if i < self.len && p != 0 => p,
            _ => default,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Ground,
    Escape,
    CsiEntry,
    CsiParam,
    CsiIgnore,
}

#[derive(Debug)]
pub struct Parser {
    state: State,
    csi: Csi,
}

impl Default for Parser {
    fn default() -> Self {
        Self { state: State::Ground, csi: Csi::default() }
    }
}

impl Parser {
    pub fn advance(&mut self, byte: u8, actions: &mut impl Actions) {
        // These act the same in every state.
        match byte {
            0x18 | 0x1a => return self.state = State::Ground, // CAN, SUB: abandon the sequence
            0x1b => return self.state = State::Escape,
            _ => {}
        }
        match self.state {
            State::Ground => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x7f => {}
                _ => actions.print(byte as char),
            },
            State::Escape => match byte {
                b'[' => {
                    self.csi = Csi::default();
                    self.state = State::CsiEntry;
                }
                0x00..=0x1f => actions.execute(byte),
                _ => self.state = State::Ground,
            },
            State::CsiEntry | State::CsiParam => match byte {
                0x00..=0x1f => actions.execute(byte),
                b'0'..=b'9' => {
                    self.state = State::CsiParam;
                    let csi = &mut self.csi;
                    if csi.len == 0 {
                        csi.len = 1;
                    }
                    if let Some(p) = csi.params.get_mut(csi.len - 1) {
                        *p = p.saturating_mul(10).saturating_add(u16::from(byte - b'0'));
                    }
                }
                b';' => {
                    self.state = State::CsiParam;
                    let csi = &mut self.csi;
                    // A leading `;` means an omitted first parameter.
                    csi.len = (csi.len.max(1) + 1).min(MAX_PARAMS + 1);
                }
                0x3c..=0x3f if self.state == State::CsiEntry => {
                    self.csi.private = Some(byte);
                    self.state = State::CsiParam;
                }
                0x40..=0x7e => {
                    actions.csi(&self.csi, byte);
                    self.state = State::Ground;
                }
                _ => self.state = State::CsiIgnore,
            },
            State::CsiIgnore => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x40..=0x7e => self.state = State::Ground,
                _ => {}
            },
        }
    }
}
