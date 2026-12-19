//! `moonship issues`: the GitHub issues of the project a folder is in,
//! for a person and for an agent in a Terminal, as the Issues page has
//! them. The computer the project is on asks GitHub through its own `gh`.

pub const HELP: &str = "\
moonship issues: the GitHub issues of a project, through gh on its computer

  moonship issues list [--state open|closed|all] [--mine] [--assigned]
                       [--label NAME] [--milestone NAME] [--search WORDS]
                       [--assignee LOGIN] [--sort newest|updated|comments|oldest]
                       [--after CURSOR]      the next page, from a list's cursor
  moonship issues view NUMBER
  moonship issues new TITLE --body TEXT|- [--label NAME]... [--assignee LOGIN]...
                       [--milestone TITLE]
  moonship issues edit NUMBER TITLE --body TEXT|-
  moonship issues comment NUMBER --body TEXT|-
  moonship issues close NUMBER [--not-planned]
  moonship issues reopen NUMBER
  moonship issues assign|unassign NUMBER     to or from you, as gh is signed in
  moonship issues assignee NUMBER LOGIN on|off
  moonship issues label NUMBER NAME on|off
  moonship issues milestone NUMBER [TITLE]   none where no title is given
  moonship issues people [WORDS]             who its issues can be assigned to

Each takes --project FOLDER, a folder of the project: this one where none is
given. With --on COMPUTER the folder is that computer's. A body of - is read
from standard input. Every answer is JSON. Run by a program in a Terminal, new
leaves a draft that the person reads and sends on the Issues page, and the
others that would show on GitHub are refused.";

/// The longest body read from standard input: GitHub's own limit.
const BODY: u64 = 65_536 * 4;

pub fn command(args: &[&str]) -> Result<(), String> {
    let Some((verb, rest)) = args.split_first() else {
        println!("{HELP}");
        return Ok(());
    };
    if matches!(*verb, "help" | "--help" | "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let remote = crate::bridge::selected().is_some();
    let mut folder: Option<String> = None;
    let mut body: Option<String> = None;
    let mut plain: Vec<String> = Vec::new();
    let mut extras: Vec<String> = Vec::new();
    let mut words = rest.iter().copied();
    while let Some(word) = words.next() {
        match word {
            "--label" | "--assignee" | "--milestone" if *verb == "new" => {
                let value = words.next().ok_or_else(|| format!("{word} needs a value."))?;
                extras.extend([word.to_owned(), value.to_owned()]);
            }
            "--project" => {
                let path = words.next().ok_or("--project needs a folder.")?;
                folder = Some(if remote { path.to_owned() } else { std::env::current_dir().map_err(|e| e.to_string())?.join(path).to_string_lossy().trim_end_matches('/').to_owned() });
            }
            "--body" => {
                let text = words.next().ok_or("--body needs words, or - to read them.")?;
                body = Some(if text == "-" {
                    use std::io::Read;
                    let mut input = String::new();
                    std::io::stdin().take(BODY).read_to_string(&mut input).map_err(|e| e.to_string())?;
                    input
                } else {
                    text.to_owned()
                });
            }
            word => plain.push(word.to_owned()),
        }
    }
    let folder = match folder {
        Some(folder) => folder,
        None if remote => return Err("Name the project's folder on that computer with --project.".into()),
        None => std::env::current_dir().map_err(|e| e.to_string())?.to_string_lossy().into_owned(),
    };
    let mut owned = vec!["issues".to_owned(), (*verb).to_owned(), folder];
    match *verb {
        "list" => owned.extend(plain),
        "view" | "reopen" | "assign" | "unassign" | "label" | "assignee" => owned.extend(plain),
        "milestone" => {
            let mut plain = plain.into_iter();
            owned.push(plain.next().ok_or("Name the issue's number.")?);
            owned.push(plain.collect::<Vec<_>>().join(" "));
        }
        "people" => owned.push(plain.join(" ")),
        "edit" => {
            let mut plain = plain.into_iter();
            owned.push(plain.next().ok_or("Name the issue's number.")?);
            owned.push(plain.collect::<Vec<_>>().join(" "));
            owned.push(body.ok_or("An edit needs --body, the issue's words as they are to be.")?);
        }
        "close" => owned.extend(plain.into_iter().map(|word| if word == "--not-planned" { "not-planned".to_owned() } else { word })),
        "comment" => {
            owned.extend(plain);
            owned.push(body.ok_or("A comment needs --body.")?);
        }
        "new" => {
            owned.push(plain.join(" "));
            owned.push(body.unwrap_or_default());
            owned.extend(extras);
        }
        verb => return Err(format!("{verb} is not something moonship issues does. Run moonship issues help.")),
    }
    // Run below an agent, it speaks for a program whatever the Core sees.
    if [&"MOONSHIP_TERMINAL", &crate::codex::THREAD].into_iter().any(|name| std::env::var_os(name).is_some()) {
        owned.push("--by-program".into());
    }
    let args: Vec<&str> = owned.iter().map(String::as_str).collect();
    let stream = crate::cli::connect().map_err(|_| "Cannot reach this computer.")?;
    let text = crate::projects::run(stream, remote, &args)?;
    println!("{text}");
    Ok(())
}
