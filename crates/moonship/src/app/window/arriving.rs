//! How far the projects are that are on their way to a computer: asked for
//! once a second while the row of one is in sight, and said in it.
use super::*;
use crate::app::projects;

/// So long after one question comes the next: the window hears of its
/// computers once a second.
const AGAIN: Duration = Duration::from_millis(900);

#[derive(Default)]
pub(super) struct Arriving {
    asked: Vec<Asked>,
    next: Option<Instant>,
}

/// A project that its computer was asked about, by its id there.
struct Asked {
    route: Connection,
    id: String,
    answer: mpsc::Receiver<Option<u8>>,
}

/// How far a clone is, of a hundred: none before its server says it.
fn percent(body: &str) -> Option<u8> {
    let told = projects::read(body)?;
    projects::number(body, told.get("percent")?).map(|percent| percent.min(100) as u8)
}

impl Viewer {
    pub(super) fn tend_arriving(&mut self, view: View) {
        let mut told = Vec::new();
        self.arriving.asked.retain(|one| match one.answer.try_recv() {
            Ok(percent) => {
                told.push((one.route.clone(), one.id.clone(), percent));
                false
            }
            Err(reason) => reason == mpsc::TryRecvError::Empty,
        });
        let mut new = false;
        for (route, id, percent) in told {
            new |= self.list_told(&route).is_some_and(|bar| bar.arrives(&id, percent));
        }
        if new {
            self.update_groups(view);
        }
        if self.arriving.next.is_some_and(|next| Instant::now() < next) {
            return;
        }
        let shown = self.bar.as_ref().map(Bar::arriving_shown).unwrap_or_default();
        for (computer, id) in shown {
            let Some(route) = self.route_of(&computer) else { continue };
            if self.arriving.asked.iter().any(|one| one.id == id && one.route.same(&route)) {
                continue;
            }
            let (tx, answer) = mpsc::channel();
            let (way, of, waker) = (route.clone(), id.clone(), view.waker());
            let asking = std::thread::Builder::new().name("arriving".into()).spawn(move || {
                let told = projects::request(&way, &["coming", &of]).ok().and_then(|body| percent(&body));
                if tx.send(told).is_ok() {
                    waker.wake();
                }
            });
            if asking.is_ok() {
                self.arriving.asked.push(Asked { route, id, answer });
                self.arriving.next = Some(Instant::now() + AGAIN);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_says_how_far_it_is_once_its_server_does() {
        assert_eq!(percent(r#"{"version":1,"state":"cloning","percent":43,"waits":""}"#), Some(43));
        assert_eq!(percent(r#"{"version":1,"state":"cloning","percent":430}"#), Some(100));
        for none in [r#"{"version":1,"state":"cloning"}"#, r#"{"version":1,"percent":"43"}"#, r#"{"version":1,"percent":null}"#, "", "not json"] {
            assert_eq!(percent(none), None, "{none}");
        }
    }
}
