//! Talking instead of typing, as the window has it (0.29): the key and the
//! menu's item, the presses on the microphones, where the words go, and
//! their landing there: in a chat's field and the New Workspace page's, as
//! if typed at the cursor; in a Terminal as a paste at its cursor, never
//! with a Return.
use super::*;
use crate::app::multiline::Editor;
use super::menu::{Menu, Offer};
use crate::app::voice::{self as talking, Hit, Landing};

/// The menu item's titles, as talking is.
const START: &str = "Start Talking";
const STOP: &str = "Stop Talking";

impl Viewer {
    /// Talking's settings as the file has them; talking ends when they turn
    /// it off. Starts it once: what hears, and the key the view takes.
    fn voice_sync(&mut self, view: View) {
        if self.voice.choices != self.settings.voice {
            self.voice.choices.clone_from(&self.settings.voice);
            if !self.voice.offered() && self.voice.busy() {
                self.voice.cancel();
            }
        }
        self.voice.begin(&view.waker());
        // Which services have a key, read beside the window whenever a key
        // or the own server's address changed.
        let want = (self.voice.stamp, self.settings.voice.server.clone());
        if self.voice.possible() && self.voice.keyed_for.as_ref() != Some(&want) {
            self.voice.keyed_for = Some(want);
            let server = self.settings.voice.server.clone();
            // Named by what it is asked for: a fetch for an older address
            // still on its way never holds back the one for the new.
            self.voice.fetch(format!("keyed {} {server}", self.voice.stamp), &view.waker(), move || talking::Fetched::Keyed(crate::hearing::keyed(&server)));
        }
        self.voice.listing = self.screen.is_some();
        self.voice.list_microphones(&view.waker(), Instant::now());
        if !self.voice.saved.is_empty() {
            self.voice_saved(view);
        }
        // Who hears, made again when what it is made of changed.
        // The models on this computer, read again: often while one comes
        // down, else now and then.
        let now = Instant::now();
        let every = if self.voice.models.busy() { Duration::from_millis(500) } else { Duration::from_secs(5) };
        if self.voice.possible() && self.voice.models_read.is_none_or(|at| now.saturating_duration_since(at) >= every) {
            self.voice.models_read = Some(now);
            self.voice.fetch("models".into(), &view.waker(), || talking::Fetched::Models(crate::hear::answer(&["models"]).ok().and_then(|text| talking::Models::read(&text))));
            if self.voice.models.busy() {
                view.waker().wake_after(every);
            }
        }
        let ready_models = self.voice.models.list.iter().filter(|m| m.state == "ready").count() + usize::from(self.voice.models.helper);
        let made = (self.voice.choices.clone(), self.voice.stamp + ready_models as u64 * 1000, self.fleet.routes().iter().map(|r| r.name().to_owned()).collect::<Vec<_>>());
        if self.voice.made.as_ref() != Some(&made) {
            self.voice_hearer();
            self.voice.made = Some(made);
        }
        // The key and the menu's item are there while talking is.
        let offered = self.voice.offered();
        let title = if self.voice.listening() { STOP } else { START };
        if self.voice.titled != Some((offered, title)) {
            self.voice.titled = Some((offered, title));
            #[cfg(target_os = "macos")]
            {
                view.hold_keys(if offered { &[(talking::KEY_CODE, talking::KEY_HELD)] } else { &[] });
                let _ = view.hide_item(Command::Talk as isize, !offered);
                let _ = view.retitle(Command::Talk as isize, title);
            }
        }
    }

    /// Who hears and what tidies, as the settings say, each ready or not.
    fn voice_hearer(&mut self) {
        use crate::hearing::{self, Ask, providers};
        let choices = self.voice.choices.clone();
        let keyed = self.voice.keyed.clone().and_then(Result::ok).unwrap_or_default();
        self.voice.ready = providers::ALL.iter().filter(|p| hearing::ready_with(p, &choices.server, &keyed)).map(|p| p.id).collect();
        if self.voice.models.helper && self.voice.models.chosen(&choices).is_some_and(|m| m.state == "ready") {
            self.voice.ready.push("model");
        }
        self.voice.computers = self.fleet.routes().iter().filter(|r| r.remote()).map(|r| r.name().to_owned()).collect();
        self.voice.missing = String::new();
        let hears = choices.hears.clone();
        let mut return_hearer = None;
        self.voice.hearer = match hears.as_str() {
            "" => None,
            "model" => match self.voice.models.chosen(&choices) {
                Some(m) if m.state == "ready" && self.voice.models.helper => {
                    Some(talking::Hearer { name: "Whisper".into(), model: m.name.clone(), hear: None, stream: Some(talking::stream::Way::Here(m.id.clone())) })
                }
                Some(m) => {
                    self.voice.missing = format!("{} is not downloaded yet. Download it in Settings, Voice.", m.name);
                    None
                }
                None => {
                    self.voice.missing = "Choose a model to download in Settings, Voice.".into();
                    None
                }
            },
            talking::APPLE => {
                if !self.voice.recognizes() {
                    self.voice.missing = "Apple Speech is not on this computer. Choose who hears your words.".into();
                }
                self.voice.recognizes().then(|| talking::Hearer { name: "Apple Speech".into(), model: String::new(), hear: None, stream: None })
            }
            computer if computer.starts_with("computer ") => {
                let name = computer.trim_start_matches("computer ").to_owned();
                let what = choices.model(&format!("@{name}")).unwrap_or_default();
                let (service, model) = what.split_once(' ').map(|(a, b)| (a.to_owned(), b.to_owned())).unwrap_or_default();
                let route = self.fleet.routes().into_iter().find(|route| route.remote() && route.name() == name);
                match route {
                    None => {
                        self.voice.missing = format!("{name} is not connected. Connect it, or choose who hears your words.");
                        None
                    }
                    Some(_) if service.is_empty() => {
                        self.voice.missing = format!("Choose what {name} hears with, in Settings, Voice.");
                        None
                    }
                    Some(route) => {
                        let shown = providers::of(&service).map_or(service.clone(), |p| p.name.to_owned());
                        let route_for_model = route.clone();
                        let (is_model, model_id) = (service == "model", model.clone());
                        let hear: talking::Hear = std::sync::Arc::new(move |wav: &[u8], language: Option<&str>, _words: &[String]| {
                            if wav.len() > 15 << 20 {
                                return Err("the recording is longer than eight minutes".into());
                            }
                            let words = vec!["hear".to_owned(), service.clone(), model.clone(), language.unwrap_or_default().to_owned()];
                            route.voice(&words, wav, hearing::http::time_for(wav.len()).as_secs() + 10)
                        });
                        if is_model {
                            let model_name = crate::hear::model(&model_id).map_or(model_id.clone(), |m| m.name.to_owned());
                            return_hearer = Some(talking::Hearer { name: name.clone(), model: format!("Whisper {model_name}"), hear: None, stream: Some(talking::stream::Way::There(route_for_model, model_id)) });
                            None
                        } else {
                            Some(talking::Hearer { name: name.clone(), model: format!("{shown} · {}", what.split_once(' ').map_or("", |(_, m)| m)), hear: Some(hear), stream: None })
                        }
                    }
                }
            }
            id => match providers::of(id) {
                Some(provider) if hearing::ready_with(provider, &choices.server, &keyed) => {
                    let model = choices.model(provider.id).unwrap_or_else(|| provider.models.first().map(|(m, _)| (*m).to_owned()).unwrap_or_default());
                    let label = provider.models.iter().find(|(m, _)| *m == model).map_or_else(|| model.clone(), |(_, name)| (*name).to_owned());
                    let server = choices.server.clone();
                    let provider = *provider;
                    let hear: talking::Hear = std::sync::Arc::new(move |wav: &[u8], language: Option<&str>, words: &[String]| {
                        let ask = Ask { provider: &provider, server: &server, model: &model, language, words };
                        hearing::transcribe(&ask, wav).map_err(|fault| fault.short())
                    });
                    Some(talking::Hearer { name: provider.name.into(), model: label, hear: Some(hear), stream: None })
                }
                Some(_) if self.voice.keyed.is_none() => {
                    self.voice.missing = "Moonship is still asking the keychain for your keys.".into();
                    None
                }
                Some(provider) => {
                    self.voice.missing = if provider.base.is_empty() { "Give the address of your server in Settings, Voice.".into() } else { format!("Add your {} key in Settings, Voice.", provider.name) };
                    None
                }
                None => None,
            },
        };
        if return_hearer.is_some() {
            self.voice.hearer = return_hearer;
        }
        self.voice.tidying = Some(match choices.tidy.as_str() {
            "off" => talking::Tidying::Off,
            "fillers" => talking::Tidying::Fillers,
            other => match other.split_once(' ').and_then(|(id, model)| Some((providers::of(id)?, model.to_owned()))) {
                Some((provider, model)) if hearing::ready_with(provider, &choices.server, &keyed) => {
                    let (provider, server) = (*provider, choices.server.clone());
                    let tidy: talking::Tidy = std::sync::Arc::new(move |words: &str| hearing::write(&provider, &server, &model, hearing::TIDY_RULES, words).map_err(|fault| fault.short()));
                    talking::Tidying::Model(provider.name.into(), tidy)
                }
                _ => talking::Tidying::Fillers,
            },
        });
    }

    /// A key typed in Settings: kept, or forgotten where none was typed;
    /// then checked. A key of another computer goes there.
    pub(super) fn voice_key(&mut self, view: View, name: &str, key: &str) {
        use crate::app::settings_screen::KEY_FIELDS;
        let Some(i) = KEY_FIELDS.iter().position(|n| *n == name) else { return };
        let id = talking::HEARS.get(i).copied().unwrap_or_default();
        if id == "computer" {
            let Some((computer, service)) = self.voice_remote.take() else { return };
            let Some(route) = self.fleet.routes().into_iter().find(|r| r.remote() && r.name() == computer) else { return };
            let (key, who) = (key.to_owned(), computer.clone());
            let shown = crate::hearing::providers::of(&service).map_or(service.clone(), |p| p.name.to_owned());
            self.voice.fetch(format!("key {computer}"), &view.waker(), move || {
                let said = if key.is_empty() { route.voice(&["key".into(), "remove".into(), service], &[], 20) } else { route.voice(&["key".into(), "set".into(), service], key.as_bytes(), 20) };
                talking::Fetched::Check("computer".into(), match said {
                    Ok(_) => format!("{who} keeps your {shown} key."),
                    Err(why) => format!("{who} could not keep the key: {why}."),
                })
            });
            // What it offers changed: read again when next asked.
            self.voice.forget_offers(&computer);
            return;
        }
        if key.is_empty() {
            return;
        }
        // Kept beside the window: the keychain may ask the person. The
        // own server's key is kept for the address it is typed for.
        let (key, server) = (key.to_owned(), crate::hearing::providers::root(&self.settings.voice.server));
        self.voice.check(id, "Asking the keychain…".into());
        self.voice.fetch(format!("key {id}"), &view.waker(), move || {
            let done = if id == "server" {
                server.ok_or_else(|| "give the address first".to_owned()).and_then(|at| crate::hearing::keys::set_server(&at, &key))
            } else {
                crate::hearing::keys::set(id, &key)
            };
            talking::Fetched::Saved(id, true, done)
        });
        view.request_frame();
    }

    /// Keys just kept: each service is who hears, as the person chose it by
    /// giving it a key, and is checked.
    fn voice_saved(&mut self, view: View) {
        for id in std::mem::take(&mut self.voice.saved) {
            if self.settings.voice.hears.is_empty() || !self.voice.ready.contains(&id) {
                let _ = self.write_setting(view, "voice-hears", id);
            }
            self.voice_check(view, id);
        }
    }

    /// A model named by hand: the service's model from now on, and the
    /// service who hears.
    pub(super) fn voice_named_model(&mut self, view: View, name: &str, model: &str) -> Result<(), ()> {
        use crate::app::settings_screen::MODEL_FIELDS;
        let Some(id) = MODEL_FIELDS.iter().position(|n| *n == name).and_then(|i| talking::HEARS.get(i).copied()) else { return Err(()) };
        let models = self.settings.voice.with_model(id, model);
        self.write_setting(view, "voice-models", &models)?;
        self.write_setting(view, "voice-hears", id)
    }

    /// Downloads a Whisper model on another computer, from here: said under
    /// its row as it comes, read there each second until it is in.
    pub(super) fn voice_remote_download(&mut self, view: View, computer: String, id: String) {
        let Some(route) = self.fleet.routes().into_iter().find(|r| r.remote() && r.name() == computer) else { return };
        let name = crate::hear::model(&id).map_or(id.clone(), |m| m.name.to_owned());
        self.voice.check("computer", format!("Asking {computer} to download {name}…"));
        self.voice.forget_offers(&computer);
        let (waker, who) = (view.waker(), computer.clone());
        let tell = self.voice.teller();
        let _ = std::thread::Builder::new().name("voice-download".into()).spawn(move || {
            let ask = |words: &[&str]| -> Result<String, String> {
                let mut stream = route.stream(false).map_err(|_| "it cannot be reached".to_owned())?;
                crate::hear::over::ask(&mut stream, words)
            };
            let say = |text: String| {
                let _ = tell.send(talking::Fetched::Check("computer".into(), text));
                waker.wake();
            };
            if let Err(why) = ask(&["download", &id]) {
                return say(format!("{who} could not download {name}: {why}"));
            }
            for _ in 0..3600 {
                std::thread::sleep(Duration::from_secs(1));
                let models = ask(&["models"]).ok().and_then(|text| talking::Models::read(&text));
                let Some(m) = models.and_then(|ms| ms.list.into_iter().find(|m| m.id == id)) else { continue };
                match m.state.as_str() {
                    "ready" => return say(format!("{who} has {name}. Choose it above to hear with it.")),
                    "failed" => return say(format!("{who} could not download {name}: {}", m.error)),
                    _ => say(format!("{who} is downloading {name}: {} of {}.", crate::hear::bytes(m.have), crate::hear::bytes(m.size))),
                }
            }
        });
    }

    /// Asks once before a service's key is forgotten.
    pub(super) fn voice_forget(&mut self, view: View, i: u8) {
        use crate::app::question::{Question, Tone, Words};
        let Some(p) = talking::HEARS.get(usize::from(i)).and_then(|id| crate::hearing::providers::of(id)) else { return };
        let words = Words { card: "forget-key card", cancel: "cancel", accept: "forget" };
        let mut lines = vec![(Tone::Plain, format!("Moonship forgets your {} key here. The key itself stays valid at {}.", p.name, p.name))];
        if self.settings.voice.hears == p.id {
            lines.push((Tone::Plain, "Nobody hears your words until you choose who does.".to_owned()));
        }
        let question = Question::new(words, format!("Forget your {} key?", p.name), lines, "Forget Key");
        self.ask(view, super::confirm::Matter::ForgetKey(p.id), question);
    }

    /// The key forgotten, once the person said so.
    pub(super) fn voice_forgotten(&mut self, view: View, id: &'static str) {
        self.voice.check(id, "Asking the keychain…".into());
        self.voice.fetch(format!("forget {id}"), &view.waker(), move || {
            let done = if id == "server" { crate::hearing::keys::remove_server() } else { crate::hearing::keys::remove(id) };
            talking::Fetched::Saved(id, false, done)
        });
        view.request_frame();
    }

    /// Checks a service by reading its list of models: said under its row.
    pub(super) fn voice_check(&mut self, view: View, id: &'static str) {
        let Some(provider) = crate::hearing::providers::of(id).copied() else { return };
        let server = self.settings.voice.server.clone();
        self.voice.check(id, "Checking…".into());
        self.voice.fetch(format!("check {id}"), &view.waker(), move || {
            talking::Fetched::Check(provider.id.into(), match crate::hearing::models(&provider, &server, false) {
                Ok(list) if list.is_empty() => format!("Reached {}, which lists no model that hears; choose one by its name.", provider.name),
                Ok(list) => format!("Connected: {} models that hear.", list.len()),
                Err(fault) => format!("{}: {}.", provider.name, fault.short()),
            })
        });
    }

    /// The model chosen on this computer: downloaded, or its download
    /// stopped. Said under its row.
    pub(super) fn voice_model(&mut self, view: View) {
        let Some(m) = self.voice.models.chosen(&self.settings.voice).cloned() else { return };
        let words: Vec<&str> = if m.state == "downloading" { vec!["stop", &m.id] } else { vec!["download", &m.id] };
        if let Err(why) = crate::hear::answer(&words) {
            self.voice.check("model", why);
        }
        self.voice.models_read = None;
        self.voice_sync(view);
        view.request_frame();
    }

    /// A model deleted from this computer.
    pub(super) fn voice_delete(&mut self, view: View, id: &str) {
        if let Err(why) = crate::hear::answer(&["delete", id]) {
            self.voice.check("model", why);
        }
        self.voice.models_read = None;
        self.voice_sync(view);
    }

    /// Settings' test of the microphone, begun or ended.
    pub(super) fn voice_test(&mut self, view: View) {
        let names = self.voice_names();
        self.voice.test(&names, &view.waker(), Instant::now());
        self.voice_after(view, Instant::now());
        view.request_frame();
    }

    /// Opens the field of a key that another computer keeps.
    pub(super) fn voice_remote_key(&mut self, view: View, computer: String, service: String) {
        self.voice_remote = Some((computer, service));
        let now = crate::app::settings_screen::Now { settings: &self.settings, chosen: self.remembered };
        if let Some(card) = &mut self.screen {
            card.type_key(2, &now);
        }
        view.request_frame();
    }

    /// Who may hear, from the microphone of a field: each ready, the one
    /// that hears now ticked; and Settings.
    pub(super) fn voice_who_menu(&mut self, view: View, under: Rect) {
        use crate::hearing::providers;
        let choices = self.settings.voice.clone();
        let mut menu = Menu::new();
        menu.caption("Who hears your words");
        if self.voice.recognizes() {
            menu.choose("Apple Speech", choices.hears == talking::APPLE, Offer::Voice(vec![("voice-hears", talking::APPLE.into())]));
        }
        for p in providers::ALL.iter().filter(|p| self.voice.ready.contains(&p.id)) {
            let model = choices.model(p.id).unwrap_or_else(|| p.models.first().map(|(m, _)| (*m).to_owned()).unwrap_or_default());
            let shown = p.models.iter().find(|(m, _)| *m == model).map_or(model.clone(), |(_, name)| (*name).to_owned());
            menu.choose(format!("{} · {shown}", p.name), choices.hears == p.id, Offer::Voice(vec![("voice-hears", p.id.into())]));
        }
        for computer in &self.voice.computers {
            if let Some(what) = choices.model(&format!("@{computer}")) {
                let (id, model) = what.split_once(' ').unwrap_or((what.as_str(), ""));
                let shown = providers::of(id).map_or(id, |p| p.name);
                let hears = format!("computer {computer}");
                menu.choose(format!("{computer} · {shown} {model}"), choices.hears == hears, Offer::Voice(vec![("voice-hears", hears)]));
            }
        }
        menu.rule();
        menu.add("Voice Settings…", Offer::VoiceSettings);
        self.offer_at(view, menu, Some(under));
    }

    /// The models of who hears, by its place: a service's, as it lists
    /// them, or what each other computer offers.
    pub(super) fn voice_model_menu(&mut self, view: View, i: u8, under: Rect) {
        use crate::hearing::providers;
        let id = talking::HEARS.get(usize::from(i)).copied().unwrap_or_default();
        let choices = self.settings.voice.clone();
        let mut menu = Menu::new();
        if id == "computer" {
            for computer in self.voice.computers.clone() {
                let route = self.fleet.routes().into_iter().find(|r| r.remote() && r.name() == computer);
                menu.heading(computer.clone());
                match self.voice.offered_by(&computer).cloned() {
                    None => {
                        if let Some(route) = route {
                            let who = computer.clone();
                            self.voice.fetch(format!("offers {computer}"), &view.waker(), move || talking::Fetched::Offers(who, route.voice(&["offers".into()], &[], 20).and_then(|text| talking::offers(&text))));
                        }
                        menu.add("Reading what it can hear with…", Offer::Command(Command::Talk));
                        menu.off();
                    }
                    Some(Err(why)) => {
                        menu.add(format!("It cannot say: {why}"), Offer::Command(Command::Talk));
                        menu.off();
                    }
                    Some(Ok(offers)) => {
                        for offer in &offers {
                            for model in &offer.models {
                                let what = format!("{} {model}", offer.id);
                                let holds = choices.hears == format!("computer {computer}") && choices.model(&format!("@{computer}")).as_deref() == Some(&what);
                                let writes = vec![("voice-models", choices.with_model(&format!("@{computer}"), &what)), ("voice-hears", format!("computer {computer}"))];
                                let shown = if offer.id == "model" { crate::hear::model(model).map_or(model.clone(), |m| m.name.to_owned()) } else { model.clone() };
                                menu.choose(format!("{}: {shown}", offer.name), holds, Offer::Voice(writes));
                            }
                        }
                        // A service it lacks a key for: given from here.
                        let mut keys = Menu::new();
                        for p in providers::ALL.iter().filter(|p| p.needs_key && !offers.iter().any(|o| o.id == p.id)) {
                            keys.add(p.name, Offer::VoiceKey(computer.clone(), p.id.to_owned()));
                        }
                        if offers.is_empty() {
                            menu.add(format!("{computer} has no service with a key yet"), Offer::Command(Command::Talk));
                            menu.off();
                        }
                        if !keys.is_empty() {
                            menu.sub(format!("Give {computer} a Key"), keys);
                        }
                        // A Whisper model downloaded there, from here.
                        let mut models = Menu::new();
                        for m in crate::hear::MODELS {
                            models.add(format!("{} · {}", m.name, crate::hear::bytes(m.size)), Offer::VoiceRemoteDownload(computer.clone(), m.id.to_owned()));
                        }
                        menu.sub(format!("Download a Model on {computer}"), models);
                    }
                }
                menu.rule();
            }
            return self.offer_at(view, menu, Some(under));
        }
        if id == "model" {
            let models = self.voice.models.clone();
            let chosen = models.chosen(&choices).map(|m| m.id.clone());
            menu.caption("Whisper models");
            for m in &models.list {
                let state = match m.state.as_str() {
                    "ready" => "downloaded".to_owned(),
                    "downloading" => format!("downloading, {}%", m.have.saturating_mul(100).checked_div(m.size).unwrap_or(0)),
                    "stopped" => "stopped".to_owned(),
                    "failed" => "failed".to_owned(),
                    _ => crate::hear::bytes(m.size),
                };
                let mut writes = vec![("voice-models", choices.with_model("model", &m.id))];
                if m.state == "ready" {
                    writes.push(("voice-hears", "model".into()));
                }
                menu.choose(format!("{} · {state}", m.name), chosen.as_deref() == Some(&m.id), Offer::Voice(writes));
                menu.line(&m.about);
            }
            // Downloaded, a model can be deleted.
            let mut gone = Menu::new();
            for m in models.list.iter().filter(|m| m.state != "absent") {
                gone.add(format!("Delete {}", m.name), Offer::VoiceDelete(m.id.clone()));
            }
            if !gone.is_empty() {
                menu.rule();
                menu.sub("Delete a Model", gone);
            }
            return self.offer_at(view, menu, Some(under));
        }
        let Some(p) = providers::of(id).copied() else { return };
        let held = choices.model(p.id).unwrap_or_else(|| p.models.first().map(|(m, _)| (*m).to_owned()).unwrap_or_default());
        let choose = |menu: &mut Menu, model: &str, name: &str| {
            let writes = vec![("voice-models", choices.with_model(p.id, model)), ("voice-hears", p.id.to_owned())];
            menu.choose(name.to_owned(), choices.hears == p.id && held == model, Offer::Voice(writes));
        };
        menu.heading("Known for hearing");
        for (model, name) in p.models {
            choose(&mut menu, model, name);
        }
        // One it does not list, or does not know yet: by its name.
        if !p.models.iter().any(|(m, _)| *m == held) && !held.is_empty() {
            choose(&mut menu, &held, &held);
        }
        match self.voice.catalog(p.id).cloned() {
            None => {
                let server = choices.server.clone();
                self.voice.fetch(format!("catalog {}", p.id), &view.waker(), move || talking::Fetched::Catalog(p.id.into(), crate::hearing::models(&p, &server, false).map_err(|f| f.short())));
                menu.rule();
                menu.add("Reading its list of models…", Offer::Command(Command::Talk));
                menu.off();
            }
            Some(Err(why)) => {
                menu.rule();
                menu.add(format!("Its list could not be read: {why}"), Offer::Command(Command::Talk));
                menu.off();
            }
            Some(Ok(list)) => {
                let more: Vec<_> = list.iter().filter(|(m, _)| !p.models.iter().any(|(k, _)| k == m)).collect();
                if !more.is_empty() {
                    menu.heading(format!("All it lists · {}", more.len()));
                    for (model, name) in more {
                        let shown = if name == model { model.clone() } else { format!("{name} ({model})") };
                        choose(&mut menu, model, &shown);
                    }
                }
            }
        }
        menu.rule();
        menu.add("Type a Model's Name…", Offer::VoiceTypeModel(i));
        self.offer_at(view, menu, Some(under));
    }

    /// Where words would go now: the field or the Terminal with the keys,
    /// if nothing covers it.
    fn voice_front(&self) -> Option<talking::Target> {
        let covered = self.confirmation.is_some()
            || self.notes.is_some()
            || self.pull_request.is_some()
            || self.computers.is_some()
            || self.screen.is_some()
            || self.finding.is_some()
            || self.agent_picker.is_some()
            || self.agents_card.is_some()
            || self.renaming.is_some()
            || self.hooking.is_some()
            || self.usage_popover.is_some()
            || self.starting.choosing();
        if covered {
            return None;
        }
        if self.starting.writing() {
            return Some(talking::Target::NewWork);
        }
        if self.changes.is_some() || self.files.is_some() && !self.for_terminal(&Event::Key(native::Key::default())) {
            return None;
        }
        let bar = self.bar.as_ref()?;
        if bar.browsers.active.is_some() || self.chats.typing(&self.connection, bar) {
            return None;
        }
        if self.talks.typing(&self.connection, bar) {
            return bar.selection().map(|id| talking::Target::Chat(self.connection.clone(), id));
        }
        let pane = self.panes.get(self.focused)?;
        if pane.talk || pane.copying() || pane.finding().is_some() || bar.selection() != Some(pane.id) {
            return None;
        }
        Some(talking::Target::Terminal(self.connection.clone(), pane.id))
    }

    /// Whether a card covers talking's controls.
    fn voice_covered(&self) -> bool {
        self.voice_front().is_none() && (self.has_dialog() && !self.starting.writing() || self.usage_popover.is_some())
    }

    /// The field a microphone at a point belongs to.
    fn voice_target_at(&self, x: f64, y: f64) -> Option<talking::Target> {
        if self.starting.writing() {
            return Some(talking::Target::NewWork);
        }
        let bar = self.bar.as_ref()?;
        let shown = bar.panes().iter().find(|s| s.part.contains(x, y) && self.talks.covers(&self.connection, bar, s.id))?;
        Some(talking::Target::Chat(self.connection.clone(), shown.id))
    }

    /// The names talking should know as written: each project's and
    /// workspace's.
    fn voice_names(&self) -> Vec<String> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let mut names: Vec<String> = Vec::new();
        for w in &bar.projects.workspaces {
            let project = w.project.rsplit('/').next().unwrap_or_default();
            for name in [project, w.name.as_str()] {
                if !name.is_empty() && !names.iter().any(|n| n == name) {
                    names.push(name.to_owned());
                }
            }
        }
        names
    }

    /// An event, before anything else has it: whether talking took it.
    pub(super) fn voice_input(&mut self, view: View, event: &Event) -> bool {
        self.voice_sync(view);
        if !self.voice.possible() {
            return false;
        }
        let now = Instant::now();
        let taken = match event {
            Event::Wake => {
                let names = self.voice_names();
                if self.voice.wake(&view.waker(), &names, now) {
                    view.request_frame();
                }
                false
            }
            Event::Key(key) => {
                let (front, names) = (self.voice_front(), self.voice_names());
                self.voice.key(key, front, &names, &view.waker(), now)
            }
            Event::Command(n) if Command::numbered(*n) == Some(Command::Talk) => {
                let (front, names) = (self.voice_front(), self.voice_names());
                self.voice.toggle(front, &names, &view.waker(), now);
                true
            }
            Event::Focus(false) => {
                self.voice.blurred(now);
                false
            }
            Event::Mouse(mouse) => self.voice_mouse(view, mouse, now),
            Event::Left => {
                if self.voice.hover(None) {
                    view.request_frame();
                }
                false
            }
            _ => false,
        };
        self.voice_after(view, now);
        if taken {
            view.request_frame();
        }
        taken
    }

    fn voice_mouse(&mut self, view: View, mouse: &native::Mouse, now: Instant) -> bool {
        let at = talking::hit(mouse.x, mouse.y).filter(|_| !self.voice_covered());
        match mouse.kind {
            MouseKind::Moved => {
                let hit = at.map(|(hit, _)| hit);
                if self.voice.hover(hit) {
                    let look = talking::look();
                    view.tool_tip(hit.and_then(|hit| hit.tip(look.listening, look.refused)).as_deref());
                    view.request_frame();
                }
                if at.is_some() {
                    native::set_pointer(Pointer::Link);
                    return true;
                }
                false
            }
            MouseKind::Down if mouse.button == 0 => {
                let Some((hit, _)) = at else { return false };
                self.voice.pressed = Some(hit);
                if hit == Hit::Mic {
                    let target = self.voice_target_at(mouse.x, mouse.y);
                    // The chat it is in has the keys from now.
                    if let Some(talking::Target::Chat(_, id)) = &target
                        && self.bar.as_ref().and_then(Bar::selection) != Some(*id)
                    {
                        self.look_at(view, *id);
                    }
                    let names = self.voice_names();
                    self.voice.hit(Hit::Mic, target, &names, &view.waker(), now);
                }
                true
            }
            MouseKind::Dragged => self.voice.pressed.is_some(),
            MouseKind::Up if mouse.button == 0 => {
                let Some(held) = self.voice.pressed.take() else { return false };
                match held {
                    Hit::Mic => self.voice.release(now, true),
                    Hit::Who => {
                        if let Some((Hit::Who, under)) = at {
                            self.voice_who_menu(view, under);
                        }
                    }
                    hit if at.is_some_and(|(at, _)| at == hit) => {
                        let names = self.voice_names();
                        self.voice.hit(hit, None, &names, &view.waker(), now);
                    }
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    /// Lands the words that came to their end, opens what a note offers,
    /// and wakes the window when talking next needs it.
    fn voice_after(&mut self, view: View, now: Instant) {
        for landing in self.voice.take_landing() {
            self.voice_land(view, landing, now);
        }
        for page in self.voice.take_opening() {
            if page == talking::RAW {
                self.voice_raw(view);
            } else if page == talking::SETTINGS {
                self.settings_section(view, "voice");
            } else if page == talking::LANGUAGE {
                if self.screen.is_none() {
                    self.toggle_settings(view);
                }
                let now = crate::app::settings_screen::Now { settings: &self.settings, chosen: self.remembered };
                if let Some(card) = &mut self.screen {
                    card.show_voice(&now, self.size, self.glyphs.scale);
                }
            } else if self.control {
                self.links_opened.push(page.to_owned());
            } else if let Err(reason) = native::open_url(page) {
                eprintln!("moonship: {reason}");
            }
        }
        self.voice.schedule(&view.waker(), now);
        self.voice_sync(view);
    }

    /// The words a model tidied, put back as they were heard: where they
    /// still stand as tidied, just before the cursor.
    fn voice_raw(&mut self, view: View) {
        let Some((target, tidied, raw)) = self.voice.tidied.take() else { return };
        let Some(editor) = self.voice_editor(&target) else { return };
        let cursor = editor.field.cursor;
        let value = editor.field.value.clone();
        let Some(start) = value.get(..cursor).and_then(|before| before.rfind(tidied.as_str())).filter(|at| at + tidied.len() == cursor) else { return };
        editor.field.anchor = start;
        editor.insert(&raw);
        match &target {
            talking::Target::Chat(route, id) => {
                if let Some(composer) = self.talks.composer(route, *id) {
                    composer.keep();
                }
            }
            talking::Target::NewWork => self.starting.keep(),
            _ => {}
        }
        view.request_frame();
    }

    /// The field words go in, if it is still there.
    fn voice_editor(&mut self, target: &talking::Target) -> Option<&mut Editor> {
        match target {
            talking::Target::Chat(route, id) => self.talks.composer(route, *id).map(|c| &mut c.editor),
            talking::Target::NewWork => self.starting.card_mut().map(|card| &mut card.composer.editor),
            talking::Target::Terminal(..) | talking::Target::Test => None,
        }
    }

    /// Puts what was heard where it goes: at the cursor of its field, as a
    /// step of its own to undo, or at the Terminal's cursor as a paste.
    /// Where the field went, it goes on the clipboard.
    fn voice_land(&mut self, view: View, landing: Landing, now: Instant) {
        let Landing { target, text, then_return } = landing;
        let in_front = self.voice_front().is_some_and(|front| front.same(&target));
        let landed = match &target {
            talking::Target::Terminal(route, id) => {
                let index = self.panes.iter().position(|pane| pane.id == *id).filter(|_| route.same(&self.connection));
                match index {
                    Some(index) => {
                        // One line: a Return never goes with it.
                        let line = text.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                        // A space before it where it would touch a word
                        // left of the cursor.
                        let before = self.panes.get(index).map(|pane| {
                            let live = lock(&pane.live);
                            let (cursor, rows) = (live.screen.cursor(), usize::from(live.screen.size().1));
                            if cursor.row >= rows {
                                return String::new();
                            }
                            live.screen.line(cursor.row).get(..cursor.col).map(|cells| cells.iter().map(|cell| live.screen.text(cell)).collect()).unwrap_or_default()
                        });
                        let (lead, _) = talking::words::spacing(before.as_deref().unwrap_or_default(), &line, "");
                        let line = format!("{lead}{line}");
                        self.terminal_paste(view, index, line);
                        true
                    }
                    None => false,
                }
            }
            field => match self.voice_editor(field) {
                Some(editor) => {
                    editor.heard = None;
                    let f = &editor.field;
                    let (start, end) = f.selection().unwrap_or((f.cursor, f.cursor));
                    let before = f.value.get(..start).unwrap_or_default();
                    let after = f.value.get(end..).unwrap_or_default();
                    let (lead, trail) = talking::words::spacing(before, &text, after);
                    let spaced = format!("{lead}{text}{trail}");
                    editor.insert(&spaced)
                }
                None => false,
            },
        };
        if !landed {
            if let Err(reason) = view.set_pasteboard_text(&text) {
                eprintln!("moonship: {reason}");
            }
            self.voice.lost(now);
            return;
        }
        match &target {
            talking::Target::Chat(route, id) => {
                if let Some(composer) = self.talks.composer(route, *id) {
                    composer.keep();
                }
            }
            talking::Target::NewWork => self.starting.keep(),
            talking::Target::Terminal(..) | talking::Target::Test => {}
        }
        // Where Return sends, and the field is still the one in front, it
        // goes as if pressed.
        if then_return && in_front {
            let enter = native::Key { kind: Some(KeyKind::Down), code: 0x24, ..native::Key::default() };
            match target {
                talking::Target::NewWork => {
                    self.starting_input(view, &Event::Key(enter));
                }
                talking::Target::Chat(..) => {
                    self.chat_input(view, &Event::Key(enter));
                }
                talking::Target::Terminal(..) | talking::Target::Test => {}
            }
        }
        view.request_frame();
    }

    /// Before a frame: what talking draws, and the words heard shown in
    /// the field they go in.
    pub(super) fn voice_frame(&mut self) {
        if !self.voice.possible() {
            return;
        }
        let now = Instant::now();
        self.voice.frame(now);
        let ghost = self.voice.ghost(now);
        if let Some(was) = self.voice.shown.take()
            && ghost.as_ref().is_none_or(|(target, _)| !target.same(&was))
            && let Some(editor) = self.voice_editor(&was)
        {
            editor.heard = None;
        }
        if let Some((target, shown)) = ghost {
            if let Some(editor) = self.voice_editor(&target) {
                // Shown as it will land: a space where it would touch a word.
                let mut shown = shown;
                let f = &editor.field;
                let before = f.value.get(..f.cursor).unwrap_or_default();
                if !shown.text.is_empty() && talking::words::spacing(before, &shown.text, "").0 == " " {
                    shown.text.insert(0, ' ');
                    shown.settled += 1;
                }
                editor.heard = Some(shown);
            }
            self.voice.shown = Some(target);
        }
    }

    /// Draws what talking shows over a Terminal it listens into.
    pub(super) fn draw_voice(&self, over: &mut Vec<Mark<'_>>) {
        let look = talking::look();
        let id = look.terminal.as_ref().map(|(id, ..)| *id).or(look.note_terminal);
        let (Some(id), Some(bar)) = (id, &self.bar) else { return };
        if self.voice_covered() {
            return;
        }
        if let Some(shown) = bar.panes().iter().find(|s| s.id == id) {
            talking::terminal(id, shown.room, self.glyphs.scale, &self.theme, over);
        }
    }

    /// Talking in words, for the seam.
    pub(super) fn describe_voice(&self, rows: &mut String) {
        self.voice.describe(Instant::now(), rows);
    }
}
