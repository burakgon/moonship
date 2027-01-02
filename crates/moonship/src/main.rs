//! The `moonship` command: open Terminals, read and write them, and run the
//! Keeper and the Core that keep them.
#![deny(unsafe_code)]

/// As the standard one, which panics where its line cannot be written: the
/// log is on the disk, and a full one must end neither the Keeper, and every
/// program with it, nor the Core.
macro_rules! eprintln {
    ($($said:tt)*) => {{
        use std::io::Write as _;
        let _ = std::writeln!(std::io::stderr(), $($said)*);
    }};
}

#[macro_use]
mod version;

mod again;
mod agents;
mod alerts;
mod antigravity;
mod app;
mod asleep;
mod apart;
mod attach;
mod awake;
mod before;
mod beside;
mod between;
mod bridge;
mod browser;
mod capabilities;
mod chat;
mod claude;
mod codex;
mod cli;
mod consult;
mod conversations;
mod cookies;
mod devices;
mod directory;
mod down;
mod download;
mod fall;
mod forward;
mod core;
mod crash;
mod handoff;
mod hearing;
mod hear;
mod hooks;
mod json;
mod keeper;
mod begin;
mod launch;
#[cfg(target_os = "macos")]
mod launchd;
#[cfg(target_os = "linux")]
mod scope;
mod layout;
mod letters;
mod link;
mod lives;
mod login;
mod mcp;
mod mcp_list;
mod models;
mod network;
mod notifications;
mod palette;
mod plan_stop;
mod projects;
mod profiles;
mod program;
mod questions;
mod restore;
mod resume;
mod review;
mod road;
mod rows;
mod runtime;
mod settings;
mod signature;
mod store;
mod sys;
mod tasks;
mod updates;
mod uploads;
mod usage;
mod versions;
mod who;
mod within;
#[cfg(target_os = "macos")]
mod update;
#[cfg(target_os = "linux")]
#[path = "update/linux.rs"]
mod update;
mod wire;
#[cfg(test)]
#[path = "../tests/harness/patience.rs"]
mod patience;
mod picture;
#[cfg(test)]
#[path = "../tests/harness/clocks.rs"]
mod clocks;
#[cfg(test)]
#[path = "../tests/harness/alone.rs"]
mod alone;
#[cfg(test)]
#[path = "../tests/harness/started.rs"]
mod started;
#[cfg(test)]
#[path = "../tests/harness/opencode.rs"]
mod opencode_made;

use between::between;
use std::process::ExitCode;
use wire::{Reply, Request};

#[global_allocator]
static MEMORY: sys::Memory = sys::Memory;

fn main() -> ExitCode {
    // Before an update can move it away.
    beside::folder();
    vt::set_version(version!());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if !matches!(args.as_slice(), ["version" | "--version" | "help" | "--help" | "-h", ..])
        && let Some(refused) = store::whose::refused_as_root()
    {
        // Claude Code shows what a hook of its says, and goes on without this.
        if matches!(args.as_slice(), ["hook", ..]) {
            return ExitCode::SUCCESS;
        }
        eprintln!("moonship: {refused}");
        return ExitCode::FAILURE;
    }
    #[cfg(target_os = "linux")]
    sys::boot_is_kept_in(runtime::Runtime::locate().boot_file());
    // Before anything that can fail: a version that does not come up here
    // gives its place back.
    update::back::begins(&args);
    app::plain::begins(&args);
    #[cfg(target_os = "linux")]
    if matches!(args.as_slice(), [] | ["app" | "render", ..] | ["--on", _, "app" | "render", ..]) {
        sys::prepare_desktop(desktop::window::gtk());
        desktop::window::set_version(version!());
    }
    // An agent's command may well begin the window, and with it the Core. A
    // person's Claude Code that found itself inside that agent's would ask
    // for more there, and say nothing of it: its variable
    // CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS has no effect then.
    // What the agent itself opens keeps them: that one does run inside it.
    if matches!(args.as_slice(), [] | ["app" | "core" | "keeper", ..] | ["--on", _, "app", ..]) {
        sys::without(&claude::SESSION);
    }
    // Said also where another computer is named, which is not reached first.
    if matches!(args.as_slice(), ["issues", ..] | ["--on", _, "issues", ..]) {
        eprintln!("moonship: moonship issues left Moonship in 0.37. Use gh issue list, gh issue view or gh issue create.");
        return ExitCode::FAILURE;
    }
    let args = match args.as_slice() {
        ["--on", name, rest @ ..] => {
            if let Err(error) = bridge::select(name, rest.first().copied().unwrap_or_default()) {
                eprintln!("moonship: {error}");
                return ExitCode::FAILURE;
            }
            rest
        }
        other => other,
    };
    let role = match args {
        ["app", ..] => "app",
        [] if bundled() => "app",
        ["core", ..] => "core",
        ["keeper", ..] => "keeper",
        _ => "cli",
    };
    if matches!(role, "app" | "core" | "keeper") || matches!(args, ["bridge", "serve" | "supervise", ..]) {
        // Nothing runs beside main yet in the two that begin each other.
        sys::more_files(matches!(role, "core" | "keeper"));
    }
    fall::is(role);
    crash::report_panics(role);
    crash::if_asked(role);
    crash::if_asked(&format!("{role}-{}", version!()));
    // What drew on the screen leaves by a way of its own on Linux.
    #[cfg(target_os = "linux")]
    let drew = matches!(args, ["app" | "render", ..]) || args.is_empty() && bundled();
    let result = match args {
        // Of one command, unless it has a help of its own.
        [command @ .., "--help" | "-h"] if let Some(help) = help_of(command) => {
            println!("{help}");
            Ok(())
        }
        ["open", "--parent", id, "--", command @ ..] if !command.is_empty() => terminal_id(id).and_then(|id| open(command, Some(id), false)),
        ["open", "--tab", "--", command @ ..] if !command.is_empty() => open(command, None, true),
        ["open", "--parent" | "--tab", ..] => Err("use open --parent <id> -- <command> or open --tab -- <command>".into()),
        ["open", "--", command @ ..] | ["open", command @ ..] if !command.is_empty() => open(command, None, false),
        ["read", id] => read(id, false),
        ["read", id, "--all"] => read(id, true),
        ["write", id, text] => write(id, text),
        ["clear", id] => clear(id),
        ["find", id, text] => find(id, text, None),
        ["find", id, text, "--before", at] => find(id, text, Some((at, true))),
        ["find", id, text, "--after", at] => find(id, text, Some((at, false))),
        ["watch", id] => watch(id),
        ["wait", id] => match wait(id) {
            Ok(code) => return ExitCode::from(code),
            Err(message) => Err(message),
        },
        ["resize", id, cols, rows] => resize(id, cols, rows),
        [cmd @ ("ask" | "assign" | "answer" | "history" | "inbox" | "reply" | "resume-queue" | "cancel" | "unqueue"), args @ ..] => match consult::run(cmd, args) {
            Ok(code) => return ExitCode::from(code),
            Err(message) => Err(message),
        },
        ["consult-helper"] => consult::helper(),
        ["chat", args @ ..] => match chat::run(args) {
            Ok(code) => return ExitCode::from(code),
            Err(message) => Err(message),
        },
        ["capabilities" | "tools", args @ ..] => capabilities::run(args),
        ["mcp", args @ ..] => mcp::run(args),
        ["projects", args @ ..] => projects::command(args),
        ["tasks", args @ ..] => tasks::command(args),
        ["review", args @ ..] => review::tools::run(args),
        ["agent", args @ ..] => launch::run(args),
        ["exec-agent", "--here", program, args @ ..] => launch::exec_here(program, args),
        ["exec-agent", "--back", args @ ..] => launch::exec_back(args),
        ["exec-agent", program, args @ ..] => launch::exec(program, args),
        ["begin", args @ ..] => begin::run(args),
        ["act", args @ ..] => match projects::actions::act(args) {
            Ok(code) => return ExitCode::from(code),
            Err(message) => Err(message),
        },
        ["agents"] => directory::show(false),
        ["agents", "--json"] => directory::show(true),
        ["agents", "versions", args @ ..] => versions::run(args),
        ["agents", "update", args @ ..] => versions::update(args),
        ["agents", "install", args @ ..] => app::welcome::catalogue::run(args),
        ["usage", args @ ..] => usage::run(args),
        ["status"] => status(),
        ["layout"] => layout(),
        ["sidebar"] => sidebar(),
        ["list", args @ ..] => rows::command(args, false),
        ["notifications", args @ ..] => rows::command(args, true),
        ["join", id, target, side] => join(id, target, side),
        ["divide", id, side, percent] => divide(id, side, percent),
        ["tab", id] => tab(id, "0"),
        ["tab", id, at] => tab(id, at),
        ["move", id, at] => move_to(id, at),
        ["close", id] => close(id, false),
        ["close", id, "--helpers"] => close(id, true),
        ["sleep", args @ ..] => match asleep::line::sleep(args) {
            Ok(code) => return ExitCode::from(code),
            Err(message) => Err(message),
        },
        ["wake", args @ ..] => asleep::line::wake(args),
        ["after-wake", id, code, shell @ ..] => asleep::line::after_wake(id, code, shell),
        ["focus", id] => focus(id),
        ["rename", id, name] => rename(id, name),
        ["balance", id] => balance(id),
        ["pin", id] => pin(id, true),
        ["unpin", id] => pin(id, false),
        ["version" | "--version"] => {
            println!("Moonship {}", version!());
            Ok(())
        }
        // What it says is for the phone that began it.
        ["bridge", "through", args @ ..] => return bridge::through::run(args),
        ["bridge", args @ ..] => bridge::run(args),
        ["network", args @ ..] => network::run(args),
        ["link", args @ ..] => road::command::run(args),
        ["browser", args @ ..] => browser::run(args),
        ["devices", "keep"] => devices::keep::run().map_err(|e| e.to_string()),
        ["device" | "devices", args @ ..] => match devices::command::run(args) {
            Ok(code) => return code,
            Err(message) => Err(message),
        },
        ["picture"] => picture::run(),
        ["hear", args @ ..] => hear::run(args),
        ["settings"] => match settings::run() {
            Ok(fine) => return if fine { ExitCode::SUCCESS } else { ExitCode::FAILURE },
            Err(message) => Err(message),
        },
        ["profiles", args @ ..] => match profiles::run(args) {
            Ok(fine) => return if fine { ExitCode::SUCCESS } else { ExitCode::FAILURE },
            Err(message) => Err(message),
        },
        ["theme", "list"] => app::theme::run_list(),
        ["theme", "import", source] => app::theme::run_import(source, None),
        ["theme", "import", source, name] => app::theme::run_import(source, Some(name)),
        ["theme", "remove", name] => app::theme::run_remove(name),
        ["sound", name] => app::sounds::run(name, None),
        ["sound", name, "--wav", path] => app::sounds::run(name, Some(path)),
        ["render", id, path] => render(id, path, None),
        ["render", id, path, "--theme", theme] => render(id, path, Some(theme)),
        // Opened from the Finder or the Dock, the bundle's binary is told
        // nothing: it is the App.
        [] if bundled() => app::window::run_app(app::window::Mode::Normal),
        ["app"] => app::window::run_app(app::window::Mode::Normal),
        ["app", "--control"] => app::window::run_app(app::window::Mode::Control),
        ["app", "--control", "--window-input"] => app::window::run_app(app::window::Mode::WindowInput),
        // As the system starts it for one of Moonship's own links.
        ["app", link] if link.contains("://") => {
            app::window::linked::at_start(link);
            app::window::run_app(app::window::Mode::Normal)
        }
        ["app", id] => app_window(id, false),
        ["app", id, "--control"] => app_window(id, true),
        ["attach", id] => match id.parse() {
            Ok(id) => attach::run(id),
            Err(_) => Err(format!("not a terminal id: {id}")),
        },
        ["restore"] => restore(),
        ["hooks"] => claude::hooks(None),
        ["hooks", "install"] => claude::hooks(Some(true)),
        ["hooks", "remove"] => claude::hooks(Some(false)),
        ["hook", "claude"] => {
            claude::hook();
            return ExitCode::SUCCESS;
        }
        ["hook", "claude-line"] => {
            chat::claude_line();
            return ExitCode::SUCCESS;
        }
        ["hook", "claude-asks"] => {
            chat::claude_asks();
            return ExitCode::SUCCESS;
        }
        ["hook", "visuals", args @ ..] => return if chat::visuals::hook(args) { ExitCode::SUCCESS } else { ExitCode::FAILURE },
        ["hook", "unchecked", args @ ..] => {
            chat::unchecked_deletion(args);
            return ExitCode::SUCCESS;
        }
        ["questions", args @ ..] => questions::run(args),
        ["signal", "wait", args @ ..] => match questions::waits::wait(args) {
            Ok(code) => return ExitCode::from(code),
            Err(message) => Err(message),
        },
        ["signal", args @ ..] => questions::waits::signal(args),
        ["secret", args @ ..] => match chat::secrets::ask::run(args) {
            Ok(code) => return ExitCode::from(code),
            Err(message) => Err(message),
        },
        ["hook", provider @ ("codex-question" | "claude-question")] => {
            questions::hook(if *provider == "claude-question" { questions::Provider::Claude } else { questions::Provider::Codex });
            return ExitCode::SUCCESS;
        }
        ["hook", "codex"] => {
            agents::hook_codex();
            return ExitCode::SUCCESS;
        }
        ["skill", "setup", options @ ..] => agents::setup::run(options, true),
        ["skill", "remove", options @ ..] => agents::setup::run(options, false),
        ["skill", "version"] => {
            println!("{}", agents::SKILL_VERSION);
            Ok(())
        }
        ["skill", "refresh"] => {
            #[cfg(target_os = "linux")]
            update::settle();
            let done = agents::setup::renew();
            mcp_list::written::freshen();
            done
        }
        ["skill", "status", options @ ..] => agents::setup::status(options),
        ["skill", "show"] => {
            print!("{}", agents::guide(settings::current().chat_pages));
            Ok(())
        }
        ["help"] | ["--help"] | ["-h"] => {
            println!("{}", USAGE.trim());
            #[cfg(target_os = "linux")]
            println!("       moonship install                   install an extracted Linux package for this user");
            Ok(())
        }
        ["handoff"] => handoff(),
        #[cfg(target_os = "linux")]
        ["install"] => update::install_package(),
        ["updates", args @ ..] => updates::everything::run(args),
        ["update"] => update::run_command(false),
        ["update", "--check"] => update::run_command(true),
        ["update", "--here", args @ ..] => updates::own::run(args),
        ["update", "--place"] => update::place_here(None),
        ["update", "--place", program] => update::place_here(Some(program.as_ref())),
        ["relaunch", pid, bundle] => update::relaunch(pid, bundle, false),
        ["relaunch", "--behind", pid, bundle] => update::relaunch(pid, bundle, true),
        ["relaunch", pid, bundle, keeper, started] => again::relaunch(pid, bundle, keeper, started),
        // The Keeper and the Core end once they are told: this command
        // returns when they have, so that the next starts a Moonship anew.
        ["shutdown"] => {
            let stopped = cli::stop(None, std::time::Duration::from_secs(5));
            // Nobody comes in any more, and what goes to another computer
            // begins it anew.
            road::helper::leave();
            devices::leave();
            stopped
        }
        ["keeper"] => keeper::run().map_err(|e| format!("keeper: {e}")),
        ["apart", args @ ..] => apart::run(args).map_err(|e| format!("apart: {e}")),
        ["core"] => core::run().map_err(|e| format!("core: {e}")),
        ["core", "--check-handoff"] => handoff::check_stdin(core::can_take_over),
        ["keeper", "--check-handoff"] => keeper::check(),
        _ => Err(USAGE.trim().to_owned()),
    };
    if let Err(message) = &result {
        eprintln!("moonship: {message}");
    }
    #[cfg(target_os = "linux")]
    if drew {
        use std::io::Write;
        let _ = std::io::stdout().flush();
        desktop::leave(i32::from(result.is_err()));
    }
    if result.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Whether this binary is the one in Moonship.app, in
/// `Moonship.app/Contents/MacOS`.
#[cfg(target_os = "macos")]
fn bundled() -> bool {
    std::env::current_exe().is_ok_and(|path| path.parent().is_some_and(|dir| dir.ends_with("Contents/MacOS") && dir.parent().and_then(|contents| contents.parent()).is_some_and(|app| app.extension().is_some_and(|ext| ext == "app"))))
}

#[cfg(target_os="linux")]
fn bundled()->bool{update::running_bundle().is_some()}

/// What `moonship help` tells of one command, as `ask` or `skill setup`: its
/// lines there, and for `assign` those of `ask`, whose options it takes. None
/// for what is no command, or answers for itself.
fn help_of(words: &[&str]) -> Option<String> {
    const OWN: [&str; 13] = ["agent", "bridge", "browser", "device", "devices", "hear", "help", "link", "mcp", "network", "projects", "review", "tasks"];
    if !matches!(words.len(), 1 | 2) || OWN.contains(&words[0]) {
        return None;
    }
    let (mut told, mut of_it) = (String::from("usage:"), false);
    for line in USAGE.trim().replacen("usage: ", "       ", 1).lines() {
        if let Some(form) = line.strip_prefix("       moonship ") {
            // As `pin <id>, unpin <id>`, one line of two commands, and as
            // `questions enable|disable`.
            let names = |words: &[&str]| form.split(", ").any(|form| {
                let mut form = form.split_whitespace();
                words.iter().all(|word| form.next().is_some_and(|named| named.split('|').any(|named| named == *word)))
            });
            of_it = names(words) || *words == ["assign"] && names(&["ask"]);
        }
        if of_it {
            told.push('\n');
            told.push_str(line);
        }
    }
    told.contains('\n').then_some(told)
}

const USAGE: &str = "
usage: moonship open [--] <command>...   open a Terminal running a command; prints its id
                                         inside Moonship it is a Helper of this Terminal
       moonship open --parent <id> -- <command>...
                                         open a Helper of the given Terminal
       moonship open --tab -- <command>...
                                         open an independent Tab
       moonship read <id> [--all]        print the Terminal's screen; with --all,
                                         everything that scrolled off it first
       moonship write <id> <text>        type text into the Terminal
       moonship clear <id>               forget what scrolled off the Terminal and
                                         blank the rows above its cursor, as Clear
                                         Scrollback does; a shell at its prompt draws
                                         the prompt anew
       moonship find <id> <text> [--before|--after <row>:<col>]
                                         where the text is in the Terminal's history
                                         and screen: its first and last cells, as
                                         row and column, rows counted from the first
                                         that scrolled off; the newest place, or the
                                         nearest before or after another; letters
                                         in either case unless it has a capital
       moonship watch <id>               print everything the Terminal's program writes
                                         from now on, until it is done
       moonship wait <id>                wait for the Terminal's program to exit, and
                                         exit the same way
       moonship resize <id> <cols> <rows> give the Terminal a new size
       moonship agent NAME [--browser] [--review] [--questions] [-- ARG...]
                                         use the tools in an interactive agent
       moonship mcp [--stdio] [--browser] [--review]    agent tools over stdio
       moonship projects list            saved workspaces on this computer as JSON
       moonship projects temp [FOLDER]   a shell in a folder as it is, without a project
       moonship projects help            create, share and delete workspaces
       moonship tasks list               scheduled tasks on this computer as JSON
       moonship tasks help               schedule words for an agent, run and pause them
       moonship network [--json]         computers and phones, and what is connected
       moonship network help             connect a phone with other computers of here
       moonship link [--json]            by which way each of them is connected now
       moonship review [changes|patch|revisions|worktrees] [--json]
                                         inspect this Terminal’s Git project
       moonship capabilities [topic] [--json]
                                         available actions, examples and limits here
       moonship agents [--json]          programs available to ask, and live Agents,
                                         each with its project
       moonship usage [--json] [--kept] [<agent|profile>...]
                                         what the plan behind each profile of the
                                         agents installed, or behind those named
                                         (claude, claude@work), has left, as the
                                         agent's own program tells it: one line
                                         for each, the window that holds it back
                                         first, or one JSON object; it costs no
                                         message. --kept: what was read in the
                                         last minutes will do
       moonship agents versions [--json] [--fresh] [<agent|profile>...]
                                         of each profile, or those named: the
                                         version of its agent installed, the
                                         newest the way it was installed brings,
                                         and the command that brings it; --fresh
                                         reads them anew
       moonship agents update <profile>... [--anyway]
       moonship agents update --all [--anyway] [--everywhere]
                                         update those agents, or all that are
                                         behind, each program once, and say how
                                         each goes; agents at work are waited
                                         for, unless --anyway; --everywhere on
                                         this and every connected computer
       moonship ask [options] <agent|@id> <question|->
                                         ask in a new Helper, which works in this
                                         folder, or continue in one;
                                         a profile's id asks its agent as that
                                         profile sets it up: claude@work
                                         options before the target: --async, --key <key>,
                                         --tab for a tab of its own instead of a Helper,
                                         --model <name>, --parent <id>, --timeout <seconds>,
                                         --json. Use - to read a message from stdin
       moonship assign [options] <agent|@id> <task|->
                                         give it a task with edits in this folder,
                                         with the options of ask
       moonship answer <receipt> [--timeout <seconds>] [--json]
                                         wait for that turn, leaving the Helper open
       moonship history <receipt> [--json]
                                         the conversation, in order
       moonship inbox [--json] [--wait <seconds>] [--parent <id>]
                                         unread results and questions for this Terminal
       moonship reply [options] <receipt> <text|->
                                         clarify the same Ask or Task with its permissions
       moonship cancel <receipt>         stop that turn and leave the Helper open
       moonship unqueue <receipt>        remove one message before it starts
       moonship resume-queue <receipt>   restart at the first paused message
                                         use --parent <id> outside the opening Terminal
                                         exit 2 while pending, exit 3 when input or
                                         attention is needed. Collect with answer
       moonship chat list                chats that run here: Terminal, chat, agent, phase, folder
       moonship chat read <id> [--json]  a chat's whole conversation, by Terminal or chat id
       moonship chat read <agent>:<session> [--all] [--since] [--json]
                                         any conversation of this computer, open or closed,
                                         by the first eight letters or all of its id: its
                                         end where it is long; --all for all of it, --since
                                         for what was said since it began from another
       moonship chat send <id> [--wait] [--json] <text|->
                                         send it a message; prints the message's id, or
                                         with --wait the answer: exit 0 done, 1 failed or
                                         stopped, 2 while the agent asks something
       moonship chat give <terminal> [--by <name>] <text|->
                                         words for the agent there, after its turn and only
                                         while it is in front: sent ID, waiting ID WHY or
                                         refused WHY; in a Terminal they are that Terminal's
       moonship chat stop <id>           stop the turn that runs
       moonship chat go-on <id> [off]    say “continue” once its plan starts anew,
                                         unless you write first; off takes that off
       moonship chat answer <id> <ask> <choice>
                                         answer a card, from outside Moonship's Terminals
       moonship chat show <file|-> [--title <words>] [--json]
                                         take an HTML page into this Terminal's chat and
                                         print the line that shows it in an answer; see
                                         moonship chat show --help
       moonship chat --play <file>       play a script of a chat, for windows and phones
       moonship status                   the Status of every Agent, one per line:
                                         id, status, what it waits for, app, message
       moonship layout                   where every Terminal sits: a line for each
                                         Sidebar row, tab <id> or split <parts>, then
                                         the Pins, the unseen, the Helpers, the focus
       moonship sidebar                  what the Sidebar shows, then each change as
                                         it comes, each followed by an empty line:
                                         the layout, or one Terminal: terminal <id>,
                                         its name or else its title, program, exit
                                         code, status, what it waits for, app,
                                         message, how many times it needed you
       moonship join <id> <target> left|right|up|down
                                         make the Terminal a Pane beside another
       moonship divide <id> left|right|up|down <percent>
                                         put the divider on that side of the
                                         Terminal's Pane that far across its Split
       moonship balance <id>             give each part of the Terminal's Split the
                                         same share of its row or column
       moonship tab <id> [<position>]    make the Terminal a Tab, at a position of the
                                         Sidebar counted from 1 or after its Split
       moonship move <id> <position>     move the Terminal's Tab or Split
       moonship rename <id> <name>       name the Terminal in the Sidebar, in place
                                         of its title; an empty name gives the
                                         title back
       moonship pin <id>, unpin <id>     keep the Terminal at the top, or not
       moonship focus <id>               show the Terminal and look at it: it no
                                         longer counts as unseen
       moonship close <id> [--helpers]   close the Terminal, hanging its program up;
                                         with --helpers, the Terminals it opened too
       moonship sleep <id>... [--anyway] put the quiet agents of these Terminals to
                                         sleep: their programs end, and the Terminals
                                         keep their last screens and conversations; one
                                         that would lose something, as words typed and
                                         not sent, stays awake and says what, unless a
                                         person adds --anyway
       moonship sleep --quiet            the same for every quiet agent here but the
                                         one looked at
       moonship wake <id>...             bring such agents back in their conversations,
                                         as Return in the Terminal or a message does
       moonship attach <id>              show the Terminal here and type into it;
                                         Ctrl-\\ detaches
       moonship app [<id>]               open the App: the Sidebar, and the Terminal
                                         looked at beside it; with an id, a window
                                         onto that Terminal alone
       moonship picture                  put a picture of a window, or of a part of
                                         the screen, into your message in the App, as
                                         its Add Window to Chat does; give it a key in
                                         your desktop's settings (Linux)
       moonship render <id> <file.png> [--theme <name>]
                                         draw the Terminal's screen into a PNG,
                                         as the App shows it: in the settings'
                                         font, and their theme for a dark
                                         appearance unless --theme names one
       moonship settings                 print the settings the App applies, as a
                                         settings file, and tell each problem in it
       moonship profiles [--json]        print the agents as they are set up here,
                                         as a profiles file, and tell each problem
                                         in it
       moonship profiles set <id> <key> [<value>]
                                         change one line of a profile, as
                                         claude@work; without a value it goes.
                                         Keys: name, program, home, arguments,
                                         environment, model, effort, fallback
                                         (the profile a start goes to while
                                         its plan is used up), hidden (yes
                                         leaves it out of pickers), colour
       moonship profiles remove <id>     take a profile away
       moonship theme list               list every theme, built-in and imported
       moonship theme import <source> [<name>]
                                         import a Ghostty or iTerm2 theme file, or a
                                         Ghostty theme by name, and print its name
       moonship theme remove <name>      remove an imported theme
       moonship sound blocked|done|error [--wav <file>]
                                         play the sound an Alert makes; with --wav,
                                         write it to a WAVE file instead
       moonship restore                  bring back the Terminals of before a reboot,
                                         each a shell in its folder, as the App does
                                         when it opens: once, and only when asked
       moonship hooks [install|remove]   whether Claude Code runs Moonship's hook as
                                         each session starts, so that Moonship can
                                         resume it after a reboot: claude, installed,
                                         not installed or not found, and its settings
                                         file; after adding the hook there, or taking
                                         it away and leaving the file as it was
       moonship hook claude              what that hook runs: tells Moonship how to
                                         resume the session, and, where Moonship's
                                         skill is set up, claude where it runs
       moonship skill setup [--agent <name>]... [--dry-run] [--force]
                                         teach the agents on this computer to use
                                         Moonship, as each is found by its folder
                                         or its program, or as named: claude, codex,
                                         opencode, pi; for each of its accounts:
                                         Moonship's skill where it
                                         reads skills, a hook that tells each
                                         conversation it runs in Moonship where the
                                         agent has hooks (Claude Code, Codex),
                                         a mod with which the chat of a Claude Code
                                         in a Terminal goes back without typing
                                         there, and an extension with which the chat
                                         of a Pi in a Terminal goes back in its
                                         conversation; one line for each, what was
                                         done, and the file; a file you changed, or
                                         one of another's, stays as it is, but for
                                         --force, which replaces it
       moonship skill remove [--agent <name>]... [--dry-run]
                                         take them away from every agent, or from
                                         those named; whatever else is in the files
                                         stays as it was
       moonship skill setup|remove --everywhere
                                         the same on this computer and on every other
                                         one of yours, those added later too; one
                                         that is not connected is told as it comes
                                         back
       moonship --version                 show the installed version
       moonship --on <name> <command>     use a remote computer for app, Terminal and Agent commands
       moonship bridge help              manage connections to other computers
       moonship browser help             open and control Chromium pages in the App
       moonship browser open <url>       open an HTTP(S) link and print its page id
       moonship browser status           check the running App for Chromium
       moonship device help              see and use this computer's iOS simulators and
                                         Android emulators, as in the App's right panel
       moonship skill version            installed binary's skill revision
       moonship skill refresh            refresh unmodified older Moonship skills
       moonship skill status [--json] [--everywhere]
                                         for each agent: found or not, then its skill,
                                         its hook, Claude Code's mod and Pi's
                                         extension: current,
                                         outdated, changed, kept (changed, and you
                                         keep it), missing, foreign, unreadable or
                                         unsupported, and the file; then the same
                                         for each account that keeps its own
       moonship skill show               the guide Moonship's skill gives agents
       moonship questions                installed question hooks on this computer
       moonship questions enable|disable claude|codex
                                         optional local question hooks
       moonship secret ask <name> --why <words> [--url <address>] [--name <variable>]
                                         ask the person for a key or a password on
                                         a card in this Terminal's chat: prints the
                                         path of the file it is kept in, never the
                                         key; see moonship secret help
       moonship signal open <id> [count]
       moonship signal resolve <id> [item]
                                         any program can signal a pending question
                                         in its own Terminal, items start at 1
       moonship signal open <id> --says <words> [--url <address>]
       moonship signal wait <id> [seconds]
                                         say what the person is to do elsewhere, as
                                         a sign-in, and wait until they did it
       moonship hook codex               what Codex's hook runs: tells Codex where it
                                         runs, where Moonship's skill is set up
       moonship handoff                  move every Terminal to the moonship binary now
                                         installed, without stopping anything
       moonship updates [--json] [--everywhere]
                                         the versions of Moonship and of every
                                         agent, here or on every connected
                                         computer, and what goes on with them
       moonship updates all [--everywhere]
                                         bring all of them that are behind
       moonship updates by-itself [install|check|off [moonship|agents]] [--everywhere]
                                         whether new versions install by
                                         themselves, are only told of, or neither
       moonship update [--check]         install the newest Moonship in place of the
                                         installation of Moonship, signed by
                                         BGN Research, and move every Terminal to
                                         it; with --check, only tell whether it is
                                         newer
       moonship shutdown                 end every Terminal and the Core
       moonship help                     tell of every command, as here
";

fn open(command: &[&str], parent: Option<u32>, tab: bool) -> Result<(), String> {
    let remote = bridge::selected().is_some();
    let cwd = if remote { std::path::PathBuf::new() } else { std::env::current_dir().map_err(|e| e.to_string())? };
    let mut argv: Vec<_> = command.iter().map(|s| s.to_string()).collect();
    // Found here, it runs with what this shell has, such as a key exported
    // a moment ago. A startup file would put its own value back.
    if !remote && argv.first().is_some_and(|name| !agents::on_path(name)) {
        agents::pin(&mut argv);
    }
    // The program starts where this command runs, with what it has.
    let opener = cli::terminal().filter(|_| !tab && !remote).map(|id| format!("MOONSHIP_TERMINAL={id}"));
    let env = std::env::vars_os()
        .filter(|(k, _)| !remote && k != "MOONSHIP_TERMINAL")
        .filter_map(|(k, v)| Some(format!("{}={}", k.into_string().ok()?, v.into_string().ok()?)))
        .chain(opener)
        .collect();
    let cwd = cwd.display().to_string();
    let request = match parent {
        Some(parent) => Request::Helper { parent, argv, cwd, env, focus: false },
        None => Request::Open { argv, cwd, env },
    };
    match cli::ask(&request) {
        Ok(Reply::Opened { id }) => {
            println!("{id}");
            Ok(())
        }
        other => Err(failure(other)),
    }
}

fn read(id: &str, history: bool) -> Result<(), String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    match cli::ask(&Request::Read { id, history }) {
        Ok(Reply::Screen { rows }) => {
            println!("{}", rows.join("\n"));
            Ok(())
        }
        other => Err(failure(other)),
    }
}

fn write(id: &str, text: &str) -> Result<(), String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    // To the Core these are keys as any, which one asleep takes for nothing.
    asleep::line::awake(id)?;
    match cli::ask(&Request::Write { id, bytes: text.as_bytes().to_vec() }) {
        Ok(Reply::Done) => Ok(()),
        other => Err(failure(other)),
    }
}

fn clear(id: &str) -> Result<(), String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    match cli::ask(&Request::Clear { id }) {
        Ok(Reply::Done) => Ok(()),
        other => Err(failure(other)),
    }
}

/// Prints where `text` is in a Terminal, nearest the end or a place `at`,
/// before or after it: first row, first column, last row, last column.
fn find(id: &str, text: &str, at: Option<(&str, bool)>) -> Result<(), String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    let place = |at: &str| at.split_once(':').and_then(|(row, col)| Some((row.parse().ok()?, col.parse().ok()?)));
    let ((row, col), backwards) = match at {
        None => ((u64::MAX, 0), true),
        Some((at, backwards)) => (place(at).ok_or(format!("not a row and column: {at}"))?, backwards),
    };
    match cli::ask(&Request::Find { id, text: text.to_owned(), row, col, backwards, count: false }) {
        Ok(Reply::Found { place: Some(((row, col), (last_row, last_col))), .. }) => {
            println!("{row} {col} {last_row} {last_col}");
            Ok(())
        }
        Ok(Reply::Found { place: None, .. }) => Err("not found".into()),
        other => Err(failure(other)),
    }
}

/// One line per Agent: its Terminal, Status, what it waits for, its app
/// and its message, separated by tabs, with `-` for what it did not say.
fn status() -> Result<(), String> {
    match cli::ask_running(&Request::Status) {
        Ok(None) => Ok(()),
        Ok(Some(Reply::Agents { agents })) => {
            let dash = |s: &str| if s.is_empty() { "-".to_owned() } else { s.to_owned() };
            for a in agents {
                let inferred = if a.inferred { "\tinferred" } else { "" };
                println!("{}\t{}\t{}\t{}\t{}{inferred}", a.id, a.status, dash(&a.kind), dash(&a.app), a.message);
            }
            Ok(())
        }
        Ok(Some(other)) => Err(failure(Ok(other))),
        Err(e) => Err(e.to_string()),
    }
}

fn layout() -> Result<(), String> {
    match cli::ask(&Request::Layout) {
        Ok(Reply::Sidebar(sidebar)) => {
            print!("{sidebar}");
            Ok(())
        }
        other => Err(failure(other)),
    }
}

/// Prints what the Sidebar shows, then each change as it comes, until the
/// Core is gone for good: after a crash, follows the Core the Keeper starts
/// next, which tells everything again.
fn sidebar() -> Result<(), String> {
    use std::io::Write;
    let mut next = Some(cli::connect().map_err(|e| e.to_string())?);
    let mut out = std::io::stdout().lock();
    while let Some(mut stream) = next.take() {
        if wire::send(&mut stream, &Request::Sidebar.encode()).is_ok() {
            while let Ok(message) = wire::receive(&mut stream, wire::MAX_FRAME) {
                let text = match Reply::decode(&message) {
                    Some(Reply::Sidebar(sidebar)) => sidebar.to_string(),
                    Some(Reply::Facts(facts)) => facts_line(&facts),
                    Some(Reply::Failed { reason }) => return Err(reason),
                    // What a newer Core says that this version does not know.
                    _ => continue,
                };
                if writeln!(out, "{text}").and_then(|()| out.flush()).is_err() {
                    return Ok(()); // whoever read it has gone
                }
            }
        }
        next = cli::reconnect();
    }
    Ok(())
}

/// A Terminal's Facts as `moonship sidebar` prints them.
fn facts_line(facts: &wire::Facts) -> String {
    let dash = |s: &str| if s.is_empty() { "-".to_owned() } else { s.to_owned() };
    let exit = facts.exited.map_or("-".to_owned(), |status| exit_code(status).to_string());
    let wire::Facts { id, title, program, status, kind, app, message, marks, inferred, name, .. } = facts;
    // The name the user gave it, as the Sidebar shows, else the title.
    let title = if name.is_empty() { title } else { name };
    let words = [title, program].map(|s| dash(s));
    let [title, program] = &words;
    let inferred = if *inferred { "\tinferred" } else { "" };
    format!("terminal {id}\t{title}\t{program}\t{exit}\t{}\t{}\t{}\t{message}\t{marks}{inferred}\n", dash(status), dash(kind), dash(app))
}

/// A wait status as a shell says it: the exit code, or 128 and the signal.
fn exit_code(status: i32) -> u8 {
    match status & 0x7f {
        0 => (status >> 8) as u8,
        signal => 128 + signal as u8,
    }
}

fn terminal_id(id: &str) -> Result<u32, String> {
    id.parse().map_err(|_| format!("not a terminal id: {id}"))
}

fn position(at: &str) -> Result<u32, String> {
    at.parse().map_err(|_| format!("not a position: {at}"))
}

/// Asks for a change, which the Core answers with whether it made it.
fn change(request: &Request) -> Result<(), String> {
    match cli::ask(request) {
        Ok(Reply::Done) => Ok(()),
        other => Err(failure(other)),
    }
}

fn join(id: &str, target: &str, side: &str) -> Result<(), String> {
    let side = layout::Side::named(side).ok_or(format!("not a side: {side}"))?;
    change(&Request::Join { id: terminal_id(id)?, target: terminal_id(target)?, side: layout::side_code(side) })
}

fn divide(id: &str, side: &str, percent: &str) -> Result<(), String> {
    let side = layout::Side::named(side).ok_or(format!("not a side: {side}"))?;
    let percent = percent.parse::<f64>().ok().filter(|p| (0.0..=100.0).contains(p));
    let at = (percent.ok_or("not a percentage from 0 to 100")? * 10_000.0).round() as u32;
    change(&Request::Divide { id: terminal_id(id)?, side: layout::side_code(side), at })
}

fn tab(id: &str, at: &str) -> Result<(), String> {
    change(&Request::Tab { id: terminal_id(id)?, at: position(at)? })
}

fn move_to(id: &str, at: &str) -> Result<(), String> {
    change(&Request::Move { id: terminal_id(id)?, at: position(at)? })
}

fn close(id: &str, helpers: bool) -> Result<(), String> {
    change(&Request::Close { id: terminal_id(id)?, helpers })
}

fn focus(id: &str) -> Result<(), String> {
    change(&Request::Focus { id: terminal_id(id)? })
}

/// Names a Terminal, or gives it back its title.
fn rename(id: &str, name: &str) -> Result<(), String> {
    newer(&Request::Rename { id: terminal_id(id)?, name: name.to_owned() }, "rename a Terminal")
}

/// Gives each part of a Terminal's Split the same share.
fn balance(id: &str) -> Result<(), String> {
    newer(&Request::Balance { id: terminal_id(id)? }, "balance a Split")
}

/// Asks what only a Core of this version or later does, `what`: an older
/// one takes the request for a malformed one.
fn newer(request: &Request, what: &str) -> Result<(), String> {
    match cli::ask(request) {
        Ok(Reply::Done) => Ok(()),
        Ok(Reply::Failed { reason }) if reason == "malformed request" => {
            Err(format!("the Core is an older version, which cannot {what}: run moonship handoff first"))
        }
        other => Err(failure(other)),
    }
}

fn pin(id: &str, pinned: bool) -> Result<(), String> {
    change(&Request::Pin { id: terminal_id(id)?, pinned })
}

fn resize(id: &str, cols: &str, rows: &str) -> Result<(), String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    let size = |n: &str| n.parse::<u16>().ok().filter(|&n| n > 0).ok_or(format!("not a size: {n}"));
    match cli::ask(&Request::Resize { id, cols: size(cols)?, rows: size(rows)?, cell: None, colors: None }) {
        Ok(Reply::Done) => Ok(()),
        other => Err(failure(other)),
    }
}

fn watch(id: &str) -> Result<(), String> {
    use std::io::Write as _;
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    let mut stream = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    cli::for_output(&stream);
    wire::send(&mut stream, &Request::Watch { id }.encode()).map_err(|e| e.to_string())?;
    let mut stdout = std::io::stdout().lock();
    loop {
        let message = wire::receive(&mut stream, wire::MAX_FRAME).map_err(|e| e.to_string())?;
        match Reply::decode(&message) {
            Some(Reply::Watching) => eprintln!("moonship: watching terminal {id}"),
            Some(Reply::Output { bytes }) => {
                if stdout.write_all(&bytes).and_then(|()| stdout.flush()).is_err() {
                    return Ok(()); // whoever read our output has gone
                }
            }
            Some(Reply::Done) => return Ok(()),
            Some(Reply::Failed { reason }) => return Err(reason),
            // A connection outlives Handoffs: a newer Core may say more.
            _ => {}
        }
    }
}

/// Draws a Terminal's screen into a PNG, as the App shows it.
fn app_window(id: &str, control: bool) -> Result<(), String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    app::window::run(id, control)
}

/// Draws a Terminal as the App would: in the settings' font, and their
/// theme for a dark appearance unless `theme` names one.
fn render(id: &str, path: &str, theme: Option<&str>) -> Result<(), String> {
    let settings = match settings::path().map(|path| (settings::read(&path, &settings::Settings::default()), path)) {
        Some((Ok(Some((settings, problems))), path)) => {
            for problem in &problems {
                eprintln!("moonship: {}", settings::told(&path, problem));
            }
            settings
        }
        Some((Err(reason), _)) => return Err(reason),
        Some((Ok(None), _)) | None => settings::Settings::default(),
    };
    let theme = match theme {
        Some(name) => app::theme::Theme::named(name).ok_or_else(|| format!("no theme {name}: {}", app::theme::available_names().join(", ")))?,
        None => settings.theme.1,
    };
    let screen = screen_of(id)?;
    app::render_png(&screen, &theme, settings.terminal_font()?, std::path::Path::new(path))
}

/// A Terminal's screen as it is now, shown to a viewer.
pub(crate) fn screen_of(id: &str) -> Result<vt::Screen, String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    let mut stream = cli::connect_running().map_err(|e| e.to_string())?.ok_or("no Core is running")?;
    wire::send(&mut stream, &Request::Attach { id }.encode()).map_err(|e| e.to_string())?;
    let receive = |stream: &mut std::os::unix::net::UnixStream| -> Result<Option<Reply>, String> {
        let message = wire::receive(stream, wire::MAX_FRAME).map_err(|e| e.to_string())?;
        Ok(Reply::decode(&message))
    };
    let (mut screen, mut owed) = match receive(&mut stream)? {
        Some(Reply::Attached { cols, rows, len }) => (vt::Screen::new(cols, rows), len),
        Some(Reply::Failed { reason }) => return Err(reason),
        other => return Err(format!("unexpected reply: {other:?}")),
    };
    while owed > 0 {
        match receive(&mut stream)? {
            Some(Reply::Output { bytes }) => {
                screen.feed(&bytes);
                owed = owed.saturating_sub(bytes.len() as u64);
            }
            Some(Reply::Done) => break,
            Some(Reply::Failed { reason }) => return Err(reason),
            _ => {}
        }
    }
    Ok(screen)
}

/// Waits for the Terminal's program to exit, and returns the exit code a
/// shell would report: the program's own, or 128 plus the signal that
/// ended it.
fn wait(id: &str) -> Result<u8, String> {
    let id = id.parse().map_err(|_| format!("not a terminal id: {id}"))?;
    match cli::ask_running(&Request::Wait { id }) {
        Ok(Some(Reply::Exited { status })) => Ok(exit_code(status)),
        Ok(None) => Err("no Core is running".into()),
        Ok(Some(other)) => Err(failure(Ok(other))),
        Err(e) => Err(failure(Err(e))),
    }
}

fn handoff() -> Result<(), String> {
    match cli::ask_running(&Request::Handoff) {
        Ok(Some(Reply::Done)) => Ok(()),
        Ok(None) => Err("no Core is running".into()),
        Ok(Some(other)) => Err(failure(Ok(other))),
        Err(e) => Err(failure(Err(e))),
    }
}

fn restore() -> Result<(), String> {
    match cli::restore(cli::new_shell(&settings::current())) {
        Ok(Reply::Restored { ids }) => {
            ids.iter().for_each(|id| println!("{id}"));
            Ok(())
        }
        other => Err(failure(other)),
    }
}

fn failure(reply: std::io::Result<Reply>) -> String {
    match reply {
        Ok(Reply::Failed { reason }) => reason,
        Ok(other) => format!("unexpected reply: {other:?}"),
        Err(e) => e.to_string(),
    }
}

#[cfg(test)]
mod earlier_tests;
