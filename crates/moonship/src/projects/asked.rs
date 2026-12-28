//! The words of a project's own page, answered on the computer that has
//! the project: its settings and variables, what it is, cloning, a new
//! project, publishing, cleanup, and a project that moved or is removed.
//! Moonship before 0.29 answers each with [`super::UNKNOWN`].
use super::{Route, abreast, across, address::Protocol, begin, cleanup, cloning, leaving, left, look, making, places, repositories, settings, theirs};
use crate::tasks::BY_PROGRAM;
use std::os::unix::net::UnixStream;

/// How this part's commands go, for `args` that begin with one of its
/// words and have too few or too many after it: none for a shape it
/// knows, which an earlier computer may not know.
pub(super) fn usage(args: &[&str]) -> Option<&'static str> {
    let word = args.first().filter(|word| !ours(args) && WORDS.contains(word))?;
    Some(if *word == "repositories" { repositories::USAGE } else { USAGE })
}

/// The words of this part, the first of a request.
const WORDS: [&str; 32] = [
    "settings", "value", "about", "cleanup", "cleanup-auto", "clone", "clones", "clone-stop", "clone-dismiss", "repositories", "new", "publish", "locate", "relocate", "remove", "places", "check", "left",
    "left-file", "look", "begin", "begin-file", "coming", "coming-stop", "coming-done", "carry", "carry-look", "carry-fits", "carry-part", "carry-open", "carry-over", "abreast",
];

/// Whether `args` are of this part: each word in the very shapes this part
/// answers, and no other, so that a word of another part, or a shape of one
/// of these it adds later, is never taken for this part's.
pub(super) fn ours(args: &[&str]) -> bool {
    matches!(
        args,
        ["settings", _, ..]
            | ["value", _, _]
            | ["about" | "cleanup" | "clone-stop" | "clone-dismiss" | "locate" | "remove", _]
            | ["cleanup-auto" | "clones" | "repositories" | "places"]
            | ["check" | "left" | "look", _] | ["left-file" | "look", _, _]
            // All of the person's own on GitHub, or what GitHub finds.
            | ["repositories", "--find", _]
            // Of a project, by its folder: those it has, and one more or less.
            | ["repositories", _] | ["repositories", _, "add" | "remove", _]
            | ["clone" | "new", _, _, ..]
            // By the key of a press and what was ordered with it, which the
            // Bridge on the way marks where a program gave it.
            | ["begin", _, _] | ["begin", _, _, BY_PROGRAM] | ["begin-file", _, _, _]
            // What is on its way here, by its id.
            | ["coming" | "coming-stop" | "coming-done", _]
            | ["publish", _, _] | ["publish", _, _, _]
            | ["relocate", _, _] | ["relocate", _, _, "--anyway"]
            // A conversation that goes on on another computer: what a window or
            // a phone asks of its own one, and that one of the other.
            | ["carry-look" | "carry-fits" | "carry-over", _] | ["carry" | "carry-open", _, _] | ["carry-part", _, _, _, _]
            // `--look` tells what goes, and the key of it then takes it out.
            | ["remove", _, _]
            | ["abreast", _] | ["abreast", _, "keep" | "apart" | "again"]
    )
}

/// The time another computer has to answer: cloning only begins there,
/// but the cleanup reads every workspace, and GitHub can be slow.
pub(super) fn seconds(args: &[&str]) -> Option<u64> {
    if !ours(args) {
        return None;
    }
    Some(match args[0] {
        // It may make a new branch of a large project.
        "cleanup" | "cleanup-auto" | "begin" => 150,
        // It lays out all of a project.
        "carry-open" => 200,
        "about" | "new" | "publish" | "repositories" | "relocate" | "locate" | "carry" | "carry-look" | "carry-part" => 75,
        "clone" | "clone-stop" | "coming-stop" | "coming-done" | "carry-fits" | "carry-over" => 40,
        "left" | "left-file" => 20,
        "look" | "abreast" => 40,
        _ => 15,
    })
}

/// Only a person changes a project's settings, variables or place: never a
/// program in one of its Terminals, which every one of them would then be
/// given. Asked of this computer's Core, which knows its Terminals; for
/// another computer's project, this computer's Bridge looks on the way.
fn person(stream: &UnixStream, remote: bool) -> Result<(), String> {
    super::granted_here(stream, remote, "settings-access")
}

/// The project a folder named in a request is: its main checkout, or the
/// folder as it was where it is gone. Where a link was left in the place of
/// one that moved, that is still what the project is called, until somebody
/// says where it is now.
pub(super) fn root(core: &mut UnixStream, folder: &str) -> Result<String, String> {
    if !folder.starts_with('/') || folder.chars().any(char::is_control) {
        return Err("Name a project by its folder on that computer.".into());
    }
    let named = folder.trim_end_matches('/');
    match real(folder) {
        Some(real) if real != named && making::listed(core, &settings::load())?.iter().any(|(kept, _)| kept == named) => Ok(named.to_owned()),
        Some(real) => super::setup_root(&real),
        None => Ok(named.to_owned()),
    }
}

/// A folder of this computer as the list has it: its real path, without `.`
/// or a link in it. What is kept under another name of it no window finds.
pub(super) fn real(folder: &str) -> Option<String> {
    let path = std::path::Path::new(folder);
    let real = path.canonicalize().ok().filter(|real| path.is_absolute() && real.is_dir())?;
    real.to_str().map(str::to_owned)
}

/// Answers `args` where they are this part's: on this computer, or after
/// the checks a person's request passes here before it goes to another.
pub(super) fn answer(stream: &mut UnixStream, route: Route, args: &[&str]) -> Option<Result<String, String>> {
    if !ours(args) {
        return None;
    }
    let remote = route == Route::Remote;
    // A repository made on GitHub in the person's name is theirs too (0.31).
    let changes = matches!(args, ["settings", _, _, ..] | ["value", ..] | ["relocate", ..] | ["remove", ..] | ["publish", _, _, ..]);
    if changes && let Err(refused) = person(stream, remote) {
        return Some(Err(refused));
    }
    // All of a conversation goes there for a person alone, with its code.
    if matches!(args, ["carry" | "carry-part" | "carry-open" | "carry-over", ..]) && let Err(refused) = super::granted_here(stream, remote, "carry-access") {
        return Some(Err(refused));
    }
    // Whose work is kept is the person's to say. This computer's Core tells
    // a person from a program by a word it has.
    if matches!(args, ["abreast", _, _]) && let Err(refused) = person(stream, remote) {
        return Some(Err(refused.replace(crate::who::SETTINGS, crate::who::KEEP)));
    }
    // A key goes to another computer as any other file does.
    if args[0] == "left-file" && let Err(refused) = super::granted_here(stream, remote, "upload-access") {
        return Some(Err(refused));
    }
    if remote {
        return None;
    }
    Some(match args {
        ["settings", "all", rest @ ..] => settings::command(&[&["all"], rest].concat()),
        ["settings", folder, rest @ ..] => root(stream, folder).and_then(|root| settings::command(&[&[root.as_str()], rest].concat())).inspect(|_| {
            // What the list shows of a project: this computer's Core tells
            // every window and phone to read it again. One of before knows
            // no such word, and they read it when something else changes.
            if matches!(rest, ["name" | "color" | "mark" | "pinned" | "archived" | "ports" | "words", _]) {
                let _ = super::exchange(stream, false, &["list-changed"]);
            }
        }),
        ["value", folder, name] => root(stream, folder).and_then(|root| settings::value(&settings::read()?, &root, name)),
        ["about", folder] => root(stream, folder).and_then(|root| making::about(stream, &root)),
        ["cleanup", "all"] => cleanup::propose(stream, "all"),
        ["cleanup", folder] => root(stream, folder).and_then(|root| cleanup::propose(stream, &root)),
        ["cleanup-auto"] => cleanup::by_itself(stream),
        ["clone", address, parent, options @ ..] => clone(stream, address, parent, options),
        ["clones"] => Ok(cloning::list(stream)),
        ["clone-stop", id] => cloning::stop(stream, id),
        ["clone-dismiss", id] => cloning::dismiss(stream, id),
        ["repositories"] => theirs::newest(),
        ["repositories", "--all"] => theirs::all(),
        ["repositories", "--find", words] => theirs::find(words),
        ["look", address, above @ ..] => look::answer(stream, address, above.first().copied()),
        ["repositories", folder, change @ ..] => root(stream, folder).and_then(|root| repositories::answer(stream, &root, change)),
        ["new", name, parent, options @ ..] => new(stream, name, parent, options),
        ["begin", key, order, marked @ ..] => begin::answer(stream, key, order, !marked.is_empty()),
        ["begin-file", key, name, path] => begin::coming::file(stream, key, name, path),
        ["coming", id] => begin::coming::answer(stream, id),
        ["coming-stop", id] => begin::coming::stop(stream, id),
        ["coming-done", id] => begin::coming::done(stream, id),
        ["publish", folder, visibility, name @ ..] if name.len() <= 1 => root(stream, folder).and_then(|root| making::publish(&root, visibility, name.first().copied())),
        ["places"] => places::answer(stream),
        ["check", folder] => places::check(stream, folder),
        ["left", folder] => root(stream, folder).and_then(|root| left::answer(&root)),
        ["left-file", folder, path] => root(stream, folder).and_then(|root| left::file(&root, path)),
        ["carry-look", order] => across::way::look(order),
        ["carry", key, order] => across::way::carry(key, order),
        ["carry-fits", facts] => across::comes::fits(stream, facts),
        ["carry-part", key, name, from, data] => across::comes::part(key, name, from, data),
        ["carry-open", key, order] => across::comes::open(stream, key, order),
        ["carry-over", key] => across::comes::over(key),
        ["locate", folder] => root(stream, folder).and_then(|root| Ok(format!(r#"{{"version":1,{}}}"#, making::find(stream, &root, &settings::load())?.json()))),
        ["relocate", folder, to, anyway @ ..] if matches!(anyway, [] | ["--anyway"]) => root(stream, folder).and_then(|root| making::relocate(stream, &root, to.trim_end_matches('/'), !anyway.is_empty())),
        ["remove", folder] => root(stream, folder).and_then(|root| leaving::leave_unseen(stream, &root)),
        ["remove", folder, "--look"] => root(stream, folder).and_then(|root| leaving::look(stream, &root)),
        ["remove", folder, key] => root(stream, folder).and_then(|root| leaving::leave(stream, &root, key)),
        ["abreast", id, choice @ ..] => abreast::answer(stream, id, choice.first().copied()),
        _ => Err(USAGE.into()),
    })
}

fn clone(stream: &mut UnixStream, address: &str, parent: &str, options: &[&str]) -> Result<String, String> {
    let mut by_owner = false;
    let mut protocol = None;
    for option in options {
        match *option {
            "--by-owner" => by_owner = true,
            "--ssh" => protocol = Some(Protocol::Ssh),
            "--https" => protocol = Some(Protocol::Https),
            _ => return Err(USAGE.into()),
        }
    }
    cloning::begin(stream, address, parent, by_owner, protocol)
}

fn new(stream: &mut UnixStream, name: &str, parent: &str, options: &[&str]) -> Result<String, String> {
    let mut github = None;
    for pair in options.chunks(2) {
        match pair {
            // A window or a phone of before names a .gitignore: what every
            // new project leaves out is the same since 0.50.
            ["--ignore", _] => {}
            ["--github", visibility @ ("private" | "public")] => github = Some(*visibility),
            _ => return Err(USAGE.into()),
        }
    }
    making::new(stream, name, parent, github)
}

const USAGE: &str = "Use projects settings, value, about, cleanup, clone, clones, clone-stop, clone-dismiss, repositories, new, begin, publish, places, check, look, left, left-file, locate, relocate, remove or abreast as projects help says.";
