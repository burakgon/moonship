//! The byte-level state machine every DEC-compatible terminal shares, after
//! Paul Williams' description at <https://vt100.net/emu/dec_ansi_parser>. It
//! only splits bytes into actions; what an action means is the screen's job.

/// The most parameters one sequence may carry; any beyond are ignored.
pub const MAX_PARAMS: usize = 32;

/// The longest string an OSC, DCS or APC may carry. A longer one is read to
/// its end and dropped whole.
pub const STRING_MAX: usize = 1 << 20;

/// Stands for the intermediates of an escape sequence that has more than
/// one: no sequence this engine knows, so it is read to its end and ignored.
const TWO_INTERMEDIATES: u8 = 0x7f;

/// What the parser found in the byte stream.
pub trait Actions {
    fn print(&mut self, c: char);
    fn execute(&mut self, control: u8);
    fn csi(&mut self, seq: &Csi, action: u8);
    /// An escape sequence: `ESC`, an optional intermediate, a final byte.
    fn esc(&mut self, intermediate: Option<u8>, action: u8);
    /// An operating system command, `ESC ]`, ended by BEL when `bell` is
    /// set and by ST otherwise.
    fn osc(&mut self, data: &[u8], bell: bool);
    /// A device control string: `ESC P`, a header like a control
    /// sequence's with the final byte `action`, then data up to ST.
    fn dcs(&mut self, header: &Csi, action: u8, data: &[u8]);
    /// An application program command, `ESC _`, up to ST.
    fn apc(&mut self, data: &[u8]);
}

/// A complete control sequence: `ESC [`, optional private marker,
/// parameters, intermediates, then the final byte given separately.
#[derive(Debug, Default)]
pub struct Csi {
    pub private: Option<u8>,
    /// The byte between the parameters and the final byte, as the space in
    /// DECSCUSR or the `$` in DECRQM.
    pub intermediate: Option<u8>,
    params: [u16; MAX_PARAMS],
    len: usize,
    /// Bit `i` is set when parameter `i` followed a colon: a sub-parameter
    /// of the one before it (ITU T.416).
    sub: u32,
}

impl Csi {
    /// Parameters of an SGR sequence already known to contain only
    /// digits and separators.
    pub(crate) fn from_params(bytes: &[u8]) -> Self {
        let mut seq = Self::default();
        for &byte in bytes {
            seq.push_param(byte);
        }
        seq
    }

    /// Takes a digit or separator of a header's parameters.
    fn push_param(&mut self, byte: u8) {
        if byte.is_ascii_digit() {
            if self.len == 0 {
                self.len = 1;
            }
            if let Some(p) = self.params.get_mut(self.len - 1) {
                *p = p.saturating_mul(10).saturating_add(u16::from(byte - b'0'));
            }
        } else {
            // A leading separator means an omitted first parameter.
            self.len = (self.len.max(1) + 1).min(MAX_PARAMS + 1);
            if byte == b':' && self.len <= MAX_PARAMS {
                self.sub |= 1 << (self.len - 1);
            }
        }
    }

    /// How many parameters the sequence carries, at most `MAX_PARAMS`.
    pub fn len(&self) -> usize {
        self.len.min(MAX_PARAMS)
    }

    /// Parameter `i` as given: 0 when it was left out.
    pub fn get(&self, i: usize) -> u16 {
        if i < self.len() { self.params[i] } else { 0 }
    }

    /// Whether parameter `i` is a sub-parameter of the one before it.
    pub fn is_sub(&self, i: usize) -> bool {
        i < self.len() && self.sub & 1 << i != 0
    }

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
    EscapeIntermediate,
    CsiEntry,
    CsiParam,
    CsiIntermediate,
    CsiIgnore,
    OscString,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsPassthrough,
    DcsIgnore,
    ApcString,
    /// SOS or PM, by the byte that began it: strings no terminal acts on.
    Unread(u8),
}

#[derive(Debug)]
pub struct Parser {
    state: State,
    /// The header of a control sequence or device control string.
    csi: Csi,
    utf8: Utf8,
    /// The intermediate of the escape sequence under way.
    intermediate: Option<u8>,
    /// The data of the string under way.
    string: Vec<u8>,
    /// The string under way grew past `STRING_MAX`.
    overflow: bool,
    /// The final byte of the device control string's header.
    dcs_action: u8,
}

impl Default for Parser {
    fn default() -> Self {
        Self {
            state: State::Ground,
            csi: Csi::default(),
            utf8: Utf8::default(),
            intermediate: None,
            string: Vec::new(),
            overflow: false,
            dcs_action: 0,
        }
    }
}

impl Parser {
    /// Bytes that bring a new parser to this one's state: the character or
    /// sequence it is in the middle of, in a canonical form. Together with
    /// a screen's own state they make a snapshot exact at any byte.
    pub fn pending(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self.state {
            State::Ground => out.extend_from_slice(&self.utf8.bytes[..self.utf8.len]),
            State::Escape => out.push(0x1b),
            State::EscapeIntermediate => match self.intermediate {
                Some(TWO_INTERMEDIATES) => out.extend_from_slice(b"\x1b  "),
                intermediate => out.extend([0x1b].into_iter().chain(intermediate)),
            },
            State::CsiEntry | State::CsiParam | State::CsiIntermediate => {
                out.extend_from_slice(b"\x1b[");
                self.write_header(&mut out);
            }
            // A private marker where none may stand.
            State::CsiIgnore => out.extend_from_slice(b"\x1b[<<"),
            State::OscString => {
                out.extend_from_slice(b"\x1b]");
                self.write_string(&mut out);
            }
            State::DcsEntry | State::DcsParam | State::DcsIntermediate => {
                out.extend_from_slice(b"\x1bP");
                self.write_header(&mut out);
            }
            State::DcsPassthrough => {
                out.extend_from_slice(b"\x1bP");
                self.write_header(&mut out);
                out.push(self.dcs_action);
                self.write_string(&mut out);
            }
            State::DcsIgnore => out.extend_from_slice(b"\x1bP<<"),
            State::ApcString => {
                out.extend_from_slice(b"\x1b_");
                self.write_string(&mut out);
            }
            State::Unread(introducer) => out.extend_from_slice(&[0x1b, introducer]),
        }
        out
    }

    fn write_header(&self, out: &mut Vec<u8>) {
        let csi = &self.csi;
        out.extend(csi.private);
        for (i, p) in csi.params.iter().take(csi.len.min(MAX_PARAMS)).enumerate() {
            if i > 0 {
                out.push(if csi.is_sub(i) { b':' } else { b';' });
            }
            out.extend_from_slice(p.to_string().as_bytes());
        }
        if csi.len > MAX_PARAMS {
            out.push(b';');
        }
        out.extend(csi.intermediate);
    }

    fn write_string(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.string);
        if self.overflow {
            // One byte past the limit is as good as any number.
            out.push(b'x');
        }
    }

    fn collect(&mut self, byte: u8) {
        if self.string.len() < STRING_MAX {
            self.string.push(byte);
        } else {
            self.overflow = true;
        }
    }

    /// Hands the string just ended to `actions`, unless it grew too long.
    fn end_string(&mut self, actions: &mut impl Actions, bell: bool) {
        if !self.overflow {
            match self.state {
                State::OscString => actions.osc(&self.string, bell),
                State::DcsPassthrough => actions.dcs(&self.csi, self.dcs_action, &self.string),
                State::ApcString => actions.apc(&self.string),
                _ => {}
            }
        }
        self.drop_string();
    }

    fn drop_string(&mut self) {
        self.string.clear();
        self.overflow = false;
        // A large string's memory goes back once it is done.
        if self.string.capacity() > 4096 {
            self.string = Vec::new();
        }
    }

    /// Takes the start of `bytes` that a string under way, an OSC's or an
    /// APC's, collects as it is, a byte at a time as `advance` would: every
    /// byte from a space up. Returns how many it took: none in any other
    /// state.
    pub fn collect_run(&mut self, bytes: &[u8]) -> usize {
        if !matches!(self.state, State::OscString | State::ApcString) {
            return 0;
        }
        let run = bytes.iter().position(|&b| b < 0x20).unwrap_or(bytes.len());
        let room = STRING_MAX.saturating_sub(self.string.len());
        self.string.extend_from_slice(&bytes[..run.min(room)]);
        self.overflow |= run > room;
        run
    }

    /// Whether a printable ASCII byte would be printed as it is: no
    /// sequence, string or character is under way.
    pub fn in_ground(&self) -> bool {
        self.state == State::Ground && self.utf8.remaining == 0
    }

    pub fn advance(&mut self, byte: u8, actions: &mut impl Actions) {
        // Text is UTF-8: bytes above ASCII are never C1 controls.
        if self.state == State::Ground && (byte >= 0x80 || self.utf8.remaining > 0) {
            match self.utf8.push(byte) {
                Decoded::Pending => return,
                Decoded::Char(c) => return actions.print(c),
                Decoded::Invalid => return actions.print(char::REPLACEMENT_CHARACTER),
                // The byte did not belong to the character before it: that
                // character becomes one replacement, and the byte is read anew.
                Decoded::Interrupted => {
                    actions.print(char::REPLACEMENT_CHARACTER);
                    if byte >= 0x80 {
                        return self.advance(byte, actions);
                    }
                }
            }
        }
        // These act the same in every state.
        match byte {
            // CAN, SUB: abandon the sequence or string.
            0x18 | 0x1a => {
                self.drop_string();
                return self.state = State::Ground;
            }
            // Ends a string, as the first byte of ST or of anything else.
            0x1b => {
                self.end_string(actions, false);
                return self.state = State::Escape;
            }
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
                b']' => self.state = State::OscString,
                b'P' => {
                    self.csi = Csi::default();
                    self.state = State::DcsEntry;
                }
                b'_' => self.state = State::ApcString,
                b'X' | b'^' => self.state = State::Unread(byte),
                0x00..=0x1f => actions.execute(byte),
                0x20..=0x2f => {
                    self.intermediate = Some(byte);
                    self.state = State::EscapeIntermediate;
                }
                0x30..=0x7e => {
                    self.state = State::Ground;
                    actions.esc(None, byte);
                }
                _ => self.state = State::Ground,
            },
            State::EscapeIntermediate => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x20..=0x2f => self.intermediate = Some(TWO_INTERMEDIATES),
                0x30..=0x7e => {
                    self.state = State::Ground;
                    if self.intermediate != Some(TWO_INTERMEDIATES) {
                        actions.esc(self.intermediate, byte);
                    }
                }
                _ => self.state = State::Ground,
            },
            State::CsiEntry | State::CsiParam => match byte {
                0x00..=0x1f => actions.execute(byte),
                b'0'..=b';' => {
                    self.state = State::CsiParam;
                    self.csi.push_param(byte);
                }
                0x3c..=0x3f if self.state == State::CsiEntry => {
                    self.csi.private = Some(byte);
                    self.state = State::CsiParam;
                }
                0x20..=0x2f => {
                    self.csi.intermediate = Some(byte);
                    self.state = State::CsiIntermediate;
                }
                0x40..=0x7e => {
                    actions.csi(&self.csi, byte);
                    self.state = State::Ground;
                }
                _ => self.state = State::CsiIgnore,
            },
            State::CsiIntermediate => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x40..=0x7e => {
                    actions.csi(&self.csi, byte);
                    self.state = State::Ground;
                }
                // A second intermediate, or a parameter after one.
                _ => self.state = State::CsiIgnore,
            },
            State::CsiIgnore => match byte {
                0x00..=0x1f => actions.execute(byte),
                0x40..=0x7e => self.state = State::Ground,
                _ => {}
            },
            State::OscString => match byte {
                0x07 => {
                    self.end_string(actions, true);
                    self.state = State::Ground;
                }
                0x00..=0x1f => {}
                _ => self.collect(byte),
            },
            State::DcsEntry | State::DcsParam => match byte {
                0x00..=0x1f => {}
                b'0'..=b';' => {
                    self.state = State::DcsParam;
                    self.csi.push_param(byte);
                }
                0x3c..=0x3f if self.state == State::DcsEntry => {
                    self.csi.private = Some(byte);
                    self.state = State::DcsParam;
                }
                0x20..=0x2f => {
                    self.csi.intermediate = Some(byte);
                    self.state = State::DcsIntermediate;
                }
                0x40..=0x7e => {
                    self.dcs_action = byte;
                    self.state = State::DcsPassthrough;
                }
                _ => self.state = State::DcsIgnore,
            },
            State::DcsIntermediate => match byte {
                0x00..=0x1f => {}
                0x40..=0x7e => {
                    self.dcs_action = byte;
                    self.state = State::DcsPassthrough;
                }
                _ => self.state = State::DcsIgnore,
            },
            State::DcsPassthrough => match byte {
                0x7f => {}
                _ => self.collect(byte),
            },
            State::ApcString => match byte {
                0x00..=0x1f => {}
                _ => self.collect(byte),
            },
            State::DcsIgnore | State::Unread(_) => {}
        }
    }
}

/// A UTF-8 character still arriving, decoded as Unicode's well-formed byte
/// sequences table prescribes (The Unicode Standard, table 3-7): overlong
/// forms, surrogates and code points past U+10FFFF are refused at the first
/// byte that rules them out.
#[derive(Debug, Default)]
struct Utf8 {
    code: u32,
    /// The bytes read so far, kept for a snapshot.
    bytes: [u8; 3],
    len: usize,
    /// Continuation bytes still expected.
    remaining: u8,
    /// The range the next continuation byte must fall in.
    lower: u8,
    upper: u8,
}

enum Decoded {
    Pending,
    Char(char),
    /// The byte can start no character.
    Invalid,
    /// The byte cannot continue the character before it.
    Interrupted,
}

impl Utf8 {
    fn push(&mut self, byte: u8) -> Decoded {
        if self.remaining == 0 {
            let (remaining, lower, upper) = match byte {
                0xc2..=0xdf => (1, 0x80, 0xbf),
                0xe0 => (2, 0xa0, 0xbf),
                0xe1..=0xec | 0xee..=0xef => (2, 0x80, 0xbf),
                0xed => (2, 0x80, 0x9f),
                0xf0 => (3, 0x90, 0xbf),
                0xf1..=0xf3 => (3, 0x80, 0xbf),
                0xf4 => (3, 0x80, 0x8f),
                _ => return Decoded::Invalid,
            };
            let code = u32::from(byte & (0x7f >> (remaining + 1)));
            *self = Self { code, bytes: [byte, 0, 0], len: 1, remaining, lower, upper };
            return Decoded::Pending;
        }
        if !(self.lower..=self.upper).contains(&byte) {
            (self.remaining, self.len) = (0, 0);
            return Decoded::Interrupted;
        }
        self.code = self.code << 6 | u32::from(byte & 0x3f);
        self.remaining -= 1;
        match self.remaining {
            0 => self.len = 0,
            _ => {
                self.bytes[self.len] = byte;
                self.len += 1;
            }
        }
        (self.lower, self.upper) = (0x80, 0xbf);
        match self.remaining {
            0 => Decoded::Char(char::from_u32(self.code).unwrap_or(char::REPLACEMENT_CHARACTER)),
            _ => Decoded::Pending,
        }
    }
}
