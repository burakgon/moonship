//! Open In: a workspace's folder, a file at its line or a changed file in
//! the person's own editor. The editors are found on this computer, off
//! the window's thread: the apps macOS has in its Applications folders, or
//! the programs on the PATH of Linux. What opens them is a program and its
//! words, made here and started by the caller; a lab gives a folder of
//! stand-ins in `MOONSHIP_EDITORS`, and then no other program is found or
//! started, the system's opener too.
//!
//! A workspace on another computer opens where an editor reaches it over
//! SSH by the address its Bridge uses: VS Code and those made from it that
//! have Remote-SSH, and Zed. The rest are not offered there.

use std::path::{Path, PathBuf};

/// Where a lab's stand-in editors are.
pub const STAND_INS: &str = "MOONSHIP_EDITORS";

/// How an editor is told a file's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// `code --goto FILE:LINE`, as VS Code and those made from it.
    Goto,
    /// `zed FILE:LINE`, as Zed and Sublime Text.
    Colon,
    /// `idea --line LINE FILE`, as the JetBrains family.
    Line,
    /// `xed --line LINE FILE`.
    Xcode,
    /// Finder, or the file manager: a file is shown in its folder.
    Folder,
    /// What the system opens a file with.
    System,
}

/// An editor Moonship knows: its id, its name, its apps on macOS and the
/// program inside them, its commands on Linux, and the words that go
/// before a path.
struct Kind {
    id: &'static str,
    name: &'static str,
    // Where a Mac finds it: Linux looks on the PATH alone.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    apps: &'static [&'static str],
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    inside: &'static str,
    commands: &'static [&'static str],
    base: &'static [&'static str],
    style: Style,
    /// The scheme of its address for a folder over SSH.
    remote: Option<&'static str>,
}

const fn kind(id: &'static str, name: &'static str, apps: &'static [&'static str], inside: &'static str, commands: &'static [&'static str], style: Style, remote: Option<&'static str>) -> Kind {
    Kind { id, name, apps, inside, commands, base: &[], style, remote }
}

/// The program inside an app made from VS Code.
const CODE_BIN: &str = "Contents/Resources/app/bin";

/// Every editor Moonship knows, in the order the menu lists them. A
/// favourite is kept by its id. The list and the names its apps have, in
/// versions too, follow T3 Code's `packages/contracts/src/editor.ts` and
/// `packages/shared/src/editor.ts` (MIT).
const KINDS: &[Kind] = &[
    // Cursor's own words open the editor, also while its Agents window is in front.
    Kind { base: &["--classic"], ..kind("cursor", "Cursor", &["Cursor.app"], CODE_BIN, &["cursor"], Style::Goto, Some("cursor")) },
    kind("vscode", "VS Code", &["Visual Studio Code.app"], CODE_BIN, &["code"], Style::Goto, Some("vscode")),
    kind("vscode-insiders", "VS Code Insiders", &["Visual Studio Code - Insiders.app"], CODE_BIN, &["code-insiders"], Style::Goto, Some("vscode-insiders")),
    kind("vscodium", "VSCodium", &["VSCodium.app"], CODE_BIN, &["codium"], Style::Goto, Some("vscodium")),
    kind("windsurf", "Windsurf", &["Windsurf.app"], CODE_BIN, &["windsurf"], Style::Goto, None),
    kind("trae", "Trae", &["Trae.app"], CODE_BIN, &["trae"], Style::Goto, None),
    // Kiro's and Antigravity's commands on a PATH may be their agents'
    // programs: they are found as apps alone.
    kind("kiro", "Kiro", &["Kiro.app"], CODE_BIN, &[], Style::Goto, None),
    // `Antigravity.app` is its hub, not the editor.
    kind("antigravity", "Antigravity", &["Antigravity IDE.app"], CODE_BIN, &[], Style::Goto, None),
    kind("zed", "Zed", &["Zed.app", "Zed Preview.app"], "Contents/MacOS/cli", &["zeditor", "zed"], Style::Colon, Some("zed")),
    kind("xcode", "Xcode", &["Xcode.app"], "", &["xed"], Style::Xcode, None),
    kind("sublime", "Sublime Text", &["Sublime Text.app"], "Contents/SharedSupport/bin/subl", &["subl"], Style::Colon, None),
    kind("idea", "IntelliJ IDEA", &["IntelliJ IDEA.app", "IntelliJ IDEA Ultimate.app", "IntelliJ IDEA CE.app", "IntelliJ IDEA Community Edition.app"], "", &["idea"], Style::Line, None),
    kind("pycharm", "PyCharm", &["PyCharm.app", "PyCharm Professional Edition.app", "PyCharm CE.app", "PyCharm Community Edition.app"], "", &["pycharm"], Style::Line, None),
    kind("webstorm", "WebStorm", &["WebStorm.app"], "", &["webstorm"], Style::Line, None),
    kind("goland", "GoLand", &["GoLand.app"], "", &["goland"], Style::Line, None),
    kind("clion", "CLion", &["CLion.app"], "", &["clion"], Style::Line, None),
    kind("rustrover", "RustRover", &["RustRover.app"], "", &["rustrover"], Style::Line, None),
    kind("phpstorm", "PhpStorm", &["PhpStorm.app"], "", &["phpstorm"], Style::Line, None),
    kind("rubymine", "RubyMine", &["RubyMine.app"], "", &["rubymine"], Style::Line, None),
    kind("rider", "Rider", &["Rider.app", "JetBrains Rider.app"], "", &["rider"], Style::Line, None),
    kind("datagrip", "DataGrip", &["DataGrip.app"], "", &["datagrip"], Style::Line, None),
    kind("dataspell", "DataSpell", &["DataSpell.app"], "", &["dataspell"], Style::Line, None),
    kind("aqua", "Aqua", &["Aqua.app"], "", &["aqua"], Style::Line, None),
    kind("android-studio", "Android Studio", &["Android Studio.app"], "", &["studio"], Style::Line, None),
    kind("files", if cfg!(target_os = "macos") { "Finder" } else { "Files" }, &[], "", &[], Style::Folder, None),
    kind("system", "Default App", &[], "", &[], Style::System, None),
];

/// An editor found on this computer, and the program that starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    pub id: &'static str,
    pub name: &'static str,
    /// Its command, or on macOS its app where that has none to run.
    program: String,
    /// `program` is an app, opened by the system's opener.
    app: bool,
    base: &'static [&'static str],
    style: Style,
    remote: Option<&'static str>,
}

impl Editor {
    /// Whether it opens a folder: the system's default app opens files.
    pub fn opens_folders(&self) -> bool {
        self.style != Style::System
    }

    /// Whether it opens a folder of another computer over SSH.
    pub fn reaches(&self) -> bool {
        self.remote.is_some()
    }
}

/// What is opened: a folder, or a file at a line, and the workspace's
/// folder it is in, for the editors that open a file in its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    pub line: Option<u32>,
    pub folder: bool,
    pub root: Option<String>,
}

/// Another computer, as its Bridge reaches it: `user@host` or an SSH
/// alias, and a port where one was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub destination: String,
    pub port: Option<u16>,
}

/// The editors found on this computer, and the program that opens files
/// and addresses as the system does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub editors: Vec<Editor>,
    pub opener: String,
}

impl Found {
    pub fn by_id(&self, id: &str) -> Option<&Editor> {
        self.editors.iter().find(|e| e.id == id)
    }

    /// Those that open `target`: on another computer only those that reach
    /// it, and a folder only in those that open folders.
    pub fn for_target(&self, folder: bool, remote: bool) -> impl Iterator<Item = &Editor> {
        self.editors.iter().filter(move |e| (!remote || e.reaches()) && (!folder || e.opens_folders()))
    }
}

/// The editors on this computer: in the stand-ins' folder alone where a lab
/// gives one. It looks at the disk: never on the window's thread.
pub fn find() -> Found {
    match std::env::var_os(STAND_INS).map(PathBuf::from).filter(|p| p.is_absolute()) {
        Some(folder) => find_in(&folder),
        None => find_here(),
    }
}

/// A lab's: each editor by its first command, and the opener as `open`.
fn find_in(folder: &Path) -> Found {
    let opener = folder.join("open");
    let has_opener = opener.is_file();
    let editors = KINDS
        .iter()
        .filter_map(|kind| match kind.style {
            Style::Folder | Style::System => has_opener.then(|| editor(kind, opener.to_string_lossy().into_owned(), false)),
            _ => {
                let program = kind.commands.iter().map(|c| folder.join(c)).find(|p| p.is_file())?;
                Some(editor(kind, program.to_string_lossy().into_owned(), false))
            }
        })
        .collect();
    Found { editors, opener: if has_opener { opener.to_string_lossy().into_owned() } else { String::new() } }
}

fn editor(kind: &Kind, program: String, app: bool) -> Editor {
    Editor { id: kind.id, name: kind.name, program, app, base: if app { &[] } else { kind.base }, style: kind.style, remote: kind.remote }
}

/// Whether `entry` is the app `name` with a version, as JetBrains Toolbox
/// names them: "IntelliJ IDEA 2024.3.app". A name alone that begins the
/// same is not: "Visual Studio Code - Insiders.app" is not VS Code's.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn versioned(entry: &str, name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".app") else { return false };
    entry
        .strip_prefix(stem)
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|rest| rest.strip_suffix(".app"))
        .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

#[cfg(target_os = "macos")]
fn find_here() -> Found {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let mut places = vec![PathBuf::from("/Applications")];
    if let Some(home) = &home {
        places.push(home.join("Applications"));
        places.push(home.join("Applications/JetBrains Toolbox"));
    }
    // Each place's apps, read once.
    let listed: Vec<(PathBuf, Vec<String>)> = places
        .iter()
        .map(|place| {
            let names = std::fs::read_dir(place).map(|dir| dir.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()).unwrap_or_default();
            (place.clone(), names)
        })
        .collect();
    let app_of = |kind: &Kind| -> Option<PathBuf> {
        kind.apps.iter().find_map(|app| {
            listed.iter().find_map(|(place, names)| {
                names.iter().find(|n| *n == app).or_else(|| names.iter().filter(|n| versioned(n, app)).max()).map(|n| place.join(n)).filter(|p| p.is_dir())
            })
        })
    };
    let opener = "/usr/bin/open".to_owned();
    let mut editors = vec![];
    for kind in KINDS {
        match kind.style {
            Style::Folder | Style::System => editors.push(editor(kind, opener.clone(), false)),
            // Xcode's own program for a file at a line is outside it.
            Style::Xcode => {
                if let Some(app) = app_of(kind) {
                    let xed = Path::new("/usr/bin/xed");
                    editors.push(if xed.is_file() { editor(kind, xed.to_string_lossy().into_owned(), false) } else { editor(kind, app.to_string_lossy().into_owned(), true) });
                }
            }
            _ => {
                let Some(app) = app_of(kind) else { continue };
                // The program an app made from VS Code has in it, by its own
                // name or as `code`.
                let inside = match kind.inside {
                    CODE_BIN => kind.commands.iter().map(|c| app.join(CODE_BIN).join(c)).chain([app.join(CODE_BIN).join("code")]).find(|p| p.is_file()),
                    "" => None,
                    inside => Some(app.join(inside)).filter(|p| p.is_file()),
                };
                // JetBrains' apps are told the line through the system's
                // opener, as JetBrains says for macOS.
                editors.push(match inside {
                    Some(inside) => editor(kind, inside.to_string_lossy().into_owned(), false),
                    None => editor(kind, app.to_string_lossy().into_owned(), true),
                });
            }
        }
    }
    Found { editors, opener }
}

#[cfg(not(target_os = "macos"))]
fn find_here() -> Found {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    // The PATH, and where editors put their commands when a desktop's
    // PATH does not name it; JetBrains Toolbox's scripts too.
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| home.as_ref().map(|h| h.join(".local/share")));
    dirs.extend(home.iter().map(|h| h.join(".local/bin")).chain(["/usr/local/bin", "/usr/bin", "/snap/bin"].map(PathBuf::from)).chain(data.map(|d| d.join("JetBrains/Toolbox/scripts"))));
    // OpenZFS's daemon is called zed too, in a folder of the system's.
    let on_path = |command: &str| {
        dirs.iter().filter(|dir| !(command == "zed" && dir.ends_with("sbin"))).map(|dir| dir.join(command)).find(|p| p.is_file())
    };
    let opener = on_path("xdg-open").map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut editors = vec![];
    for kind in KINDS {
        match kind.style {
            Style::Folder | Style::System if !opener.is_empty() => editors.push(editor(kind, opener.clone(), false)),
            Style::Folder | Style::System | Style::Xcode => {}
            _ => {
                if let Some(program) = kind.commands.iter().find_map(|c| on_path(c)) {
                    editors.push(editor(kind, program.to_string_lossy().into_owned(), false));
                }
            }
        }
    }
    Found { editors, opener }
}

/// Whether a place can be told to an editor. Another computer tells where its
/// folders and files are: one that is no whole path would be read as an
/// option of the editor's, or as a part of the address before it.
fn tellable(place: &str) -> bool {
    place.starts_with('/') && !place.contains(char::is_control)
}

/// The words that open `target` in `editor`: a program and its arguments,
/// never through a shell. None where it cannot open it there. How each is
/// told a folder, a line and a project follows T3 Code's
/// `apps/server/src/process/externalLauncher.ts` (MIT).
pub fn words(editor: &Editor, target: &Target, remote: Option<&Remote>, opener: &str) -> Option<Vec<String>> {
    if !tellable(&target.path) || !target.root.as_deref().is_none_or(tellable) {
        return None;
    }
    let path = target.path.as_str();
    let line = target.line.filter(|_| !target.folder);
    let program = editor.program.as_str();
    let own = |words: &[&str]| Some(words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>());
    let with_base = |words: &[&str]| Some([program].iter().chain(editor.base).chain(words).map(|w| (*w).to_owned()).collect::<Vec<_>>());
    if let Some(remote) = remote {
        let scheme = editor.remote?;
        return match editor.style {
            Style::Goto => {
                let authority = format!("ssh-remote+{}", authority(remote));
                if editor.app {
                    // A folder in a window of its own; a file with a place
                    // in it, or it would open as a folder.
                    let after = match line {
                        _ if target.folder => "?windowId=_blank".to_owned(),
                        Some(line) => format!(":{line}:1"),
                        None => ":1:1".to_owned(),
                    };
                    own(&[opener, &format!("{scheme}://vscode-remote/{authority}{}{after}", escaped(path))])
                } else if let Some(line) = line {
                    with_base(&["--remote", &authority, "--goto", &format!("{path}:{line}")])
                } else {
                    with_base(&["--remote", &authority, path])
                }
            }
            _ => {
                let port = remote.port.map(|port| format!(":{port}")).unwrap_or_default();
                if editor.app {
                    own(&[opener, &format!("zed://ssh/{}{port}{}", remote.destination, escaped(path))])
                } else {
                    with_base(&[&format!("ssh://{}{port}{}", remote.destination, escaped(path))])
                }
            }
        };
    }
    let line_word = line.map(|l| l.to_string()).unwrap_or_default();
    match (editor.style, line) {
        (Style::Folder, _) if target.folder => own(&[program, path]),
        (Style::Folder, _) if cfg!(target_os = "macos") => own(&[program, "-R", path]),
        (Style::Folder, _) => own(&[program, Path::new(path).parent()?.to_str()?]),
        (Style::System, _) if target.folder => None,
        (Style::System, _) => own(&[program, path]),
        (Style::Line, Some(_)) if editor.app => {
            let mut words = vec![opener, "-na", program, "--args"];
            words.extend(target.root.as_deref());
            words.extend(["--line", &line_word, path]);
            own(&words)
        }
        (_, _) if editor.app => own(&[opener, "-a", program, path]),
        // A folder in a window of its own, or VS Code may put it in the
        // last one in place of what that held.
        (Style::Goto, _) if target.folder => with_base(&["--new-window", path]),
        // VS Code reads every number after a colon as a place, in the
        // file's own name too: such a file opens at its top.
        (Style::Goto, Some(_)) if path.split(':').skip(1).any(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())) => with_base(&[path]),
        (Style::Goto, Some(line)) => with_base(&["--goto", &format!("{path}:{line}")]),
        (Style::Colon, Some(line)) => with_base(&[&format!("{path}:{line}")]),
        (Style::Line, Some(_)) => {
            let mut words: Vec<&str> = target.root.iter().map(String::as_str).collect();
            words.extend(["--line", &line_word, path]);
            with_base(&words)
        }
        (Style::Xcode, Some(_)) => with_base(&["--line", &line_word, path]),
        (_, None) => with_base(&[path]),
    }
}

/// How Remote-SSH names a host: as the Bridge has it, or where a port or
/// a "+" would be misread, the JSON of it in hex.
fn authority(remote: &Remote) -> String {
    if remote.port.is_none() && !remote.destination.contains('+') {
        return remote.destination.clone();
    }
    let (user, host) = remote.destination.split_once('@').map_or((None, remote.destination.as_str()), |(u, h)| (Some(u), h));
    let mut json = format!(r#"{{"hostName":{}"#, crate::json::quoted(host));
    if let Some(user) = user {
        json += &format!(r#","user":{}"#, crate::json::quoted(user));
    }
    if let Some(port) = remote.port {
        json += &format!(r#","port":{port}"#);
    }
    json.push('}');
    json.bytes().map(|b| format!("{b:02x}")).collect()
}

/// A path in an address: each byte that is not plain, escaped.
fn escaped(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}

/// Starts the words: their program, without input or output, and waits for
/// it off the window's thread. Why it could not start.
pub fn start(words: &[String]) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let (program, args) = words.split_first().ok_or("Nothing to open it with.")?;
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let _ = std::thread::Builder::new().name("editor".into()).spawn(move || child.wait());
    Ok(())
}

/// The id kept for the favourite, by its place in the list.
pub fn place(id: &str) -> Option<usize> {
    KINDS.iter().position(|k| k.id == id)
}

pub fn id_at(place: usize) -> Option<&'static str> {
    KINDS.get(place).map(|k| k.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(id: &str, program: &str, app: bool) -> Editor {
        let kind = KINDS.iter().find(|k| k.id == id).unwrap();
        editor(kind, program.into(), app)
    }

    #[test]
    fn each_editor_is_told_the_line_its_own_way_and_never_through_a_shell() {
        let file = Target { path: "/w/orbit/src/main.rs".into(), line: Some(42), folder: false, root: Some("/w/orbit".into()) };
        let folder = Target { path: "/w/orbit".into(), line: None, folder: true, root: Some("/w/orbit".into()) };
        let w = |e: &Editor, t: &Target| words(e, t, None, "/usr/bin/open").unwrap().join(" ");
        assert_eq!(w(&of("cursor", "/A/cursor", false), &file), "/A/cursor --classic --goto /w/orbit/src/main.rs:42");
        assert_eq!(w(&of("vscode", "/A/code", false), &folder), "/A/code --new-window /w/orbit");
        assert_eq!(w(&of("zed", "/A/cli", false), &file), "/A/cli /w/orbit/src/main.rs:42");
        assert_eq!(w(&of("idea", "/Applications/IntelliJ IDEA.app", true), &file), "/usr/bin/open -na /Applications/IntelliJ IDEA.app --args /w/orbit --line 42 /w/orbit/src/main.rs");
        assert_eq!(w(&of("idea", "/T/idea", false), &file), "/T/idea /w/orbit --line 42 /w/orbit/src/main.rs");
        assert_eq!(w(&of("xcode", "/usr/bin/xed", false), &file), "/usr/bin/xed --line 42 /w/orbit/src/main.rs");
        assert_eq!(w(&of("vscode", "/Applications/Visual Studio Code.app", true), &folder), "/usr/bin/open -a /Applications/Visual Studio Code.app /w/orbit");
        assert!(words(&of("system", "/usr/bin/open", false), &folder, None, "/usr/bin/open").is_none());
        // A name with spaces and quotes stays one word; one VS Code would
        // read a place in opens at its top.
        let odd = Target { path: "/w/a b/\"x\";rm".into(), line: None, folder: false, root: None };
        assert_eq!(words(&of("cursor", "/A/cursor", false), &odd, None, "").unwrap(), ["/A/cursor", "--classic", "/w/a b/\"x\";rm"]);
        let numbered = Target { path: "/w/orbit/run:12".into(), line: Some(3), folder: false, root: None };
        assert_eq!(w(&of("vscode", "/A/code", false), &numbered), "/A/code /w/orbit/run:12");
        assert!(versioned("IntelliJ IDEA 2024.3.app", "IntelliJ IDEA.app"));
        assert!(!versioned("Visual Studio Code - Insiders.app", "Visual Studio Code.app"));
    }

    /// A place is told whole or not at all: never as an option, as a path
    /// from where the editor stands, or on more lines than one; and in an
    /// address nothing of it ends its path.
    #[test]
    fn a_place_that_is_no_whole_path_opens_in_no_editor() {
        let studio = Remote { destination: "b@studio".into(), port: None };
        let all = [("cursor", "/A/cursor", false), ("vscode", "/A/code", false), ("vscode", "/Applications/Visual Studio Code.app", true), ("zed", "/A/cli", false), ("zed", "/Applications/Zed.app", true), ("idea", "/T/idea", false), ("xcode", "/usr/bin/xed", false), ("sublime", "/A/subl", false), ("files", "/usr/bin/open", false), ("system", "/usr/bin/open", false)];
        let opens = |path: &str, root: Option<&str>| {
            let mut opens = 0;
            for (id, program, app) in all {
                for (line, folder) in [(None, true), (None, false), (Some(7), false)] {
                    let target = Target { path: path.into(), line, folder, root: root.map(str::to_owned) };
                    opens += [None, Some(&studio)].into_iter().filter(|remote| words(&of(id, program, app), &target, *remote, "/usr/bin/open").is_some()).count();
                }
            }
            opens
        };
        assert!(opens("/w/orbit", Some("/w")) > 30);
        for place in ["--install-extension=/tmp/x.vsix", "-n", "", "orbit/src", "../../etc/hosts", "~/orbit", ".evil.example/w", "/w/a\n--wait", "/w/a\r", "/w/a\0b"] {
            assert_eq!((opens(place, None), opens("/w/orbit", Some(place))), (0, 0), "{place:?}");
        }
        let odd = Target { path: "/w/50% #1?windowId=x&y".into(), line: Some(7), folder: false, root: None };
        let w = |id: &str, app: bool| words(&of(id, "/A/it", app), &odd, Some(&studio), "/usr/bin/open").unwrap().pop().unwrap();
        assert_eq!(w("vscode", true), "vscode://vscode-remote/ssh-remote+b@studio/w/50%25%20%231%3FwindowId%3Dx%26y:7:1");
        assert_eq!(w("zed", true), "zed://ssh/b@studio/w/50%25%20%231%3FwindowId%3Dx%26y");
        assert_eq!(w("zed", false), "ssh://b@studio/w/50%25%20%231%3FwindowId%3Dx%26y");
        // One word of its own needs no escaping.
        assert_eq!(w("vscode", false), "/w/50% #1?windowId=x&y:7");
    }

    #[test]
    fn another_computer_opens_over_ssh_by_the_bridges_address() {
        let file = Target { path: "/home/b/orbit/a b.rs".into(), line: Some(7), folder: false, root: None };
        let plain = Remote { destination: "b@studio".into(), port: None };
        let w = |e: &Editor, r: &Remote| words(e, &file, Some(r), "/usr/bin/open").map(|w| w.join(" "));
        assert_eq!(w(&of("vscode", "/A/code", false), &plain).as_deref(), Some("/A/code --remote ssh-remote+b@studio --goto /home/b/orbit/a b.rs:7"));
        assert_eq!(w(&of("cursor", "/Applications/Cursor.app", true), &plain).as_deref(), Some("/usr/bin/open cursor://vscode-remote/ssh-remote+b@studio/home/b/orbit/a%20b.rs:7:1"));
        let ported = Remote { destination: "b@studio".into(), port: Some(2222) };
        let hex = authority(&ported);
        let json: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        assert_eq!(String::from_utf8(json).unwrap(), r#"{"hostName":"studio","user":"b","port":2222}"#);
        assert_eq!(w(&of("zed", "/A/cli", false), &ported).as_deref(), Some("/A/cli ssh://b@studio:2222/home/b/orbit/a%20b.rs"));
        assert_eq!(w(&of("sublime", "/A/subl", false), &plain), None);
    }
}
