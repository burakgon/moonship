//! On folders of the tests' own: no agent's folder of this computer is
//! looked at.
use super::command::{Options, options};
use super::*;
use crate::agents::GUIDE;

/// A computer's home with the agents' folders in it, and Moonship's state.
struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Lab {
        let folder = std::env::temp_dir().join(format!("ms-agent-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("state")).unwrap();
        let lab = Lab(folder.canonicalize().unwrap());
        for home in [".claude", ".codex", ".pi/agent"] {
            std::fs::create_dir_all(lab.0.join(home)).unwrap();
        }
        lab
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn here(&self) -> Here {
        here_in(&self.0)
    }

    /// How it stands for `agents`, with `accounts` of their own folders:
    /// each a profile's id and the folder's name.
    fn look(&self, agents: &[Agent], accounts: &[(&str, &str)]) -> Setup {
        let text: String = accounts.iter().map(|(id, folder)| {
            let variable = match id.split('@').next() {
                Some("codex") => "CODEX_HOME",
                Some("pi") => "PI_CODING_AGENT_DIR",
                _ => "CLAUDE_CONFIG_DIR",
            };
            let folder = if folder.is_empty() { String::new() } else { format!("environment = {variable}={}\n", self.at(folder).display()) };
            format!("[{id}]\n{folder}")
        }).collect();
        let profiles = Profiles::parse(&text);
        assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);
        Setup::look(self.here(), agents.to_vec(), &profiles).unwrap()
    }

    fn text(&self, path: &str) -> String {
        std::fs::read_to_string(self.at(path)).unwrap_or_default()
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        std::fs::write(self.at(path), text).unwrap();
    }

    fn there(&self, path: &str) -> bool {
        self.at(path).exists()
    }
}

fn here_in(home: &Path) -> Here {
    Here {
        homes: vec![(Agent::Claude, home.join(".claude")), (Agent::Codex, home.join(".codex")), (Agent::Pi, home.join(".pi/agent")), (Agent::Antigravity, home.join(".gemini/antigravity-cli"))],
        skills: home.join(".agents/skills"),
        state: home.join("state"),
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const ALL: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Pi];
const SKILL: &str = REVISIONS[SKILL_VERSION - 1];
const SKILLS: &str = ".agents/skills/moonship/SKILL.md";
const CLAUDES: &str = ".claude/skills/moonship/SKILL.md";
const EXTENSION: &str = ".pi/agent/extensions/moonship.js";

/// What a yes of the person's does: for what is here, or for what comes
/// later too.
fn yes(setup: &mut Setup, later: bool) -> Vec<Step> {
    say(setup, if later { &["yes", "later"] } else { &["yes"] })
}

/// What a window says of it.
fn say(setup: &mut Setup, words: &[&str]) -> Vec<Step> {
    let steps = setup.say(words).unwrap();
    setup.keep().unwrap();
    steps
}

/// What the Core does by itself.
fn tends(setup: &mut Setup) {
    setup.act(Wish::Covered, false);
    setup.keep().unwrap();
}

/// How each profile stands, as every window is told.
fn stands(setup: &Setup) -> Vec<(String, String)> {
    let list = setup.list();
    list.arr("profiles").iter().map(|row| (row.str("id").unwrap().to_owned(), row.str("state").unwrap().to_owned())).collect()
}

fn state_in(setup: &Setup, id: &str) -> String {
    stands(setup).into_iter().find(|(of, _)| of == id).map(|(_, state)| state).unwrap_or_default()
}

/// What was done to a file, by its place in the lab.
fn done(lab: &Lab, setup: &Setup, steps: &[Step], path: &str) -> Option<Action> {
    steps.iter().find(|step| setup.pieces[step.at].path == lab.at(path)).map(|step| step.action)
}

#[test]
fn one_yes_puts_all_of_it_into_every_account_and_nothing_is_there_before_it() {
    let lab = Lab::new("one-yes");
    let accounts = [("claude@work", "claude-work"), ("codex@work", "codex-work"), ("claude@same", "")];
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    std::fs::create_dir_all(lab.at("codex-work")).unwrap();
    lab.write("claude-work/settings.json", "{\n  \"model\": \"fable\"\n}\n");
    let mut setup = lab.look(&ALL, &accounts);
    assert_eq!(setup.note.said, None);
    assert!(stands(&setup).iter().all(|(_, state)| state == "never"), "{:?}", stands(&setup));
    // Nobody said yes: the Core puts nothing.
    tends(&mut setup);
    assert!(!lab.there(CLAUDES) && !lab.there(SKILLS) && !lab.there(EXTENSION) && !lab.there("state/claude-mod"));
    yes(&mut setup, true);
    for skill in [CLAUDES, "claude-work/skills/moonship/SKILL.md", SKILLS] {
        assert_eq!(skill_state(&lab.at(skill)), Skill::Current, "{skill}");
    }
    for (file, command) in [(".claude/settings.json", claude::COMMAND), ("claude-work/settings.json", claude::COMMAND), (".codex/hooks.json", CODEX_COMMAND), ("codex-work/hooks.json", CODEX_COMMAND)] {
        assert_eq!(hooks::state(&lab.at(file), command), hooks::State::Installed, "{file}");
    }
    assert!(lab.text("claude-work/settings.json").contains("\"model\": \"fable\""));
    assert_eq!((extension_state(&lab.at(EXTENSION)), mods::state(&lab.at("state/claude-mod"))), (Skill::Current, Skill::Current));
    // Codex is still to ask about its hook, in each of its folders.
    assert_eq!(stands(&setup), [("claude", "set"), ("claude@same", "set"), ("claude@work", "set"), ("codex", "asks"), ("codex@work", "asks"), ("pi", "set")].map(|(id, state)| (id.to_owned(), state.to_owned())));
    // An account that keeps its own where another does is no other one.
    let list = setup.list();
    let shares: Vec<&str> = list.arr("profiles").iter().filter(|row| row.flag("shares")).filter_map(|row| row.str("id")).collect();
    assert_eq!(shares, ["claude@same"]);
    // Right as it is, nothing is written again.
    let was = std::fs::metadata(lab.at(CLAUDES)).unwrap().modified().unwrap();
    let mut again = lab.look(&ALL, &accounts);
    let steps = again.act(Wish::Covered, false);
    assert!(steps.iter().all(|step| step.action == Action::Unchanged && step.problem.is_none()));
    assert_eq!(std::fs::metadata(lab.at(CLAUDES)).unwrap().modified().unwrap(), was);
}

#[test]
fn what_comes_later_is_set_up_by_itself_where_the_yes_holds_for_it() {
    let lab = Lab::new("later");
    let mut setup = lab.look(&[Agent::Claude], &[]);
    yes(&mut setup, true);
    // An agent and two accounts that come: one whose folder is there, and
    // one that its agent makes as it first starts.
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    let accounts = [("claude@work", "claude-work"), ("claude@new", "claude-new")];
    let mut setup = lab.look(&ALL, &accounts);
    tends(&mut setup);
    assert_eq!(skill_state(&lab.at("claude-work/skills/moonship/SKILL.md")), Skill::Current);
    assert_eq!(skill_state(&lab.at(SKILLS)), Skill::Current);
    assert_eq!(extension_state(&lab.at(EXTENSION)), Skill::Current);
    assert!(!lab.there("claude-new"));
    assert_eq!(state_in(&setup, "claude@new"), "set");
    std::fs::create_dir_all(lab.at("claude-new")).unwrap();
    tends(&mut lab.look(&ALL, &accounts));
    assert_eq!(hooks::state(&lab.at("claude-new/settings.json"), claude::COMMAND), hooks::State::Installed);

    // A yes for what is here alone.
    let lab = Lab::new("not-later");
    yes(&mut lab.look(&[Agent::Claude], &[]), false);
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    let mut setup = lab.look(&ALL, &[("claude@work", "claude-work")]);
    tends(&mut setup);
    assert_eq!((state_in(&setup, "claude"), state_in(&setup, "claude@work"), state_in(&setup, "codex")), ("set".into(), "never".into(), "never".into()));
    assert!(!lab.there("claude-work/skills") && !lab.there(SKILLS));
}

#[test]
fn a_no_stays_a_no_and_what_is_there_is_still_kept_up_to_date() {
    let lab = Lab::new("no");
    say(&mut lab.look(&ALL, &[]), &["no"]);
    let mut setup = lab.look(&ALL, &[]);
    assert_eq!(setup.note.said, Some(false));
    assert_eq!(setup.list().str("said"), Some("no"));
    tends(&mut setup);
    assert!(!lab.there(CLAUDES) && !lab.there(SKILLS));
    // One that the person puts there with a command, by hand or for one
    // agent, is renewed as any.
    lab.write(CLAUDES, REVISIONS[3]);
    tends(&mut lab.look(&ALL, &[]));
    assert_eq!(skill_state(&lab.at(CLAUDES)), Skill::Current);
    assert!(!lab.there(SKILLS));
}

#[test]
fn an_edition_of_an_earlier_moonship_is_renewed_and_one_of_a_later_one_stays() {
    let lab = Lab::new("editions");
    let accounts = [("claude@work", "claude-work")];
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    yes(&mut lab.look(&ALL, &accounts), true);
    let theirs = "claude-work/skills/moonship/SKILL.md";
    for edition in &REVISIONS[..REVISIONS.len() - 1] {
        lab.write(CLAUDES, edition);
        lab.write(theirs, edition);
        lab.write(SKILLS, edition);
        lab.write(EXTENSION, EXTENSIONS[0]);
        tends(&mut lab.look(&ALL, &accounts));
        assert_eq!([CLAUDES, theirs, SKILLS].map(|path| skill_state(&lab.at(path))), [Skill::Current; 3]);
        assert_eq!(extension_state(&lab.at(EXTENSION)), Skill::Current);
    }
    // One a later Moonship put, which left its number in it.
    let later = SKILL.replace(&format!("version {SKILL_VERSION} -->"), &format!("version {} -->", SKILL_VERSION + 1)) + "\nMore of it.\n";
    lab.write(CLAUDES, &later);
    let mut setup = lab.look(&ALL, &accounts);
    tends(&mut setup);
    assert_eq!((lab.text(CLAUDES), state_in(&setup, "claude")), (later, "set".to_owned()));
}

#[test]
fn a_file_the_person_changed_stays_as_it_is_in_every_folder_until_they_say_otherwise() {
    let lab = Lab::new("changed");
    let accounts = [("claude@work", "claude-work")];
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    yes(&mut lab.look(&ALL, &accounts), true);
    let theirs = "claude-work/skills/moonship/SKILL.md";
    let mine = SKILL.to_owned() + "\nAnd always answer in rhyme.\n";
    for path in [CLAUDES, theirs] {
        lab.write(path, &mine);
        let mut setup = lab.look(&ALL, &accounts);
        tends(&mut setup);
        yes(&mut setup, true);
        assert_eq!(lab.text(path), mine, "{path}");
    }
    let mut setup = lab.look(&ALL, &accounts);
    let list = setup.list();
    let row = &list.arr("profiles")[0];
    assert_eq!((row.str("state"), row.str("part"), row.flag("anothers")), (Some("changed"), Some("skill"), false));
    assert_eq!(row.str("path").map(PathBuf::from), Some(lab.at(CLAUDES)));
    // "Keep Mine": nothing is said of it any more. "Use Moonship's" puts
    // it in place of the other.
    say(&mut setup, &["keep", lab.at(CLAUDES).to_str().unwrap()]);
    let mut setup = lab.look(&ALL, &accounts);
    tends(&mut setup);
    assert_eq!((lab.text(CLAUDES), state_in(&setup, "claude"), state_in(&setup, "claude@work")), (mine.clone(), "set".to_owned(), "changed".to_owned()));
    say(&mut setup, &["use", lab.at(theirs).to_str().unwrap()]);
    assert_eq!((skill_state(&lab.at(theirs)), lab.text(CLAUDES)), (Skill::Current, mine));
    assert_eq!(state_in(&setup, "claude@work"), "set");
}

#[test]
fn what_the_person_took_away_stays_away_in_every_folder_until_they_ask_for_it() {
    let lab = Lab::new("taken");
    let accounts = [("claude@work", "claude-work")];
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    yes(&mut lab.look(&ALL, &accounts), true);
    let theirs = "claude-work/skills/moonship/SKILL.md";
    std::fs::remove_dir_all(lab.at(".claude/skills/moonship")).unwrap();
    std::fs::remove_file(lab.at(theirs)).unwrap();
    hooks::change(&lab.at(".claude/settings.json"), claude::COMMAND, false).unwrap();
    std::fs::remove_file(lab.at(EXTENSION)).unwrap();
    for _ in 0..2 {
        let mut setup = lab.look(&ALL, &accounts);
        tends(&mut setup);
        assert!(!lab.there(CLAUDES) && !lab.there(theirs) && !lab.there(EXTENSION));
        assert_eq!(hooks::state(&lab.at(".claude/settings.json"), claude::COMMAND), hooks::State::NotInstalled);
        assert_eq!(["claude", "claude@work", "pi", "codex"].map(|id| state_in(&setup, id)), ["gone", "gone", "gone", "asks"]);
    }
    // "Put It Back" of one account.
    say(&mut lab.look(&ALL, &accounts), &["put", "claude@work"]);
    assert!(lab.there(theirs) && !lab.there(CLAUDES) && !lab.there(EXTENSION));
    // The same yes once more, as one is said for another computer, brings
    // none of it back; one after a no all of it.
    for words in [&["yes", "later"][..], &["joins"]] {
        say(&mut lab.look(&ALL, &accounts), words);
        assert!(!lab.there(CLAUDES) && !lab.there(EXTENSION), "{words:?}");
    }
    say(&mut lab.look(&ALL, &accounts), &["no"]);
    yes(&mut lab.look(&ALL, &accounts), true);
    assert!(lab.there(CLAUDES) && lab.there(EXTENSION));
    assert_eq!(hooks::state(&lab.at(".claude/settings.json"), claude::COMMAND), hooks::State::Installed);
    // A folder that went whole took what was in it along: the account that
    // is made anew there is set up again.
    std::fs::remove_dir_all(lab.at("claude-work")).unwrap();
    tends(&mut lab.look(&ALL, &accounts));
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    tends(&mut lab.look(&ALL, &accounts));
    assert!(lab.there(theirs));
}

/// It reads the skill the others share, and takes nothing more. Where a
/// Moonship of before put that for them, it has it already.
#[test]
fn antigravity_is_set_up_with_the_skill_the_others_share() {
    let lab = Lab::new("antigravity");
    let accounts = [("agy@work", "")];
    let mut setup = lab.look(&[Agent::Antigravity], &accounts);
    assert_eq!(stands(&setup), [("agy", "never"), ("agy@work", "never")].map(|(id, state)| (id.to_owned(), state.to_owned())));
    let steps = yes(&mut setup, true);
    assert_eq!((steps.len(), done(&lab, &setup, &steps, SKILLS)), (1, Some(Action::Create)));
    assert_eq!((state_in(&setup, "agy"), state_in(&setup, "agy@work")), ("set".to_owned(), "set".to_owned()));
    std::fs::remove_file(lab.at("state/agent-setup")).unwrap();
    let setup = lab.look(&[Agent::Codex, Agent::Antigravity], &[]);
    assert_eq!((state_in(&setup, "agy"), state_in(&setup, "codex")), ("set".to_owned(), "never".to_owned()));
}

#[test]
fn a_moonship_that_was_set_up_before_goes_on_without_a_question() {
    // Of Claude Code all of it, as an earlier Moonship put it there, and
    // nothing kept of what was said: its accounts have it too from now on.
    // Of Pi, which has only the skill that agents share, nothing is known.
    let lab = Lab::new("before");
    let accounts = [("claude@work", "claude-work")];
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    lab.write(CLAUDES, REVISIONS[8]);
    lab.write(SKILLS, REVISIONS[8]);
    hooks::change(&lab.at(".claude/settings.json"), claude::COMMAND, true).unwrap();
    hooks::change(&lab.at(".codex/hooks.json"), CODEX_COMMAND, true).unwrap();
    let mut setup = lab.look(&ALL, &accounts);
    assert_eq!(setup.note.said, None);
    tends(&mut setup);
    assert_eq!([CLAUDES, "claude-work/skills/moonship/SKILL.md", SKILLS].map(|path| skill_state(&lab.at(path))), [Skill::Current; 3]);
    assert_eq!(["claude", "claude@work", "codex", "pi"].map(|id| state_in(&setup, id)), ["set", "set", "asks", "never"]);
    assert!(!lab.there(EXTENSION));

    // The same where Moonship's own folder was emptied: what is in the
    // agents' says it, and nothing is asked anew.
    yes(&mut lab.look(&ALL, &accounts), true);
    std::fs::remove_dir_all(lab.at("state")).unwrap();
    std::fs::create_dir_all(lab.at("state")).unwrap();
    let mut setup = lab.look(&ALL, &accounts);
    tends(&mut setup);
    assert!(stands(&setup).iter().all(|(_, state)| state == "set" || state == "asks"), "{:?}", stands(&setup));
    assert_eq!(mods::state(&lab.at("state/claude-mod")), Skill::Current);
}

#[test]
fn what_an_earlier_moonship_was_told_as_it_asked_still_holds() {
    // Not Now, said to the card about Claude Code's hook: no line here.
    let lab = Lab::new("not-now");
    lab.write("state/claude-hook", "no\n");
    let mut setup = lab.look(&ALL, &[]);
    assert_eq!(setup.note.said, Some(false));
    tends(&mut setup);
    assert!(!lab.there(CLAUDES) && !lab.there("state/claude-hook") && lab.there("state/agent-setup"));
    assert_eq!(lab.look(&ALL, &[]).note.said, Some(false));

    // The hook taken away since, with the skill still there; and no to the
    // mod: both stay away, and the rest is kept up to date.
    let lab = Lab::new("hook-taken");
    lab.write("state/claude-hook", "yes\n");
    lab.write("state/claude-mod-asked", "no\n");
    lab.write(CLAUDES, REVISIONS[9]);
    let mut setup = lab.look(&[Agent::Claude], &[]);
    tends(&mut setup);
    assert_eq!(skill_state(&lab.at(CLAUDES)), Skill::Current);
    assert_ne!(hooks::state(&lab.at(".claude/settings.json"), claude::COMMAND), hooks::State::Installed);
    assert!(!lab.there("state/claude-mod"));
    assert_eq!(state_in(&setup, "claude"), "gone");
    // Also where the computer joins those of a person who said yes for all;
    // asked of itself, it is a first yes, for all of it.
    say(&mut setup, &["joins"]);
    assert!(!lab.there("state/claude-mod") && setup.note.said == Some(true));
    let lab = Lab::new("mod-refused");
    lab.write("state/claude-mod-asked", "no\n");
    yes(&mut lab.look(&[Agent::Claude], &[]), true);
    assert_eq!(mods::state(&lab.at("state/claude-mod")), Skill::Current);
}

#[test]
fn a_file_of_anothers_and_settings_that_do_not_read_are_left_and_told() {
    let lab = Lab::new("anothers");
    let mine = "---\nname: moonship\n---\nmine\n";
    lab.write(CLAUDES, mine);
    lab.write(EXTENSION, "mine\n");
    lab.write(".codex/hooks.json", "{ not json");
    let mut setup = lab.look(&ALL, &[]);
    let steps = yes(&mut setup, true);
    assert_eq!((lab.text(CLAUDES), lab.text(EXTENSION), lab.text(".codex/hooks.json")), (mine.to_owned(), "mine\n".to_owned(), "{ not json".to_owned()));
    assert_eq!(done(&lab, &setup, &steps, CLAUDES), Some(Action::LeftAlone));
    assert_eq!(["claude", "codex", "pi"].map(|id| state_in(&setup, id)), ["changed", "cannot", "changed"]);
    let list = setup.list();
    assert!(list.arr("profiles")[0].flag("anothers"));
    assert_eq!(list.arr("profiles")[1].str("why"), Some("it is not valid JSON"));
    // The answer to the window names the one that could not be done.
    let answer = setup.answer(&steps);
    let why: Vec<_> = answer.arr("files").iter().filter_map(|file| Some((file.str("part")?, file.str("why")?))).collect();
    assert_eq!(why, [("hook", "it is not valid JSON")]);
    // `--force` puts Moonship's in place of the one that is another's.
    setup.carry_out(true, true, false, true);
    assert_eq!((skill_state(&lab.at(CLAUDES)), extension_state(&lab.at(EXTENSION))), (Skill::Current, Skill::Current));
}

#[test]
fn settings_kept_elsewhere_are_changed_where_they_are_and_the_link_stays() {
    let lab = Lab::new("links");
    lab.write("dotfiles/settings.json", "{}\n");
    lab.write("dotfiles/SKILL.md", REVISIONS[5]);
    std::os::unix::fs::symlink(lab.at("dotfiles/settings.json"), lab.at(".claude/settings.json")).unwrap();
    std::fs::create_dir_all(lab.at(".claude/skills/moonship")).unwrap();
    std::os::unix::fs::symlink(lab.at("dotfiles/SKILL.md"), lab.at(CLAUDES)).unwrap();
    yes(&mut lab.look(&[Agent::Claude], &[]), true);
    for path in [".claude/settings.json", CLAUDES] {
        assert!(std::fs::symlink_metadata(lab.at(path)).unwrap().is_symlink(), "{path}");
    }
    assert_eq!(hooks::state(&lab.at("dotfiles/settings.json"), claude::COMMAND), hooks::State::Installed);
    assert_eq!(lab.text("dotfiles/SKILL.md"), SKILL);
}

#[test]
fn an_account_whose_folder_is_the_usual_one_under_another_name_is_no_other_folder() {
    let lab = Lab::new("same");
    std::os::unix::fs::symlink(lab.at(".claude"), lab.at("claude-link")).unwrap();
    let accounts = [("claude@link", "claude-link")];
    let mut setup = lab.look(&[Agent::Claude], &accounts);
    assert_eq!(setup.places.len(), 1);
    yes(&mut setup, true);
    assert_eq!(setup.pieces.iter().filter(|piece| piece.part == Part::Skill).count(), 1);
    // Nor is Moonship taken out of it with the account.
    leave_in(&lab.here(), Agent::Claude, &lab.at("claude-link"));
    assert_eq!(skill_state(&lab.at(CLAUDES)), Skill::Current);
    assert_eq!(hooks::state(&lab.at(".claude/settings.json"), claude::COMMAND), hooks::State::Installed);
}

#[test]
fn an_account_that_goes_takes_what_is_moonships_along_and_leaves_the_persons_own() {
    let lab = Lab::new("leave");
    let accounts = [("claude@work", "claude-work"), ("pi@work", "pi-work"), ("codex@work", "codex-work")];
    for folder in ["claude-work", "pi-work", "codex-work"] {
        std::fs::create_dir_all(lab.at(folder)).unwrap();
    }
    lab.write("claude-work/settings.json", "{\n  \"model\": \"fable\"\n}\n");
    lab.write("pi-work/extensions/mine.js", "mine\n");
    yes(&mut lab.look(&ALL, &accounts), true);
    lab.write("codex-work/hooks.json", &lab.text(".codex/hooks.json"));
    leave_in(&lab.here(), Agent::Claude, &lab.at("claude-work"));
    leave_in(&lab.here(), Agent::Pi, &lab.at("pi-work"));
    leave_in(&lab.here(), Agent::Codex, &lab.at("codex-work"));
    assert_eq!(lab.text("claude-work/settings.json"), "{\n  \"model\": \"fable\"\n}\n");
    assert!(!lab.there("claude-work/skills/moonship") && !lab.there("pi-work/extensions/moonship.js") && lab.there("pi-work/extensions/mine.js"));
    assert_ne!(hooks::state(&lab.at("codex-work/hooks.json"), CODEX_COMMAND), hooks::State::Installed);
    // The usual folders and the skill that agents share stay.
    assert!(lab.there(CLAUDES) && lab.there(SKILLS) && lab.there(EXTENSION));
    // One the person changed is theirs, also where the account goes.
    lab.write("claude-work/skills/moonship/SKILL.md", &(SKILL.to_owned() + "\nMine.\n"));
    leave_in(&lab.here(), Agent::Claude, &lab.at("claude-work"));
    assert!(lab.there("claude-work/skills/moonship/SKILL.md"));
}

#[test]
fn taken_away_all_of_it_goes_and_does_not_come_back_by_itself() {
    let lab = Lab::new("away");
    let accounts = [("claude@work", "claude-work")];
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    lab.write(".claude/settings.json", "{\n  \"model\": \"fable\"\n}\n");
    yes(&mut lab.look(&ALL, &accounts), true);
    let mut setup = lab.look(&SETS_UP, &accounts);
    let report = setup.carry_out(true, false, false, false);
    setup.keep().unwrap();
    assert!(report.rows.iter().all(|row| row.problem.is_none()));
    assert_eq!(report.rows.iter().filter(|row| row.done == "removed").count(), 8);
    assert_eq!(lab.text(".claude/settings.json"), "{\n  \"model\": \"fable\"\n}\n");
    for path in [CLAUDES, SKILLS, EXTENSION, "claude-work/skills/moonship", "claude-work/settings.json", "state/claude-mod"] {
        assert!(!lab.there(path) || path.ends_with("settings.json") && !lab.text(path).contains("moonship"), "{path}");
    }
    let mut setup = lab.look(&ALL, &accounts);
    tends(&mut setup);
    assert!(!lab.there(CLAUDES) && !lab.there(SKILLS) && !lab.there(EXTENSION));
    assert_eq!(setup.list().str("said"), Some("no"));
}

/// A command that names agents is about those alone: the others keep what
/// they have, and what the person took from one, or said of it to a Moonship
/// of before, holds after it.
#[test]
fn a_command_for_one_agent_leaves_the_others_as_they_are() {
    let lab = Lab::new("named");
    yes(&mut lab.look(&ALL, &[]), true);
    let settings = lab.at(".claude/settings.json");
    hooks::change(&settings, claude::COMMAND, false).unwrap();
    std::fs::remove_file(lab.at(EXTENSION)).unwrap();
    for setup in [true, false] {
        let mut codex = lab.look(&[Agent::Codex], &[]);
        let report = codex.carry_out(false, setup, false, false);
        codex.keep().unwrap();
        assert_eq!(report.rows.iter().map(|row| row.path.clone()).collect::<Vec<_>>(), [lab.at(SKILLS), lab.at(".codex/hooks.json")]);
        assert_eq!(lab.there(SKILLS), setup);
        assert!(lab.there(CLAUDES) && lab.there("state/claude-mod"), "{setup}");
    }
    let mut after = lab.look(&ALL, &[]);
    tends(&mut after);
    assert_eq!(["claude", "pi", "codex"].map(|id| state_in(&after, id)), ["gone"; 3]);
    assert!(!lab.there(EXTENSION) && hooks::state(&settings, claude::COMMAND) == hooks::State::NotInstalled);

    // The first that is done once Moonship keeps any of this: what the one
    // before it left, and was told, is read of every agent.
    let old = Lab::new("named-first");
    old.write("state/claude-hook", "no\n");
    hooks::change(&old.at(".codex/hooks.json"), CODEX_COMMAND, true).unwrap();
    let mut pi = old.look(&[Agent::Pi], &[]);
    pi.carry_out(false, true, false, false);
    pi.keep().unwrap();
    assert!(pi.note.covers("codex@work") && !pi.note.covers("claude"));
    say(&mut old.look(&ALL, &[]), &["joins"]);
    assert!(old.there(CLAUDES));
    assert_ne!(hooks::state(&old.at(".claude/settings.json"), claude::COMMAND), hooks::State::Installed);
}

#[test]
fn a_command_tells_each_step_and_a_dry_run_changes_nothing() {
    let lab = Lab::new("command");
    let accounts = [("claude@work", "claude-work"), ("claude@new", "claude-new")];
    std::fs::create_dir_all(lab.at("claude-work")).unwrap();
    let rows = |report: &command::Report| report.rows.iter().map(|row| (row.agents.clone(), row.part, row.done, row.path.strip_prefix(&lab.0).unwrap().display().to_string())).collect::<Vec<_>>();
    let mut setup = lab.look(&ALL, &accounts);
    let dry = setup.carry_out(true, true, true, false);
    assert_eq!(rows(&dry), [
        ("claude", Part::Skill, "to create", CLAUDES),
        ("codex,pi", Part::Skill, "to create", SKILLS),
        ("claude", Part::Hook, "to add", ".claude/settings.json"),
        ("codex", Part::Hook, "to add", ".codex/hooks.json"),
        ("claude", Part::Mod, "to create", "state/claude-mod"),
        ("pi", Part::Extension, "to create", EXTENSION),
        ("claude@work", Part::Skill, "to create", "claude-work/skills/moonship/SKILL.md"),
        ("claude@work", Part::Hook, "to add", "claude-work/settings.json"),
    ].map(|(who, part, done, path)| (who.to_owned(), part, done, path.to_owned())));
    assert!(dry.notes.is_empty() && !lab.there(CLAUDES) && setup.note.covers.is_empty());
    let went = setup.carry_out(true, true, false, false);
    assert!(went.rows.iter().all(|row| row.problem.is_none() && ["created", "added"].contains(&row.done)));
    assert_eq!(went.notes, [
        "It takes effect in conversations started from now on.",
        "Codex runs a new hook once it is approved: type /hooks in Codex.",
        "Claude Code's hook also tells Moonship how to bring a conversation back after a restart.",
        "The mod works in Terminals opened from now on.",
        "A Pi that runs already takes its extension once you type /reload in it.",
    ]);
    // An edited one is told of, not written over.
    lab.write(CLAUDES, &(SKILL.to_owned() + "\nMine.\n"));
    let mut setup = lab.look(&ALL, &accounts);
    let again = setup.carry_out(true, true, false, false);
    assert_eq!(again.rows[0].done, "left alone");
    assert!(again.notes.iter().any(|note| note.ends_with("and it stays so: `moonship skill setup --force` replaces it.")), "{:?}", again.notes);
    // Where there is no agent, nothing is put.
    let none = Lab::new("no-agent");
    let mut setup = none.look(&[], &[]);
    let report = setup.carry_out(true, true, false, false);
    assert!(report.rows.is_empty() && report.notes[0].starts_with("No agent was found on this computer"));
    assert!(!none.there(SKILLS));
}

#[test]
fn codex_is_said_to_ask_until_it_was_told_of_the_hook_where_it_stands() {
    let lab = Lab::new("codex-asks");
    yes(&mut lab.look(&[Agent::Codex], &[]), true);
    let hooks = lab.at(".codex/hooks.json");
    let asks = || codex_asks(&lab.at(".codex"), &hooks);
    assert!(asks());
    let key = format!("{}:session_start:0:0", hooks.display());
    lab.write(".codex/config.toml", "model = \"gpt-5.5\"\n");
    assert!(asks());
    // Trusted, or switched off: it asks no more.
    lab.write(".codex/config.toml", &format!("[hooks.state.\"{key}\"]\ntrusted_hash = \"ab\"\n"));
    assert!(!asks());
    lab.write(".codex/config.toml", &format!("[hooks.state.\"{key}\"]\nenabled = false\n"));
    assert!(!asks());
    // Of another hook's place nothing is said of this one; and settings
    // that do not read say nothing.
    lab.write(".codex/config.toml", &format!("[hooks.state.\"{}\"]\ntrusted_hash = \"ab\"\n", key.replace(":0:0", ":1:0")));
    assert!(asks());
    lab.write(".codex/config.toml", "= nothing");
    assert!(!asks());
}

/// A chat says of an account that Codex asks, once: a yes or a look after it
/// leaves that as it is, and each account has its own.
#[test]
fn that_codex_asks_was_said_is_kept_of_each_account() {
    let lab = Lab::new("codex-heard");
    std::fs::create_dir_all(lab.at("codex-work")).unwrap();
    let accounts = [("codex@work", "codex-work")];
    let mut setup = lab.look(&[Agent::Codex], &accounts);
    yes(&mut setup, true);
    let heard = |setup: &Setup| setup.list().arr("profiles").iter().map(|row| (row.str("state").unwrap().to_owned(), row.flag("heard"))).collect::<Vec<_>>();
    assert_eq!(heard(&setup), [("asks".to_owned(), false), ("asks".to_owned(), false)]);
    say(&mut setup, &["heard", "codex@work"]);
    say(&mut setup, &["heard", "codex@work"]);
    assert_eq!(setup.note.heard, ["codex@work"]);
    yes(&mut setup, true);
    assert_eq!(heard(&lab.look(&[Agent::Codex], &accounts)), [("asks".to_owned(), false), ("asks".to_owned(), true)]);
}

#[test]
fn what_an_agent_that_is_gone_left_is_kept_up_to_date_and_nothing_is_put_for_it() {
    let lab = Lab::new("left");
    yes(&mut lab.look(&ALL, &[]), true);
    lab.write(SKILLS, REVISIONS[2]);
    let mut setup = lab.look(&[Agent::Claude], &[]);
    tends(&mut setup);
    assert_eq!(skill_state(&lab.at(SKILLS)), Skill::Current);
    std::fs::remove_file(lab.at(SKILLS)).unwrap();
    tends(&mut lab.look(&[Agent::Claude], &[]));
    assert!(!lab.there(SKILLS));
}

#[test]
fn the_skill_is_one_every_agent_reads_and_moonships_by_its_mark() {
    assert!(SKILL.contains(&format!("<!-- Moonship skill version {SKILL_VERSION} -->")));
    assert!(SKILL.contains("moonship browser open"));
    // Each agent reads a skill whose frontmatter opens the file and
    // names it as its folder is named, with a description on one line
    // that a strict YAML reader takes as it is: no colon, no quotes,
    // no angle brackets, at most 1024 characters.
    let front = SKILL.strip_prefix("---\n").unwrap();
    let (front, body) = front.split_once("\n---\n").unwrap();
    let lines: Vec<&str> = front.lines().collect();
    assert_eq!(lines[0], "name: moonship");
    let description = lines[1].strip_prefix("description: ").unwrap();
    assert_eq!(lines.len(), 2);
    assert!(!description.contains([':', '"', '\'', '<', '>', '#']) && description.len() <= 1024, "{description}");
    assert!(body.lines().any(|line| line == MARK));
    assert_eq!(EXTENSIONS.last().unwrap().lines().next(), Some(EXTENSION_MARK));
    // The guide and the skill speak Moonship's words, never those of
    // another terminal for the same things.
    for text in [GUIDE, SKILL] {
        let text = text.to_lowercase();
        let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
        for word in ["session", "sessions", "block", "blocks", "workspace", "workspaces"] {
            assert!(!words.contains(&word), "{word}");
        }
    }
}

#[test]
fn options_name_agents_once_and_take_nothing_else() {
    let agents = |args: &[&str]| options(args, "setup").map(|options| options.agents);
    assert_eq!(agents(&[]), Ok(vec![]));
    assert_eq!(agents(&["--agent", "pi", "--agent", "claude", "--agent", "pi"]), Ok(vec![Agent::Pi, Agent::Claude]));
    for odd in [&["--agent"][..], &["--agent", "gemini"], &["pi"], &["--json"], &["--everywhere", "--dry-run"], &["--everywhere", "--agent", "pi"]] {
        assert!(agents(odd).is_err(), "{odd:?}");
    }
    assert_eq!(options(&["--dry-run", "--force"], "setup"), Ok(Options { dry: true, force: true, ..Options::default() }));
    // Nothing is forced in taking away.
    assert!(options(&["--force"], "remove").is_err());
    assert!(options(&["--dry-run"], "remove").unwrap().dry);
    assert_eq!(options(&["--json", "--everywhere"], "status"), Ok(Options { json: true, everywhere: true, ..Options::default() }));
}

/// Somebody writes it between the look and what follows from that.
#[test]
fn a_skill_that_is_saved_while_the_agents_are_set_up_stays_and_is_told_of() {
    let lab = Lab::new("save-during-setup");
    let (agents, mine) = (&[Agent::Claude], "# Local notes\nThese are mine.\n");
    let mut setup = lab.look(agents, &[]);
    lab.write(CLAUDES, mine);
    let steps = yes(&mut setup, false);
    assert_eq!((lab.text(CLAUDES).as_str(), done(&lab, &setup, &steps, CLAUDES)), (mine, Some(Action::LeftAlone)));
    assert_eq!(state_in(&setup, "claude"), "changed");
    say(&mut setup, &["use", lab.at(CLAUDES).to_str().unwrap()]);
    assert_eq!(lab.text(CLAUDES), SKILL);
    // The same of one that is to be taken away, also where a link leads to it.
    let edited = SKILL.to_owned() + "\nMine.\n";
    for link in [false, true] {
        if link {
            std::fs::remove_file(lab.at(CLAUDES)).unwrap();
            lab.write("dotfiles/SKILL.md", SKILL);
            std::os::unix::fs::symlink(lab.at("dotfiles/SKILL.md"), lab.at(CLAUDES)).unwrap();
        }
        lab.write(CLAUDES, SKILL);
        let mut setup = lab.look(agents, &[]);
        lab.write(CLAUDES, &edited);
        setup.carry_out(true, false, false, false);
        assert_eq!((lab.text(CLAUDES).as_str(), hooks::is_link(&lab.at(CLAUDES))), (edited.as_str(), link));
    }
}

#[test]
fn what_the_person_wrote_into_the_skill_stays_there_as_moonship_is_taken_out() {
    let lab = Lab::new("changed-before-away");
    let edited = format!("{SKILL}\n# Additional instructions\n");
    for keep in [false, true] {
        yes(&mut lab.look(&[Agent::Claude], &[]), false);
        lab.write(CLAUDES, &edited);
        if keep {
            say(&mut lab.look(&[Agent::Claude], &[]), &["keep", lab.at(CLAUDES).to_str().unwrap()]);
        }
        let mut setup = lab.look(&[Agent::Claude], &[]);
        let report = setup.carry_out(true, false, false, false);
        setup.keep().unwrap();
        assert_eq!(lab.text(CLAUDES), edited);
        assert_eq!((report.rows[0].done, report.notes[0].ends_with("SKILL.md, and it stays there as you made it.")), ("left alone", true), "{:?}", report.notes);
        assert_eq!(hooks::state(&lab.at(".claude/settings.json"), claude::COMMAND), hooks::State::NotInstalled);
    }
}

/// As a power cut leaves it, or a disk.
#[test]
fn a_note_that_does_not_read_is_no_yes_and_the_person_is_asked_once_more() {
    let lab = Lab::new("lost-note");
    let agents = &[Agent::Claude];
    yes(&mut lab.look(agents, &[]), true);
    let file = lab.at(".claude/settings.json");
    let is = || hooks::state(&file, claude::COMMAND);
    hooks::change(&file, claude::COMMAND, false).unwrap();
    tends(&mut lab.look(agents, &[]));
    assert_eq!(is(), hooks::State::NotInstalled);
    let damaged = lab.text("state/agent-setup") + "!";
    lab.write("state/agent-setup", &damaged);
    // What the Core does by itself, and what another computer passes on.
    for words in [&["status"][..], &["joins"], &["heard", "codex"]] {
        tends(&mut lab.look(agents, &[]));
        say(&mut lab.look(agents, &[]), words);
        assert_eq!((is(), lab.text("state/agent-setup")), (hooks::State::NotInstalled, damaged.clone()), "{words:?}");
    }
    let setup = lab.look(agents, &[]);
    assert_eq!((setup.list().str("said"), setup.list().str("why"), state_in(&setup, "claude").as_str()), (None, Some(LOST), "never"));
    // What was there stays beside what the person says now.
    yes(&mut lab.look(agents, &[]), true);
    let setup = lab.look(agents, &[]);
    assert_eq!((is(), setup.list().str("said"), setup.list().str("why")), (hooks::State::Installed, Some("yes"), None));
    assert_eq!(lab.text("state/agent-setup.aside-1"), damaged);
}

#[test]
fn nothing_is_done_while_the_note_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;
    let lab = Lab::new("unread-note");
    yes(&mut lab.look(&[Agent::Claude], &[]), true);
    let note = lab.at("state/agent-setup");
    let may = |mode| std::fs::set_permissions(&note, std::fs::Permissions::from_mode(mode)).unwrap();
    let look = || Setup::look(lab.here(), vec![Agent::Claude], &Profiles::parse(""));
    may(0);
    let why = look().err().unwrap();
    assert!(why.starts_with("Cannot read ") && why.ends_with("agent-setup: Permission denied. Nothing was changed."), "{why}");
    may(0o600);
    assert_eq!(look().unwrap().note.said, Some(true));
}

/// As where that lies on a disk which comes a minute after Moonship: a hook
/// that was taken out stays out, and a skill that is theirs stays theirs.
#[test]
fn what_is_noted_of_a_folder_holds_though_the_folder_was_gone_for_a_look() {
    let lab = Lab::new("gone-for-a-look");
    let (agents, accounts) = (&[Agent::Claude], &[("claude@work", "work")]);
    std::fs::create_dir(lab.at("work")).unwrap();
    yes(&mut lab.look(agents, accounts), true);
    let (file, skill) = (lab.at("work/settings.json"), "work/skills/moonship/SKILL.md");
    let edited = SKILL.to_owned() + "\nMine.\n";
    assert_eq!(hooks::state(&file, claude::COMMAND), hooks::State::Installed);
    lab.write(skill, &edited);
    say(&mut lab.look(agents, accounts), &["keep", lab.at(skill).to_str().unwrap()]);
    // Nobody looks between this and the folder's going.
    hooks::change(&file, claude::COMMAND, false).unwrap();
    std::fs::rename(lab.at("work"), lab.at("away")).unwrap();
    for _ in 0..2 {
        tends(&mut lab.look(agents, accounts));
        assert!(!lab.there("work"));
    }
    std::fs::rename(lab.at("away"), lab.at("work")).unwrap();
    for _ in 0..2 {
        let mut setup = lab.look(agents, accounts);
        tends(&mut setup);
        assert_eq!(hooks::state(&file, claude::COMMAND), hooks::State::NotInstalled);
        assert_eq!((lab.text(skill), state_in(&setup, "claude@work")), (edited.clone(), "gone".to_owned()));
        assert!(setup.note.of(&lab.at(skill)).unwrap().kept && setup.note.away.is_empty());
    }
}

#[test]
fn setting_up_that_ends_at_any_step_leaves_every_file_whole_and_goes_on_after_it() {
    const MINE: &str = "{\n  \"model\": \"fable\"\n}\n";
    let look = |home: &Path| Setup::look(here_in(home), vec![Agent::Claude], &Profiles::parse("")).unwrap();
    crate::alone::at_every_step(
        |home| {
            for folder in [".claude/skills/moonship", "state"] {
                std::fs::create_dir_all(home.join(folder)).unwrap();
            }
            std::fs::write(home.join(".claude/settings.json"), MINE).unwrap();
            std::fs::write(home.join(CLAUDES), REVISIONS[4]).unwrap();
        },
        |home| {
            let mut setup = look(home);
            let _ = setup.say(&["yes", "later"]);
            let _ = setup.keep();
        },
        |home, how| {
            let (settings, skill) = (home.join(".claude/settings.json"), std::fs::read_to_string(home.join(CLAUDES)).unwrap());
            assert!(skill == SKILL || skill == REVISIONS[4], "{how}: {skill}");
            assert!(std::fs::read_to_string(&settings).unwrap().contains("\"model\": \"fable\""), "{how}");
            let mut setup = look(home);
            assert!(setup.kept != Held::Damaged, "{how}");
            setup.say(&["yes", "later"]).unwrap();
            setup.keep().unwrap();
            let after = look(home);
            assert!(after.note.said == Some(true) && after.pieces.iter().filter(|piece| !piece.agents.is_empty()).all(|piece| piece.found == Found::Current), "{how}: {:?}", after.pieces);
        },
    );
}
