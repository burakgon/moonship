//! Handing a locked alert to the relay that carries it to Apple or Google
//! (`relay/` in this repository), by the system's `curl`: a program of its
//! own with a time limit, so that a relay that hangs holds up nothing.

use crate::chat::js::J;
use crate::hearing::http::{Call, Fault};

/// How long one takes at most, in seconds.
const LIMIT: u64 = 15;
/// The longest answer that is taken, in bytes: each of the relay's has under
/// two hundred. What is longer is none of them, whoever sent it.
const LARGEST: usize = 64 << 10;
/// The most a relay may ask to be left alone for, in seconds.
const SLOW: f64 = 3600.;

/// What the relay said of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Apple or Google has it.
    Sent,
    /// Moonship is no longer on that phone.
    Gone,
    /// The address is good no longer: its 90 days are over.
    Ended,
    /// Too many at once: none for so many seconds.
    Slow(u64),
    /// The relay cannot read it, and will not the next time either.
    Refused,
    /// No answer, or none that says any of these: why.
    None(String),
}

impl Answer {
    /// As the phones hear how a test went.
    pub fn word(&self) -> &'static str {
        match self {
            Answer::Sent => "sent",
            Answer::Gone => "gone",
            Answer::Ended => "ended",
            Answer::Slow(_) => "slow down",
            Answer::Refused | Answer::None(_) => "none",
        }
    }
}

/// Sends one, and waits for the answer.
pub fn send(relay: &str, body: &str) -> Answer {
    let mut call = Call::to(&format!("{relay}/v1/send")).header("User-Agent", "Moonship").json(body);
    call.seconds = LIMIT;
    call.most = Some(LARGEST);
    match call.run() {
        Ok(said) => heard(&said),
        Err(Fault::Said(400, _)) => Answer::Refused,
        Err(fault) => Answer::None(fault.short()),
    }
}

fn heard(said: &[u8]) -> Answer {
    let all = std::str::from_utf8(said).ok().and_then(J::parse);
    match all.as_ref().and_then(|all| all.str("answer")) {
        Some("sent") => Answer::Sent,
        Some("gone") => Answer::Gone,
        Some("ended") => Answer::Ended,
        Some("slow down") => Answer::Slow(all.and_then(|all| all.num("after")).unwrap_or(60.).clamp(1., SLOW) as u64),
        _ => Answer::None("it answered with something that is no answer".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hearing::http::tests::service;

    /// The security kind: a relay in the wrong hands cannot fill the memory
    /// of every computer that sends to it.
    #[test]
    fn an_answer_far_longer_than_the_relays_are_is_none() {
        for (more, sent) in [(60 << 10, true), (64 << 10, false)] {
            let (port, given) = service([br#"{"answer":"sent","more":""#.to_vec(), vec![b'0'; more], br#""}"#.to_vec()].into_iter());
            let answer = send(&format!("http://127.0.0.1:{port}"), "{}");
            given.join().unwrap();
            assert!(if sent { answer == Answer::Sent } else { matches!(answer, Answer::None(_)) }, "{more}: {answer:?}");
        }
    }

    #[test]
    fn only_what_the_relay_says_is_an_answer() {
        for (said, answer) in [
            (r#"{"answer":"sent"}"#, Answer::Sent),
            (r#"{"answer":"gone"}"#, Answer::Gone),
            (r#"{"answer":"ended"}"#, Answer::Ended),
            (r#"{"answer":"slow down","after":42}"#, Answer::Slow(42)),
            (r#"{"answer":"slow down"}"#, Answer::Slow(60)),
            (r#"{"answer":"slow down","after":1e9}"#, Answer::Slow(3600)),
            (r#"{"answer":"slow down","after":-5}"#, Answer::Slow(1)),
        ] {
            assert_eq!(heard(said.as_bytes()), answer, "{said}");
        }
        // The page of a network that asks for a password is no phone that
        // went away.
        for said in ["", "<html>Sign in</html>", "{}", r#"{"answer":"later"}"#, r#"["gone"]"#, "\u{0}"] {
            assert!(matches!(heard(said.as_bytes()), Answer::None(_)), "{said}");
        }
        assert!(matches!(heard(&[0xff, 0xfe]), Answer::None(_)));
    }
}
