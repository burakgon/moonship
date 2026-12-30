//! What a chat says of a turn that failed and of a plan that is used up, and
//! what a press there does. Stand-ins tell what each plan has left.
use super::carrying_on::starts;
use super::foot::{computer, plan, window};
use super::sleeping::put_away;
use super::talking::play;
use super::*;

/// The agent's own account with nothing of its week left, whose fallback is
/// Personal, which has most of its own; and a window with the conversation
/// `script` in front, once it knows both plans.
fn with_plans(host: &Client, script: &str) -> (String, App) {
    let own = format!("[claude]\nname = Work\nprogram = {}\nenvironment = USED=100\nfallback = claude@personal\n\n", host.0.join("plan").display());
    computer(host, &(own + &plan(host, "personal", "Personal", 10)));
    let id = play(host, script);
    let mut app = window(host, true);
    host.ok(&["focus", &id]);
    see(&mut app, "\ntalk-composer ");
    (id, app)
}

/// A turn that failed: `note` is what its note says beside its id. With a
/// `limit` its plan stopped it, as its agent tells that.
fn failed(note: &str, limit: Option<&str>) -> String {
    let models = r#"{"id":"model","name":"Model","value":"opus","shown":"Opus 5.6","choices":[{"id":"opus","name":"Opus 5.6"},{"id":"sonnet","name":"Sonnet 5.6"}]}"#;
    let can = if limit.is_some() { r#","go-on""# } else { "" };
    let limit = limit.map(|limit| format!(r#","state":{{"limit":{limit},"usedUp":true}}"#)).unwrap_or_default();
    format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer"{can}],"form":"chat","options":[{models}]}}}}
{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Mend it","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-90000}},{{"id":"x1","kind":"text","turn":"t1","text":"The flag is per pane now."}},{{"id":"n1","kind":"note","turn":"t1",{note}}}]{limit}}}
{{"after":0,"end":"failed"}}
"#
    )
}

/// What goes on after a failure is told to look first; after a plan that was
/// used up it is not.
const WORDS: [&str; 2] = ["Go on where you left off", "Continue where you left off"];

/// The messages with which the conversation went on.
fn went_on(host: &Client, id: &str) -> usize {
    host.ok(&["chat", "read", id, "--json"]).lines().filter(|line| line.contains(r#""kind":"user""#) && WORDS.iter().any(|words| line.contains(words))).count()
}

#[test]
fn a_turn_that_failed_says_why_and_goes_on_with_another_model_chosen_there() {
    let host = Client::new();
    let busy = r#""tone":"bad","text":"Claude is overloaded at the moment.","more":"API Error: 529 Overloaded","failure":{"kind":"busy","status":529},"action":{"id":"carry-on","name":"Continue"},"actions":[{"id":"carry-on","name":"Continue"},{"id":"other-model","name":"Choose Model…"}]"#;
    let (id, mut app) = with_plans(&host, &failed(busy, None));
    see(&mut app, "\ntalk-note-button n1/carry-on ");
    let scene = app.scene();
    let said: Vec<&str> = scene.lines().filter(|line| line.starts_with("talk-note n1 ")).collect();
    assert!(said.len() == 2 && said[0].ends_with(" Claude is overloaded at the moment.") && said[1].ends_with(" API Error: 529 Overloaded"), "{scene}");
    // One button and the dots, in which the rest is, once the window knows
    // that another model can be chosen here.
    let buttons = |scene: &str| scene.lines().filter_map(|line| line.strip_prefix("talk-note-button n1/")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect::<Vec<_>>();
    until(|| buttons(&app.scene()) == ["Continue", "More"]);
    assert_eq!(app.menu_from("talk-note-button n1/more"), ["Choose Model…", "Copy What It Said"]);
    app.choose("Choose Model…");
    see(&mut app, "\nagent-picker fixed ");
    app.click("picker-model 1");
    // The button says what goes on, and a press goes on once.
    until(|| buttons(&app.scene()).first().is_some_and(|name| name == "Continue with Sonnet 5.6"));
    app.click("talk-note-button n1/carry-on");
    until(|| went_on(&host, &id) == 1);
    until(|| !app.scene().contains("\ntalk-note-button n1/"));
    assert!(app.scene().contains(" Claude is overloaded at the moment."), "{}", app.scene());
}

/// Where the account is signed out its agent's own sign-in opens beside the
/// chat, and the turn goes on by itself as soon as the account is signed in.
#[test]
fn sign_in_under_a_failed_turn_opens_the_agents_own_and_the_turn_goes_on_once() {
    let host = Client::new();
    let out = r#""tone":"bad","text":"Claude Code is not signed in, or its sign-in is over.","failure":{"kind":"signin","status":401},"action":{"id":"sign-in","name":"Sign In"},"actions":[{"id":"sign-in","name":"Sign In"},{"id":"other-account","name":"Continue with Another Agent…"}]"#;
    let (id, mut app) = with_plans(&host, &failed(out, None));
    see(&mut app, "\ntalk-note-button n1/sign-in ");
    assert_eq!(app.menu_from("talk-note-button n1/more"), ["Continue with Another Agent…", "Copy What It Said"]);
    put_away(&mut app);
    assert_eq!((starts(&host).len(), went_on(&host, &id)), (0, 0));
    app.click("talk-note-button n1/sign-in");
    until(|| !starts(&host).is_empty());
    assert_eq!(starts(&host), ["100 -- /login"]);
    until(|| went_on(&host, &id) == 1);
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!((starts(&host).len(), went_on(&host, &id)), (1, 1));
}

/// A chat with the stand-in of `agent`, for which nobody is signed in, once
/// `words` came to nothing there.
fn signed_out(host: &Client, agent: &str, stand_in: &str, words: &str) -> App {
    install_in(host, &format!(".local/bin/{agent}"), stand_in);
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    std::fs::write(host.0.join("codex-signed-out"), "").unwrap();
    let chat = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--agent", agent]).current_dir(&orbit).output().unwrap();
    assert!(chat.status.success(), "{chat:?}");
    let mut app = super::talking::open(host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask(&format!("commit {words}"));
    super::talking::press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| app.scene().contains("/sign-in-here "));
    app
}

/// Presses the button of its failure.
fn signs_in(app: &mut App) {
    let scene = app.scene();
    let button = scene.lines().filter_map(|line| line.strip_prefix("talk-note-button ")).find_map(|line| line.split(' ').next().filter(|id| id.ends_with("/sign-in-here"))).unwrap_or_else(|| panic!("{scene}"));
    app.click(&format!("talk-note-button {button}"));
}

/// Nobody is signed in to Codex: a press in its chat opens the page in the
/// person's browser, once, and what was written goes by itself after that.
#[test]
fn a_signed_out_codex_signs_in_from_its_chat_and_what_was_written_goes() {
    let host = Client::new();
    let mut app = signed_out(&host, "codex", include_str!("../chat/shared.pl"), "mend it");
    signs_in(&mut app);
    until(|| super::accounts_elsewhere::pages(&mut app).len() == 1);
    assert!(super::accounts_elsewhere::pages(&mut app)[0].starts_with("https://auth.openai.com/oauth/authorize?"));
    see(&mut app, "\ntalk-card choice-decline ");
    assert!(app.scene().contains("Waiting for you to sign in."), "{}", app.scene());
    std::fs::write(host.0.join("codex-typed"), "").unwrap();
    until(|| app.scene().contains("You said: mend it"));
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-note-button ") && !scene.contains("\ntalk-card ") && !scene.contains("not signed in"), "{scene}");
    assert_eq!(super::accounts_elsewhere::pages(&mut app).len(), 1);
}

/// The code of Claude Code's page is pasted into the card, whose field has the
/// keys already, and what was written goes by itself.
#[test]
fn a_signed_out_claude_code_takes_the_code_of_its_page_on_a_card_of_its_chat() {
    let host = Client::new();
    let mut app = signed_out(&host, "claude", include_str!("../chat/claude.pl"), "signin please");
    signs_in(&mut app);
    until(|| app.scene().lines().any(|line| line.starts_with("talk-key CODE ") && line.ends_with(" plain 0 letters keys")));
    super::accounts_elsewhere::paste_code(&mut app, "right#one");
    until(|| app.scene().contains("You said: signin please"));
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-card ") && !scene.contains("not signed in") && !scene.contains("right#one"), "{scene}");
    // Its own program opens the page of one who sits at its computer.
    assert_eq!((super::accounts_elsewhere::pages(&mut app).len(), super::talking::written(&scene).unwrap_or_default().as_str()), (0, ""));
}

/// A used-up plan is no failure: which limit, until when and what the other
/// account has left stand over the field, with the rest behind the dots.
#[test]
fn a_used_up_plan_says_which_limit_and_until_when_and_puts_the_conversation_away_until_then() {
    let host = Client::new();
    let note = r#""tone":"warn","text":"Your 5-hour limit is used up.","more":"You've hit your session limit","failure":{"kind":"limit","until":7200000,"name":"5-hour limit"},"action":{"id":"go-on","name":"Go On at the Reset"},"actions":[{"id":"go-on","name":"Go On at the Reset"},{"id":"other-account","name":"Continue with Another Agent…"}]"#;
    let limit = r#"{"until":7200000,"name":"5-hour limit","span":18000000}"#;
    let (_, mut app) = with_plans(&host, &failed(note, Some(limit)));
    app.ask("resize 1600 900");
    // The button beside it tells until when, and it what the other has left:
    // in how many words lies with the letters of this computer.
    let says = |scene: &str| scene.lines().find(|line| line.starts_with("profiles going ")).and_then(|line| Some(line.split_once(" | ")?.1.to_owned())).unwrap_or_default();
    until(|| {
        let said = says(&app.scene());
        said.contains("5-hour limit") && said.ends_with(" used up. Personal has 90% left.")
    });
    let scene = app.scene();
    let names = |scene: &str| scene.lines().filter(|line| line.starts_with("button profiles-going-")).filter_map(|line| Some(line.split_once(" | ")?.1.to_owned())).collect::<Vec<_>>();
    let until_when = names(&scene)[0].strip_prefix("Go On at ").unwrap_or_else(|| panic!("{scene}")).to_owned();
    assert_eq!(names(&scene)[1..], ["Continue with Personal", "More"]);
    // It is said once: the note of it is there again when the line goes.
    assert!(!scene.contains("\ntalk-note n1 "), "{scene}");
    // In a narrow window it says less, and all of it can still be pressed.
    app.ask("resize 700 700");
    app.still();
    let scene = app.scene();
    let (line, last) = (rect_of(&scene, "talk-notice "), rect_of(&scene, "button profiles-going-more "));
    assert!(last[0] + last[2] <= line[0] + line[2] && names(&scene).len() >= 2, "{scene}");
    app.ask("resize 1280 800");
    app.still();
    let said = says(&app.scene());
    assert!(said.contains("5-hour limit") && said.contains(" used up"), "{}", app.scene());
    let snooze = format!("Snooze Until {until_when}");
    assert_eq!(app.menu_from("button profiles-going-more"), ["Continue with Another Agent…", snooze.as_str(), "Copy What It Said"]);
    app.choose(&snooze);
    see(&mut app, " Snoozed 1\n");
}

/// A Stop that is not heard: after ten seconds the line over the field names
/// what ends with the agent, and its button ends it.
#[test]
fn an_agent_that_does_not_hear_stop_is_ended_from_the_line_that_says_so() {
    let host = Client::new();
    let script = r#"{"agent":"claude","name":"Claude Code","deaf":true}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"u1","kind":"user","text":"Run the tests","files":[],"state":"sent"},{"id":"t1","kind":"turn","began":-9000},{"id":"s1","kind":"step","turn":"t1","verb":"run","title":"Running","what":"npm run dev","state":"doing","background":true},{"id":"s2","kind":"step","turn":"t1","verb":"run","title":"Running","what":"npm test","state":"doing"}]}
"#;
    play(&host, script);
    let mut app = window(&host, true);
    see(&mut app, "\ntalk-dock stop ");
    // Just as it takes Send's place a press on it is for Send.
    std::thread::sleep(std::time::Duration::from_millis(800));
    app.click("talk-dock stop");
    see(&mut app, " unheard | Claude Code does not hear Stop. What it has at work ends with it: npm run dev.");
    let scene = app.scene();
    assert!(!scene.contains("has not stopped yet") && scene.contains("\ntalk-step s2 "), "{scene}");
    app.click("talk-dock end");
    until(|| {
        let scene = app.scene();
        !scene.contains(" unheard | ") && scene.contains(" Stopped after ")
    });
}
