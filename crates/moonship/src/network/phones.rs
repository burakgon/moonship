//! The phones of this computer: those it keeps a record of (`records`), and
//! those that get in over Moonship Direct and never said who they are
//! (`direct`), as their app is older; each with what it is called here, and
//! whether it is here now.

use super::connection::Connection;
use super::direct::{self, Paired};
use super::records::{Kept, Record, Records, called, of_pin};

/// A phone as this computer has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phone {
    /// What is kept of it. Of one that has no record, what its certificate
    /// alone tells: it can do nothing by that, and be given no computer.
    pub record: Record,
    /// What it is called, told apart from every other one here.
    pub name: String,
    /// It is connected now.
    pub here: bool,
    /// It came over Direct alone, and Direct does not let it in any more, as
    /// its access ended or was taken back.
    pub shut: bool,
}

/// All of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Phones {
    /// In the order they were connected.
    pub all: Vec<Phone>,
    /// The ids of those whose record cannot be read.
    pub garbled: Vec<String>,
    /// Nobody could read which phones there are, or which Direct lets in:
    /// then some may be missing.
    pub missing: bool,
}

/// This computer's.
pub fn all() -> Phones {
    let kept = Records::own().and_then(|records| records.all());
    let paired = direct::folder().map_or(Ok(Vec::new()), |folder| direct::paired(&folder));
    let missing = kept.is_err() || paired.is_err();
    let kept = kept.unwrap_or_default();
    let here = crate::bridge::incoming_connections();
    let all = joined(&kept, paired.ok().as_deref(), |record| here.iter().any(|connection| of(record, connection)));
    Phones { all, garbled: kept.unread, missing }
}

/// The names of the connections here that are a phone's, as `bridge list` has
/// them: over Direct nobody else comes.
pub fn connections() -> Vec<String> {
    let known = Records::own().and_then(|records| records.all()).unwrap_or_default().here();
    crate::bridge::connections_of(|connection| matches!(connection, Connection::Direct(_)) || known.iter().any(|record| of(record, connection)))
}

/// The phone that comes in over the road by this key: none where it may not.
pub fn with_link(key: &str) -> Option<Record> {
    let kept = Records::own().and_then(|records| records.all()).ok()?;
    kept.here().into_iter().find(|record| !record.link.is_empty() && record.link == key)
}

/// Whether this is a connection of that phone.
pub fn of(record: &Record, connection: &Connection) -> bool {
    match connection {
        Connection::Direct(pin) => record.pins.contains(pin),
        Connection::Link(key) => record.link == *key,
        Connection::Ssh(_) => connection.told().is_some_and(|id| id == record.id),
    }
}

/// A record of one that Direct lets in and nobody has a record of.
pub fn unknown(paired: &Paired) -> Record {
    let pin = paired.hex();
    let since = paired.since();
    Record { pins: vec![pin.clone()], ..Record::new(&of_pin(&pin), since) }
}

/// What is kept of the phone that `id` stands for (`Record::goes_by`), to be
/// changed. One that Direct lets in and that nothing is kept of gets its
/// record here, under its certificate until it says who it is; one that was
/// removed, and is let in all the same, has its own again. So no certificate
/// is ever in two records, and no phone twice on the map.
pub fn record<'a>(kept: &'a mut Kept, id: &str, paired: &[Paired]) -> Option<&'a mut Record> {
    let at = |kept: &Kept, removed: bool| kept.phones.iter().position(|record| record.removed.is_some() == removed && record.goes_by(id));
    if let Some(at) = at(kept, false) {
        return kept.phones.get_mut(at);
    }
    let paired = paired.iter().find(|paired| of_pin(&paired.hex()) == id)?;
    let Some(at) = at(kept, true) else {
        kept.phones.push(unknown(paired));
        return kept.phones.last_mut();
    };
    let record = kept.phones.get_mut(at)?;
    record.comes_back(paired.since());
    record.came_with(&paired.hex());
    Some(record)
}

/// Those kept, and those that Direct lets in beside them; `paired` is none
/// where its list cannot be read: then nobody is said to be shut out.
fn joined(kept: &Kept, paired: Option<&[Paired]>, here: impl Fn(&Record) -> bool) -> Vec<Phone> {
    let mut records = kept.here();
    // One that was removed here and is let in again has connected anew, and
    // has not said so yet.
    let known = |pin: &str| records.iter().any(|record| record.pins.iter().any(|kept| kept == pin));
    let others: Vec<Record> = paired.unwrap_or_default().iter().filter(|paired| !known(&paired.hex())).map(unknown).collect();
    records.extend(others);
    records.sort_by(|a, b| (a.added, &a.id).cmp(&(b.added, &b.id)));
    let lets_in = |pin: &String| paired.is_none_or(|paired| paired.iter().any(|paired| paired.hex() == *pin));
    called(&records)
        .into_iter()
        .zip(records)
        .map(|(name, record)| {
            let here = here(&record);
            // One that comes in over the road needs nobody's leave from Direct.
            let shut = !here && record.link.is_empty() && !record.pins.is_empty() && !record.pins.iter().any(lets_in);
            Phone { shut, name, here, record }
        })
        .collect()
}

impl Phone {
    /// Its app never said who it is.
    pub fn older(&self) -> bool {
        !self.record.told()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::message::Which;

    const A: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";

    fn paired(first: u8, since: i64) -> Paired {
        Paired { pin: vec![first; 32], expires: since + 90 * 86_400 }
    }

    /// As the map shows them.
    fn shown(kept: &Kept, paired: &[Paired]) -> Vec<String> {
        joined(kept, Some(paired), |_| false).into_iter().map(|phone| phone.record.id).collect()
    }

    #[test]
    fn a_phone_that_has_said_who_it_is_since_is_changed_by_either_id_and_never_kept_twice() {
        let (pin, let_in) = ("ab".repeat(32), [paired(0xab, 2_000)]);
        let before = of_pin(&pin);
        // It has just been connected, and a person gives it a computer: it
        // has its record under its certificate.
        let mut kept = Kept::default();
        record(&mut kept, &before, &let_in).unwrap().gets(&["studio".into()]);
        assert_eq!(kept.phones, [Record { pins: vec![pin.clone()], computers: Some(Which::These(vec!["studio".into()])), ..Record::new(&before, 2_000) }]);
        assert_eq!(shown(&kept, &let_in), std::slice::from_ref(&before));
        // It says who it is, and the next press still names it as before.
        kept.phones[0].id = A.into();
        record(&mut kept, &before, &let_in).unwrap().gets(&["pc".into()]);
        record(&mut kept, A, &let_in).unwrap().named = "Alex".into();
        let whole = Record { pins: vec![pin.clone()], named: "Alex".into(), computers: Some(Which::These(vec!["studio".into(), "pc".into()])), ..Record::new(A, 2_000) };
        assert_eq!(kept.phones, std::slice::from_ref(&whole));
        assert_eq!(shown(&kept, &let_in), [A]);

        // Removed, it is none; where Direct lets it in all the same, a person
        // who gives it something means that one, and not another beside it.
        kept.phones[0].goes(3_000);
        assert_eq!(record(&mut kept, A, &[]), None);
        assert_eq!(record(&mut kept, &before, &[]), None);
        assert_eq!(shown(&kept, &let_in), std::slice::from_ref(&before));
        record(&mut kept, &before, &let_in).unwrap();
        assert_eq!(kept.phones, [Record { computers: None, ..whole.clone() }]);
        assert_eq!(shown(&kept, &let_in), [A]);

        // One whose record could not be read was removed with nothing but its
        // id: it comes with its certificate from now on.
        let mut kept = Kept { phones: vec![Record { removed: Some(1_000), ..Record::new(&before, 1_000) }], unread: Vec::new() };
        assert_eq!(record(&mut kept, &before, &let_in).unwrap().pins, [pin]);
        assert_eq!(shown(&kept, &let_in), [before]);
        // And one that nobody lets in and nothing is kept of is not here.
        assert_eq!(record(&mut kept, &"cd".repeat(16), &let_in), None);
    }

    #[test]
    fn a_phone_that_never_said_who_it_is_stands_beside_those_that_did() {
        let told = Record { name: "iPhone 17 Pro".into(), pins: vec!["ab".repeat(32)], ..Record::new(A, 2_000) };
        let kept = Kept { phones: vec![told.clone()], unread: Vec::new() };
        let all = joined(&kept, Some(&[paired(0xab, 2_000), paired(0xcd, 1_000)]), |record| record.id == A);
        assert_eq!(all.iter().map(|phone| phone.name.as_str()).collect::<Vec<_>>(), ["Phone", "iPhone 17 Pro"]);
        assert_eq!(all.iter().map(|phone| (phone.older(), phone.here, phone.shut)).collect::<Vec<_>>(), [(true, false, false), (false, true, false)]);
        assert_eq!((all[0].record.id.as_str(), all[0].record.added), ("cd".repeat(16).as_str(), 1_000));

        // Direct lets it in no more: it is still a phone of this computer,
        // unless it is here all the same, over SSH.
        assert!(joined(&kept, Some(&[]), |_| false)[0].shut);
        assert!(!joined(&kept, Some(&[]), |_| true)[0].shut);
        // Nobody is said to be shut out where nobody can read who gets in.
        assert!(!joined(&kept, None, |_| false)[0].shut);
        // One that signs in over SSH alone never is.
        let ssh = Kept { phones: vec![Record { pins: Vec::new(), ..told.clone() }], unread: Vec::new() };
        assert!(!joined(&ssh, Some(&[]), |_| false)[0].shut);

        // One that was removed is none; let in again it is one, and has not
        // said yet that it is the same.
        let removed = Kept { phones: vec![Record { removed: Some(3_000), ..told }], unread: Vec::new() };
        assert!(joined(&removed, Some(&[]), |_| false).is_empty());
        assert_eq!(joined(&removed, Some(&[paired(0xab, 4_000)]), |_| false)[0].name, "Phone");
    }
}
