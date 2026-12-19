//! The words of a project's own page, answered on the computer that has
//! the project: its settings and variables, what it is, cloning, a new
//! project, publishing, cleanup, and a project that moved or is removed.
//! Moonship before 0.29 answers each with [`super::UNKNOWN`].
use super::{Route, UPDATE, address::Protocol, cleanup, cloning, exchange, making, settings};
use std::os::unix::net::UnixStream;

/// The words this part answers, as the first of a request.
const WORDS: [&str; 15] = [
    "settings", "value", "about", "cleanup", "cleanup-auto", "clone", "clones", "clone-stop", "clone-dismiss", "repositories", "new", "publish", "find", "relocate", "remove",
];

/// Whether `args` are of this part, so that a Bridge waits as long as each takes.
pub(super) fn ours(args: &[&str]) -> bool {
    args.first().is_some_and(|word| WORDS.contains(word))
}

/// The time another computer has to answer: cloning only begins there,
/// but the cleanup reads every workspace, and GitHub can be slow.
pub(super) fn seconds(args: &[&str]) -> Option<u64> {
    match args.first().copied()? {
        "cleanup" | "cleanup-auto" => Some(150),
        "about" | "new" | "publish" | "repositories" | "relocate" | "find" => Some(75),
        "clone" | "clone-stop" => Some(30),
        word if WORDS.contains(&word) => Some(15),
        _ => None,
    }
}

/// Only a person changes a project's settings, variables or place: never a
/// program in one of its Terminals, which every one of them would then be
/// given. Asked of this computer's Core, which knows its Terminals, also
/// for another computer's project: where there is none to ask, refused.
fn person(stream: &UnixStream, remote: bool) -> Result<(), String> {
    let local = if remote { crate::cli::local_connection(false).ok().flatten() } else { Some(stream.try_clone().map_err(|_| UPDATE)?) };
    let Some(mut local) = local else {
        return Err("Moonship is not running on this computer, so it cannot tell that a person asks. Open Moonship, and change it there.".into());
    };
    exchange(&mut local, false, &["settings-access"]).map(drop)
}

/// The project a folder named in a request is: its main checkout, or the
/// folder as it was where it is gone.
fn root(folder: &str) -> Result<String, String> {
    if !folder.starts_with('/') || folder.chars().any(char::is_control) {
        return Err("Name a project by its folder on that computer.".into());
    }
    // As the list has it: its real path, without `.` or a link in it.
    if let Ok(real) = std::path::Path::new(folder).canonicalize()
        && real.is_dir()
        && let Some(real) = real.to_str()
    {
        return super::setup_root(real);
    }
    Ok(folder.trim_end_matches('/').to_owned())
}

/// Answers `args` where they are this part's: on this computer, or after
/// the checks a person's request passes here before it goes to another.
pub(super) fn answer(stream: &mut UnixStream, route: Route, args: &[&str]) -> Option<Result<String, String>> {
    if !ours(args) {
        return None;
    }
    let remote = route == Route::Remote;
    let changes = matches!(args, ["settings", _, _, ..] | ["value", ..] | ["relocate", ..] | ["remove", ..]);
    if changes && let Err(refused) = person(stream, remote) {
        return Some(Err(refused));
    }
    if remote {
        return None;
    }
    Some(match args {
        ["settings", "all", rest @ ..] => settings::command(&[&["all"], rest].concat()),
        ["settings", folder, rest @ ..] => root(folder).and_then(|root| settings::command(&[&[root.as_str()], rest].concat())),
        ["value", folder, name] => root(folder).and_then(|root| settings::value(&settings::load(), &root, name)),
        ["about", folder] => root(folder).and_then(|root| making::about(&root)),
        ["cleanup", "all"] => cleanup::propose(stream, "all"),
        ["cleanup", folder] => root(folder).and_then(|root| cleanup::propose(stream, &root)),
        ["cleanup-auto"] => cleanup::by_itself(stream),
        ["clone", address, parent, options @ ..] => clone(address, parent, options),
        ["clones"] => Ok(cloning::list()),
        ["clone-stop", id] => cloning::stop(id),
        ["clone-dismiss", id] => cloning::dismiss(id),
        ["repositories"] => cloning::repositories(),
        ["new", name, parent, options @ ..] => new(stream, name, parent, options),
        ["publish", folder, visibility, name @ ..] if name.len() <= 1 => root(folder).and_then(|root| making::publish(&root, visibility, name.first().copied())),
        ["find", folder] => root(folder).map(|root| {
            let found = making::find(&root, &settings::load());
            format!(r#"{{"version":1,"found":{}}}"#, found.map_or_else(|| "null".to_owned(), |f| crate::json::quoted(&f)))
        }),
        ["relocate", folder, to] => making::relocate(stream, folder.trim_end_matches('/'), to.trim_end_matches('/')),
        ["remove", folder] => root(folder).and_then(|root| making::remove(stream, &root)),
        _ => Err(USAGE.into()),
    })
}

fn clone(address: &str, parent: &str, options: &[&str]) -> Result<String, String> {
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
    cloning::begin(address, parent, by_owner, protocol)
}

fn new(stream: &mut UnixStream, name: &str, parent: &str, options: &[&str]) -> Result<String, String> {
    let mut ignore = "general";
    let mut github = None;
    for pair in options.chunks(2) {
        match pair {
            ["--ignore", kind] => ignore = kind,
            ["--github", visibility @ ("private" | "public")] => github = Some(*visibility),
            _ => return Err(USAGE.into()),
        }
    }
    making::new(stream, name, parent, ignore, github)
}

const USAGE: &str = "Use projects settings, value, about, cleanup, clone, clones, clone-stop, clone-dismiss, repositories, new, publish, find, relocate or remove as projects help says.";
