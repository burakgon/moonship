//! The primary menu, opened from the button Moonship draws for it at the
//! strip's start, and the keys the menus show.
//! The App describes its commands once, in the shape of a macOS menu bar.
//! Here they take the places and the keys a GNOME or KDE terminal gives
//! them. Every item is one of the App's own commands.
use super::*;
use modifiers::{COMMAND, CONTROL, OPTION, SHIFT};

const GTK_POPOVER_MENU_SLIDING: u32 = 0;
const GTK_POPOVER_MENU_NESTED: u32 = 1;
const GTK_ALIGN_START: i32 = 1;
const GTK_LICENSE_AGPL_3_0_ONLY: i32 = 14;

library!(c"libgtk-4.so.1",
    gtk_about_dialog_new() -> Ptr;
    gtk_about_dialog_set_program_name(dialog:Ptr,name:*const c_char);
    gtk_about_dialog_set_version(dialog:Ptr,version:*const c_char);
    gtk_about_dialog_set_comments(dialog:Ptr,comments:*const c_char);
    gtk_about_dialog_set_website(dialog:Ptr,website:*const c_char);
    gtk_about_dialog_set_license_type(dialog:Ptr,license:i32);
    gtk_window_set_transient_for(win:Ptr,parent:Ptr);
    gtk_window_set_modal(win:Ptr,modal:i32);
    gtk_window_set_destroy_with_parent(win:Ptr,setting:i32);
    gtk_file_dialog_new() -> Ptr;
    gtk_file_dialog_set_title(dialog:Ptr,title:*const c_char);
    gtk_file_dialog_set_accept_label(dialog:Ptr,label:*const c_char);
    gtk_file_dialog_select_folder(dialog:Ptr,parent:Ptr,cancellable:Ptr,callback:*const (),data:Ptr);
    gtk_file_dialog_select_folder_finish(dialog:Ptr,result:Ptr,error:*mut Ptr) -> Ptr;
    gtk_file_dialog_open_multiple(dialog:Ptr,parent:Ptr,cancellable:Ptr,callback:*const (),data:Ptr);
    gtk_file_dialog_open_multiple_finish(dialog:Ptr,result:Ptr,error:*mut Ptr) -> Ptr;
    gtk_file_dialog_set_initial_name(dialog:Ptr,name:*const c_char);
    gtk_file_dialog_save(dialog:Ptr,parent:Ptr,cancellable:Ptr,callback:*const (),data:Ptr);
    gtk_file_dialog_save_finish(dialog:Ptr,result:Ptr,error:*mut Ptr) -> Ptr;
    g_list_model_get_n_items(list:Ptr) -> u32;
    g_list_model_get_item(list:Ptr,position:u32) -> Ptr;
    g_file_get_path(file:Ptr) -> *mut c_char;
);

const ACT_COPY: usize = 1;
const ACT_PASTE: usize = 2;
const ACT_FULLSCREEN: usize = 3;
const ACT_MINIMIZE: usize = 4;
const ACT_ZOOM: usize = 5;
const ACT_FRONT: usize = 6;
const ACT_ABOUT: usize = 7;

/// The keys of F6 and F11 as AppKit names them, beside the arrows the App's
/// menus use.
pub(super) const F6: &str = "\u{f709}";
pub(super) const F11: &str = "\u{f70e}";

const FULL_SCREEN: &str = "Enter Full Screen";

/// Commands opened most often stay on the first page.
const HEAD: &[&[&str]] = &[&["New Work…", "New Work without a Project…", "New Tab without a Project…", "New Tab", "Split Right", "Split Down"], &["Search…", "Command Palette…", "Open Folder…"]];

/// The pages the first one leads to, each a group of related commands.
const PAGES: &[(&str, &[&[&str]])] = &[
    (
        "Workspace",
        &[
            &["New Tab…", "Rename Tab…", "Copy Terminal Number", "Close Tab", "Reopen Closed Tab", "Close Window"],
            &["Run Action", "Run Another Action…", "Stop Action", "Hand Failure to the Agent", "Edit Actions…"],
            &["Open in Editor", "Open In…", "Open in New Window", "Open in Main Window", "New File…", "New Folder…"],
            &["Mark as Done", "Mark as Unread", "Snooze…", "Put to Sleep", "Put Quiet Agents to Sleep", "Archive", "Mute Notifications"],
            &["Add Repository…", "Projects…", "Clean Up Workspaces…", "Archived Workspaces…"],
        ],
    ),
    (
        "Agent",
        &[
            &["Resume a Conversation…", "Fork from the Last Answer", "Ask on the Side", "Continue with Another Agent…"],
            &["About This Conversation", "Previous Message", "Next Message"],
            &["Choose Model…", "Less Effort", "More Effort", "Choose Access…", "Next Access"],
            &["Status", "Context", "MCP Servers", "Instructions", "Allowed Commands", "Sub-agents", "To-dos", "Review…"],
            &["Set Up Your Agents…"],
        ],
    ),
    (
        "Edit",
        &[
            &["Copy", "Paste", "Select All", "Copy Mode"],
            &["Find…", "Find Next", "Find Previous", "Use Selection for Find", "Find and Replace…"],
            &["Add to Chat", "Add Window to Chat…", "Start Talking", "Read Aloud"],
            &["Who Changed This Line"],
            &["Clear Scrollback"],
        ],
    ),
    (
        "View",
        &[
            &["Hide Sidebar", "Toggle Right Panel", "Changes", "Simulators and Emulators", "Pull Request", "Switch Between Chat and Terminal"],
            &["Bigger", "Smaller", "Actual Size"],
            &["Scroll to Top", "Page Up", "Page Down", "Scroll to Bottom"],
            &["Word Wrap", "Show Hidden Files", "Collapse All Folders"],
            &[FULL_SCREEN],
        ],
    ),
    (
        "Go",
        &[
            &["Next Waiting Agent", "Main Window", "Notifications", "Notification Settings…"],
            &["Back", "Forward", "Recent Conversations…", "Next Tab", "Previous Tab"],
            &["Next Part of the Window", "Previous Part of the Window"],
            &["Pull Requests…", "Scheduled Tasks", "New Scheduled Task…"],
            &["Go to Line…", "Go to Heading, Definition or Message…", "Next Change", "Previous Change", "Add Note…"],
        ],
    ),
    (
        "Panes",
        &[
            &["Next Pane", "Previous Pane"],
            &["Pane on the Left", "Pane on the Right", "Pane Above", "Pane Below", "Zoom Pane"],
            &["Move Divider Left", "Move Divider Right", "Move Divider Up", "Move Divider Down", "Balance Split"],
        ],
    ),
    (
        "Browser",
        &[
            &["Browser", "Mark Up Browser Screenshot…"],
            &["New Browser Page", "New Private Browser Page", "Open Development Server…"],
            &["Switch Browser Profile…", "Browser Profiles…", "Import Cookies…", "Switch Page Between Light and Dark"],
        ],
    ),
];

/// What a GNOME primary menu ends with.
const FOOT: &[&[&str]] = &[
    &["Computers and Phones…", "Agents…", "Settings…", "Keyboard Shortcuts…", "Check for Updates…"],
    &["Moonship Help", "Welcome…", "What’s New…", "About Moonship"],
    &["Quit Moonship"],
];

/// What the layout and the App's menus do not have in common: commands
/// with no place of their own, and places whose command is gone or goes by
/// another name. The App's tests ask.
pub fn misplaced(menus: &[Menu]) -> Vec<String> {
    let titles = |menu: &Menu| -> Vec<&'static str> {
        let shown = menu.items.iter().filter_map(|item| match *item {
            MenuItem::Command(title, ..) => is_linux_command(title, true).then_some(title),
            MenuItem::Action(title, action, ..) => match action_spec(action.to_bytes())?.0 {
                ACT_MINIMIZE | ACT_ZOOM | ACT_FRONT => None,
                _ => Some(title),
            },
            _ => None,
        });
        shown.collect()
    };
    let known: Vec<&str> = menus.iter().flat_map(titles).collect();
    let placed: Vec<&str> = HEAD.iter().chain(PAGES.iter().flat_map(|(_, sections)| sections.iter())).chain(FOOT).flat_map(|section| section.iter().copied()).collect();
    let homeless = known.iter().filter(|title| !placed.contains(title)).map(|title| format!("{title} has no place"));
    let gone = placed.iter().filter(|title| !known.contains(title)).map(|title| format!("{title} is no command"));
    homeless.chain(gone).collect()
}

fn action_spec(action: &[u8]) -> Option<(usize, &'static str)> {
    Some(match action {
        b"copy:" => (ACT_COPY, "act-copy"),
        b"paste:" => (ACT_PASTE, "act-paste"),
        b"toggleFullScreen:" => (ACT_FULLSCREEN, "act-fullscreen"),
        b"performMiniaturize:" => (ACT_MINIMIZE, "act-minimize"),
        b"performZoom:" => (ACT_ZOOM, "act-zoom"),
        b"arrangeInFront:" => (ACT_FRONT, "act-front"),
        b"orderFrontStandardAboutPanel:" => (ACT_ABOUT, "act-about"),
        _ => return None,
    })
}

fn action_name(id: usize) -> &'static str {
    match id {
        ACT_COPY => "act-copy",
        ACT_PASTE => "act-paste",
        ACT_FULLSCREEN => "act-fullscreen",
        ACT_MINIMIZE => "act-minimize",
        ACT_ZOOM => "act-zoom",
        ACT_FRONT => "act-front",
        _ => "act-about",
    }
}

fn action_bytes(id: usize) -> Option<&'static [u8]> {
    Some(match id {
        ACT_COPY => b"copy:",
        ACT_PASTE => b"paste:",
        ACT_FULLSCREEN => b"toggleFullScreen:",
        ACT_MINIMIZE => b"performMiniaturize:",
        ACT_ZOOM => b"performZoom:",
        ACT_FRONT => b"arrangeInFront:",
        ACT_ABOUT => b"orderFrontStandardAboutPanel:",
        _ => return None,
    })
}

pub(super) fn is_linux_action(action: &[u8]) -> bool {
    action_spec(action).is_some()
}

/// Omit macOS-only items and unavailable browser commands from the visible GTK
/// menu so Linux never advertises settings or actions it does not implement.
pub(super) fn is_linux_command(title: &str, browser: bool) -> bool {
    if title == "Secure Keyboard Entry" {
        return false;
    }
    browser || !title.contains("Browser") && title != "Import Cookies…"
}

pub(super) fn execute_action(action: &[u8]) -> bool {
    let s = state();
    match action {
        b"copy:" => emit(Event::Copy),
        b"paste:" => here().read_paste(),
        b"toggleFullScreen:" => {
            let full = if HIDDEN.get() {
                s.fullscreen.get()
            } else {
                unsafe { gtk_window_is_fullscreen(s.native) != 0 }
            };
            if full {
                here().exit_full_screen();
            } else {
                here().enter_full_screen();
            }
        }
        b"performMiniaturize:" => unsafe { gtk_window_minimize(s.native) },
        b"performZoom:" => unsafe {
            if gtk_window_is_maximized(s.native) != 0 {
                gtk_window_unmaximize(s.native);
            } else {
                gtk_window_maximize(s.native);
            }
        },
        b"arrangeInFront:" => here().bring_forward(),
        b"orderFrontStandardAboutPanel:" => about(&s),
        _ => return false,
    }
    true
}

/// GTK's own About window, over the App's.
fn about(s: &State) {
    if HIDDEN.get() {
        return;
    }
    // SAFETY: GTK owns the dialog and destroys it when it closes, or with the window.
    unsafe {
        let dialog = gtk_about_dialog_new();
        gtk_about_dialog_set_program_name(dialog, c"Moonship".as_ptr());
        gtk_about_dialog_set_version(dialog, name(env!("CARGO_PKG_VERSION")).as_ptr());
        gtk_about_dialog_set_comments(
            dialog,
            c"A home for terminals and the coding agents that run in them.".as_ptr(),
        );
        gtk_about_dialog_set_website(dialog, name(env!("CARGO_PKG_REPOSITORY")).as_ptr());
        gtk_about_dialog_set_license_type(dialog, GTK_LICENSE_AGPL_3_0_ONLY);
        gtk_window_set_title(dialog, c"About Moonship".as_ptr());
        gtk_window_set_transient_for(dialog, s.native);
        gtk_window_set_modal(dialog, 1);
        gtk_window_set_destroy_with_parent(dialog, 1);
        gtk_window_present(dialog);
    }
}

fn escape_label(title: &str) -> String {
    title.replace('_', "__")
}

fn command_action_name(tag: isize) -> String {
    if tag < 0 {
        format!("cmd-n{}", tag.unsigned_abs())
    } else {
        format!("cmd-{tag}")
    }
}

fn gdk_key_name(key: &str) -> Option<&str> {
    match key {
        "" => None,
        "\t" | "\u{19}" => Some("Tab"),
        "\r" => Some("Return"),
        "\u{f700}" => Some("Up"),
        "\u{f701}" => Some("Down"),
        "\u{f702}" => Some("Left"),
        "\u{f703}" => Some("Right"),
        "\u{f729}" => Some("Home"),
        "\u{f72b}" => Some("End"),
        "\u{f72c}" => Some("Page_Up"),
        "\u{f72d}" => Some("Page_Down"),
        F6 => Some("F6"),
        F11 => Some("F11"),
        "," => Some("comma"),
        "." => Some("period"),
        "/" => Some("slash"),
        "+" => Some("plus"),
        "=" => Some("equal"),
        "-" => Some("minus"),
        "[" => Some("bracketleft"),
        "]" => Some("bracketright"),
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => Some(s),
        _ => None,
    }
}

/// The key Linux gives a command, from the one its macOS menu item names:
/// the key as the App's menus spell it and the modifiers held with it.
/// Command becomes Ctrl+Shift, as in every Linux terminal, where Ctrl alone
/// belongs to the program. No key uses Super, which GNOME and KDE keep for
/// themselves, and none is Ctrl+Shift+Alt with an arrow, which GNOME takes
/// to move the window to another workspace. `input` matches these very keys.
pub(super) fn linux_accel(key: &str, flags: usize, browser: bool) -> Option<(&str, usize)> {
    const CS: usize = CONTROL | SHIFT;
    const COMMAND_SHIFT: usize = COMMAND | SHIFT;
    const COMMAND_OPTION: usize = COMMAND | OPTION;
    const CONTROL_COMMAND: usize = CONTROL | COMMAND;
    let held = flags & (CONTROL | OPTION | SHIFT | COMMAND);
    if held == 0 || gdk_key_name(key).is_none() {
        return None;
    }
    let arrow = matches!(key, "\u{f700}" | "\u{f701}" | "\u{f702}" | "\u{f703}");
    Some(match (key, held) {
        // Ptyxis opens its overview of tabs with it. Ctrl+Shift+P is the palette.
        ("p", COMMAND) => ("o", CS),
        // Keep the terminal switcher's established key. Open a project file
        // by location, even when no browser is installed.
        ("o", COMMAND) => ("l", CS),
        // A terminal in the home folder: Ctrl+Shift+N is New Work's here,
        // and Ctrl+Shift+Alt+N New Tab…'s. New work without a project takes
        // W, as Find and Replace has H.
        ("n", COMMAND_SHIFT) => ("n", CONTROL | OPTION),
        ("n", COMMAND_OPTION) => ("w", CS | OPTION),
        // The desktop has its own key to minimize a window.
        ("m", COMMAND) => return None,
        // The size of the text, as GNOME Terminal, Konsole and Ghostty change it.
        ("+" | "-" | "0" | "=", COMMAND) => (key, CONTROL),
        // WezTerm's key for its copy mode, GNOME Terminal's to find backward.
        ("c", COMMAND_SHIFT) => ("x", CS),
        ("g", COMMAND_SHIFT) => ("h", CS),
        ("d", COMMAND_SHIFT) => ("d", CS | OPTION),
        // Ctrl+Shift+F is Find, so what a person gives this key takes Alt
        // with it.
        ("f", COMMAND_SHIFT) => ("f", CS | OPTION),
        // Find and Replace takes H, replace's key in GNOME's editors and VS
        // Code; Ctrl+Shift+H is Find Previous, so with Alt, as above.
        ("f", COMMAND_OPTION) => ("h", CS | OPTION),
        // Ghostty zooms a split with Ctrl+Shift+Enter.
        ("p" | "\r", COMMAND_SHIFT) => (key, CS),
        ("b" | "m", COMMAND_SHIFT) if browser => (key, CS),
        // The browser has Ctrl+Shift+B, so the Sidebar takes the next one.
        ("b", COMMAND) => ("b", CS | OPTION),
        ("b", COMMAND_OPTION) => return None,
        ("f", CONTROL_COMMAND) => (F11, 0),
        // The list of models, beside the key of the browser's screenshot.
        ("m", CONTROL_COMMAND) => (key, CS | OPTION),
        // A level of effort less and more: Ctrl+Shift and a comma is Settings.
        ("," | ".", CS) => (key, CONTROL | OPTION),
        (".", COMMAND_SHIFT) => (key, CS),
        // The card that starts an agent: Ctrl+Shift+T is a plain new tab,
        // and with Alt it changes a conversation's form.
        ("t", CONTROL_COMMAND) => ("n", CS | OPTION),
        // A project's actions by their keys: Ctrl+Alt and a digit, which
        // GNOME and KDE leave to the window.
        ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9", CONTROL_COMMAND) => (key, CONTROL | OPTION),
        // A row of the list marked Done, snoozed or archived, and the
        // notifications: with Alt, as Ctrl+Shift and a letter is a
        // terminal's own.
        ("s" | "i", COMMAND_SHIFT) => (key, CS | OPTION),
        ("s", CONTROL_COMMAND) => ("z", CS | OPTION),
        ("a", CONTROL_COMMAND) => ("a", CS | OPTION),
        // Konsole goes from pane to pane with Ctrl+Shift and an arrow.
        (_, COMMAND_OPTION) if arrow => (key, CS),
        (_, CONTROL_COMMAND) if arrow => (key, OPTION | SHIFT),
        (_, COMMAND) => (key, CS),
        (_, COMMAND_OPTION) => (key, CS | OPTION),
        (_, held) if held & COMMAND == 0 => (key, held),
        _ => return None,
    })
}

/// The accelerator a GTK menu item shows, in GTK's own syntax.
fn gtk_accel(key: &str, flags: usize, browser: bool) -> String {
    let Some((key, held)) = linux_accel(key, flags, browser) else {
        return String::new();
    };
    let mut out = String::new();
    for (flag, word) in [(CONTROL, "<Control>"), (SHIFT, "<Shift>"), (OPTION, "<Alt>")] {
        if held & flag != 0 {
            out.push_str(word);
        }
    }
    out.push_str(gdk_key_name(key).unwrap_or_default());
    out
}

fn key_label(key: &str, flags: usize, browser: bool) -> String {
    let Some((key, held)) = linux_accel(key, flags, browser) else {
        return String::new();
    };
    let mut out = String::new();
    for (flag, word) in [(CONTROL, "Ctrl+"), (OPTION, "Alt+"), (SHIFT, "Shift+")] {
        if held & flag != 0 {
            out.push_str(word);
        }
    }
    let name = match key {
        "\t" | "\u{19}" => "Tab",
        "\r" => "Enter",
        "\u{f700}" => "Up",
        "\u{f701}" => "Down",
        "\u{f702}" => "Left",
        "\u{f703}" => "Right",
        "\u{f729}" => "Home",
        "\u{f72b}" => "End",
        "\u{f72c}" => "PgUp",
        "\u{f72d}" => "PgDn",
        F6 => "F6",
        F11 => "F11",
        key => key,
    };
    if name.len() == 1 {
        out.push_str(&name.to_ascii_uppercase());
    } else {
        out.push_str(name);
    }
    out
}

/// Use the very same keys in the command palette as the GTK menu.
pub fn shortcut_label(key: &str, flags: usize) -> String {
    key_label(key, flags, super::browser::available())
}

/// The key and the modifiers Linux gives a command whose macOS menu item
/// names these: none where it has none, or GTK cannot name the key.
pub fn linux_keys(key: &str, flags: usize) -> Option<(String, usize)> {
    linux_accel(key, flags, super::browser::available()).map(|(key, held)| (key.to_owned(), held))
}

/// What a command is called here, unless the App gave it another title.
fn linux_label(title: &str, shown: &str, full: bool) -> String {
    if shown != title {
        return shown.into();
    }
    match title {
        FULL_SCREEN if full => "Leave Fullscreen",
        FULL_SCREEN => "Fullscreen",
        "Quit Moonship" => "Quit",
        "Moonship Help" => "Help",
        "Bigger" => "Zoom In",
        "Smaller" => "Zoom Out",
        "Actual Size" => "Reset Zoom",
        title => title,
    }
    .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Command(isize),
    Action(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    label: String,
    target: Target,
    accel: String,
    checked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Item(Entry),
    Page(String, Vec<Vec<Entry>>),
}

/// What the App's menus show now, besides their layout.
struct Shown<'a> {
    titles: &'a HashMap<isize, String>,
    checked: &'a HashSet<isize>,
    hidden: &'a HashSet<isize>,
    full: bool,
    browser: bool,
}

/// The primary menu's sections, from the App's menus. A command the layout
/// does not name keeps a place: on the page its own menu maps to.
fn plan(menus: &[(&'static str, &'static [MenuItem])], shown: &Shown) -> Vec<Vec<Node>> {
    let mut found: Vec<(&str, &str, Entry)> = Vec::new();
    for &(menu, items) in menus {
        for item in items {
            let (title, target, key, flags, label, checked) = match *item {
                MenuItem::Command(_, tag, ..) if shown.hidden.contains(&tag) => continue,
                MenuItem::Command(title, tag, key, flags) if is_linux_command(title, shown.browser) => (
                    title,
                    Target::Command(tag),
                    key,
                    flags,
                    shown.titles.get(&tag).map_or(title, String::as_str),
                    shown.checked.contains(&tag),
                ),
                MenuItem::Action(title, action, key, flags) => match action_spec(action.to_bytes()) {
                    // The title bar and the desktop's own keys do these.
                    Some((ACT_MINIMIZE | ACT_ZOOM | ACT_FRONT, _)) | None => continue,
                    Some((id, _)) => (title, Target::Action(id), key, flags, title, false),
                },
                _ => continue,
            };
            if found.iter().all(|(_, known, _)| *known != title) {
                let entry = Entry {
                    label: linux_label(title, label, shown.full),
                    target,
                    accel: gtk_accel(key, flags, shown.browser),
                    checked,
                };
                found.push((menu, title, entry));
            }
        }
    }
    let mut take = |titles: &[&str]| -> Vec<Entry> {
        titles
            .iter()
            .filter_map(|title| {
                let at = found.iter().position(|(_, known, _)| known == title)?;
                Some(found.remove(at).2)
            })
            .collect()
    };
    let head: Vec<Vec<Entry>> = HEAD.iter().map(|section| take(section)).collect();
    let mut pages: Vec<(String, Vec<Vec<Entry>>)> = PAGES
        .iter()
        .map(|(title, sections)| ((*title).to_owned(), sections.iter().map(|section| take(section)).collect()))
        .collect();
    let mut foot: Vec<Vec<Entry>> = FOOT.iter().map(|section| take(section)).collect();
    for (menu, _, entry) in found {
        let page = match menu {
            "Moonship" => {
                foot[0].push(entry);
                continue;
            }
            "Help" => {
                foot[1].push(entry);
                continue;
            }
            "File" => "Workspace",
            "Window" => "Panes",
            menu => menu,
        };
        let at = pages.iter().position(|(title, _)| title == page).unwrap_or_else(|| {
            pages.push((page.to_owned(), Vec::new()));
            pages.len() - 1
        });
        let known = PAGES.iter().find(|(title, _)| *title == page).map_or(0, |(_, known)| known.len());
        let sections = &mut pages[at].1;
        if sections.len() <= known {
            sections.push(Vec::new());
        }
        sections.last_mut().unwrap().push(entry);
    }
    let pages: Vec<Node> = pages
        .into_iter()
        .map(|(title, sections)| (title, sections.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>()))
        .filter(|(_, sections)| !sections.is_empty())
        .map(|(title, sections)| Node::Page(title, sections))
        .collect();
    let mut sections: Vec<Vec<Node>> = Vec::new();
    sections.extend(head.into_iter().map(|s| s.into_iter().map(Node::Item).collect()));
    sections.push(pages);
    sections.extend(foot.into_iter().map(|s| s.into_iter().map(Node::Item).collect()));
    sections.retain(|section| !section.is_empty());
    sections
}

fn command_tag(s: &State, title: &str) -> Option<(isize, &'static str, usize)> {
    s.menus
        .borrow()
        .iter()
        .flat_map(|(_, items)| items.iter())
        .find_map(|item| match *item {
            MenuItem::Command(known, tag, key, flags) if known == title => Some((tag, key, flags)),
            _ => None,
        })
}

/// What the window's menus were made to call a command: none where they have
/// no item for it.
fn title_made(s: &State, tag: isize) -> Option<&'static str> {
    s.menus.borrow().iter().flat_map(|&(_, items)| items).find_map(|item| match *item {
        MenuItem::Command(title, t, ..) if t == tag => Some(title),
        _ => None,
    })
}

fn menu_visible(s: &State) -> bool {
    let main = s.main_popover.get();
    unsafe { !main.is_null() && gtk_widget_get_visible(main) != 0 }
}

/// What a menu's action carries: the window at hand, whose menu it is, and
/// below it the number of the command or of the action.
fn chosen(number: isize) -> Ptr {
    debug_assert!(i32::try_from(number).is_ok(), "{number} has no room beside its window");
    ((HERE.get() as usize) << 32 | number as u32 as usize) as Ptr
}

/// The window whose menu was used, unless it is closed by now, and the
/// number of what was chosen in it.
fn choice(chosen: Ptr) -> Option<(Here, isize)> {
    let here = Here::of((chosen as usize >> 32) as Ptr)?;
    Some((here, chosen as usize as u32 as i32 as isize))
}

/// Adds an item to a section of a menu, and its action to the group once.
unsafe fn append(section: Ptr, group: Ptr, added: &mut HashSet<String>, scope: &str, entry: &Entry) {
    // SAFETY: the caller owns the section and the group. Signal user_data
    // carries numbers only.
    unsafe {
        let (action_name, callback, data) = match entry.target {
            Target::Command(tag) => (command_action_name(tag), menu_command_activated as *const (), chosen(tag)),
            Target::Action(id) => (action_name(id).to_owned(), menu_action_activated as *const (), chosen(id as isize)),
        };
        if added.insert(action_name.clone()) {
            let cname = name(&action_name);
            let action = if entry.checked {
                g_simple_action_new_stateful(cname.as_ptr(), ptr::null_mut(), g_variant_new_boolean(1))
            } else {
                g_simple_action_new(cname.as_ptr(), ptr::null_mut())
            };
            g_signal_connect_data(action, c"activate".as_ptr(), callback, data, ptr::null_mut(), 0);
            g_action_map_add_action(group, action);
            g_object_unref(action);
        }
        let label = name(&escape_label(&entry.label));
        let detailed = name(&format!("{scope}.{action_name}"));
        let item = g_menu_item_new(label.as_ptr(), detailed.as_ptr());
        if !entry.accel.is_empty() {
            let accel = name(&entry.accel);
            g_menu_item_set_attribute_value(item, c"accel".as_ptr(), g_variant_new_string(accel.as_ptr()));
        }
        g_menu_append_item(section, item);
        g_object_unref(item);
    }
}

/// Makes the primary menu anew, where what it says has changed since: as it
/// opens, and not at each change. There are many more of those, and GTK keeps
/// for good what it makes of a menu's pages.
fn rebuild_gtk_menu(s: &State) {
    if !s.menu_dirty.replace(false) {
        return;
    }
    let menus = s.menus.borrow().clone();
    if menus.is_empty() {
        return;
    }
    let browser = s.browser_commands.get();
    let mut sections = plan(
        &menus,
        &Shown {
            titles: &s.titles.borrow(),
            checked: &s.checked.borrow(),
            hidden: &s.hidden.borrow(),
            full: s.fullscreen.get(),
            browser,
        },
    );

    if !s.update_command.get()
        && let Some((id, ..)) = command_tag(s, "Check for Updates…")
    {
        for section in &mut sections {
            section.retain(|node| !matches!(node, Node::Item(entry) if entry.target == Target::Command(id)));
        }
        sections.retain(|section| !section.is_empty());
    }

    // SAFETY: GTK/GIO objects are created and owned on the main thread.
    unsafe {
        let group = g_simple_action_group_new();
        let mut added = HashSet::new();
        let root = g_menu_new();
        for nodes in &sections {
            let section = g_menu_new();
            for node in nodes {
                match node {
                    Node::Item(entry) => append(section, group, &mut added, "win", entry),
                    Node::Page(title, groups) => {
                        let page = g_menu_new();
                        for entries in groups {
                            let part = g_menu_new();
                            for entry in entries {
                                append(part, group, &mut added, "win", entry);
                            }
                            g_menu_append_section(page, ptr::null(), part);
                            g_object_unref(part);
                        }
                        g_menu_append_submenu(section, name(&escape_label(title)).as_ptr(), page);
                        g_object_unref(page);
                    }
                }
            }
            g_menu_append_section(root, ptr::null(), section);
            g_object_unref(section);
        }

        gtk_widget_insert_action_group(s.native, c"win".as_ptr(), group);
        let old_group = s.action_group.replace(group);
        if !old_group.is_null() {
            g_object_unref(old_group);
        }

        let main = s.main_popover.get();
        if main.is_null() {
            // It opens under the button Moonship draws for it, as its own
            // menus open under theirs: no arrow, its start at the button's.
            let pop = gtk_popover_menu_new_from_model_full(root, GTK_POPOVER_MENU_SLIDING);
            gtk_popover_set_has_arrow(pop, 0);
            gtk_widget_set_halign(pop, GTK_ALIGN_START);
            connect(pop, c"closed", main_popover_closed as *const ());
            gtk_widget_set_parent(pop, s.overlay);
            s.main_popover.set(pop);
        } else {
            gtk_popover_menu_set_menu_model(main, root);
        }
        let old_model = s.menu_model.replace(root);
        if !old_model.is_null() {
            g_object_unref(old_model);
        }
    }
}

pub(super) fn sync_fullscreen() {
    if let Some(s) = current() {
        s.menu_dirty.set(true);
    }
}

/// Closes what menus the other windows have open: there is one at a time,
/// as a press that opens it closes the one before, and on Wayland none opens
/// while another window has one.
fn close_others() {
    for view in windows().into_iter().filter(|view| *view != here()) {
        view.at(|s| {
            for menu in [&s.popover, &s.main_popover].map(Cell::get) {
                if !menu.is_null() {
                    unsafe { gtk_popover_popdown(menu) };
                }
            }
        });
    }
}

pub(super) fn open_main_menu() {
    let Some(s) = current() else { return };
    let open = menu_visible(&s);
    if !open {
        rebuild_gtk_menu(&s);
    }
    let pop = s.main_popover.get();
    if s.menu_model.get().is_null() || pop.is_null() {
        return;
    }
    unsafe {
        if open {
            gtk_popover_popdown(pop);
        } else {
            close_others();
            gtk_popover_set_pointing_to(pop, &s.menu_at.get());
            gtk_popover_popup(pop);
        }
    }
}

pub(super) unsafe fn uninstall(s: &State) {
    unsafe {
        let popup = s.popover.replace(ptr::null_mut());
        if !popup.is_null() {
            gtk_widget_unparent(popup);
        }
        let main = s.main_popover.replace(ptr::null_mut());
        if !main.is_null() {
            gtk_widget_unparent(main);
        }
        let model = s.menu_model.replace(ptr::null_mut());
        if !model.is_null() {
            g_object_unref(model);
        }
        let group = s.action_group.replace(ptr::null_mut());
        if !group.is_null() {
            g_object_unref(group);
        }
    }
}

extern "C" fn main_popover_closed(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    // GTK restores the popover's anchor after emitting closed. Move
    // focus on the next main-loop iteration so F10/Escape always
    // gives the keyboard back to the terminal.
    unsafe { g_idle_add_full(200, restore_focus, window, ptr::null_mut()); }
}

extern "C" fn restore_focus(window: Ptr) -> i32 {
    let Some(_here) = Here::of(window) else { return 0 };
    let s = state();
    if !menu_visible(&s) {
        unsafe { gtk_widget_grab_focus(s.area); }
    }
    0
}

extern "C" fn context_popover_closed(_: Ptr, window: Ptr) {
    let Some(_here) = Here::of(window) else { return };
    unsafe {
        gtk_widget_grab_focus(state().area);
    }
}

extern "C" fn menu_command_activated(_: Ptr, _: Ptr, chosen: Ptr) {
    let Some((_here, tag)) = choice(chosen) else { return };
    emit(Event::Command(tag));
}

extern "C" fn menu_action_activated(_: Ptr, _: Ptr, chosen: Ptr) {
    let Some((_here, id)) = choice(chosen) else { return };
    if let Some(bytes) = action_bytes(id as usize) {
        execute_action(bytes);
    }
}

impl View {
    /// Local Chromium tabs and the updater belong to the desktop installation.
    pub fn set_desktop_commands(self, local: bool, updater: bool) {
        let Some((_here, s)) = self.enter() else { return };
        let browser = local && super::browser::available();
        let browser_changed = s.browser_commands.replace(browser) != browser;
        if s.update_command.replace(updater) != updater || browser_changed {
            s.menu_dirty.set(true);
        }
    }
    /// Gives the window its menus. What it says of their items holds in the
    /// new ones too, as when a command gets other keys.
    pub fn set_menus(self, menus: &[Menu]) -> Result<(), String> {
        let Some((_here, s)) = self.enter() else { return closed() };
        s.menus.replace(menus.iter().map(|menu| (menu.title, menu.items)).collect());
        s.menu_dirty.set(true);
        Ok(())
    }
    pub fn menus(self) -> Result<String, String> {
        use std::fmt::Write;
        let Some((_here, s)) = self.enter() else { return closed() };
        let mut text = String::new();
        for &(group, items) in s.menus.borrow().iter() {
            let _ = writeln!(text, "menu {group}");
            for item in items {
                let (title, action, key, held, tag, visibility) = match *item {
                    MenuItem::Command(_, tag, key, held) => (
                        self.menu_title(tag).unwrap_or_default(),
                        "command:",
                        key,
                        held,
                        tag,
                        if s.hidden.borrow().contains(&tag) { "hidden\tnot-when-hidden" } else { "visible\tnot-when-hidden" },
                    ),
                    MenuItem::Hidden(tag, key, held) => {
                        (String::new(), "command:", key, held, tag, "hidden\twhen-hidden")
                    }
                    MenuItem::Action(title, action, key, held) => (
                        title.into(),
                        action.to_str().unwrap_or_default(),
                        key,
                        held,
                        0,
                        "visible\tnot-when-hidden",
                    ),
                    MenuItem::Separator => {
                        text.push_str("separator\n");
                        continue;
                    }
                    MenuItem::Services | MenuItem::Choice(..) | MenuItem::Chosen(..) | MenuItem::Heading(_) => continue,
                };
                let mut label = String::new();
                for c in key.chars() {
                    if c.is_control() || ('\u{f700}'..='\u{f7ff}').contains(&c) {
                        let _ = write!(label, "\\u{{{:x}}}", c as u32);
                    } else {
                        label.push(c);
                    }
                }
                let _ = writeln!(text, "item {title}\t{action}\t{label}\t{held:x}\t{tag}\t{visibility}");
            }
        }
        Ok(text)
    }
    pub fn serve(self, dock: &'static [MenuItem], _: bool) -> Result<(), String> {
        self.at(|s| s.dock.set(dock)).map_or_else(closed, Ok)
    }
    pub fn retitle(self, tag: isize, title: &str) -> Result<(), String> {
        let Some((_here, s)) = self.enter() else { return closed() };
        let made = title_made(&s, tag).ok_or("no such menu item")?;
        let known = s.titles.borrow_mut().insert(tag, title.into());
        if known.as_deref().unwrap_or(made) != title {
            s.menu_dirty.set(true);
        }
        Ok(())
    }
    pub fn menu_title(self, tag: isize) -> Option<String> {
        self.at(|s| {
            let made = title_made(s, tag)?;
            Some(s.titles.borrow().get(&tag).cloned().unwrap_or_else(|| made.into()))
        })?
    }
    /// Takes a command's item out of the menu, or puts it back in its place.
    /// Its keys go on giving the command.
    pub fn hide_item(self, tag: isize, hidden: bool) -> Result<(), String> {
        let Some((_here, s)) = self.enter() else { return closed() };
        title_made(&s, tag).ok_or("no such menu item")?;
        let changed = if hidden {
            s.hidden.borrow_mut().insert(tag)
        } else {
            s.hidden.borrow_mut().remove(&tag)
        };
        if changed {
            s.menu_dirty.set(true);
        }
        Ok(())
    }
    pub fn check(self, tag: isize, on: bool) -> Result<(), String> {
        let Some((_here, s)) = self.enter() else { return closed() };
        title_made(&s, tag).ok_or("no such menu item")?;
        let changed = if on {
            s.checked.borrow_mut().insert(tag)
        } else {
            s.checked.borrow_mut().remove(&tag)
        };
        if changed {
            s.menu_dirty.set(true);
        }
        Ok(())
    }
    pub fn checked(self, tag: isize) -> bool {
        self.at(|s| s.checked.borrow().contains(&tag)).unwrap_or_default()
    }
    pub fn pop_up_menu(self, items: Vec<MenuItem>) {
        let (x, y) = self.at(|s| s.pointer.get()).unwrap_or_default();
        self.pop_up_menu_at(items, x, y);
    }
    pub fn pop_up_menu_at(self, items: Vec<MenuItem>, x: f64, y: f64) {
        let Some((_here, s)) = self.enter() else { return };
        let scale = self.size().2;
        let mut sections: Vec<(Option<String>, Vec<Entry>)> = vec![(None, Vec::new())];
        for item in items {
            let checked = matches!(item, MenuItem::Chosen(..));
            let (title, target) = match item {
                MenuItem::Separator => {
                    sections.push((None, Vec::new()));
                    continue;
                }
                MenuItem::Heading(title) => {
                    sections.push((Some(title), Vec::new()));
                    continue;
                }
                MenuItem::Command(title, tag, ..) => (title, Target::Command(tag)),
                MenuItem::Choice(ref title, tag) | MenuItem::Chosen(ref title, tag) => (title.as_str(), Target::Command(tag)),
                MenuItem::Action(title, action, ..) => match action_spec(action.to_bytes()) {
                    Some((id, _)) => (title, Target::Action(id)),
                    None => continue,
                },
                MenuItem::Hidden(..) | MenuItem::Services => continue,
            };
            // GTK's rows dim no part of themselves: the line under the
            // title follows it.
            let joined = title.split_once(MENU_DETAIL).map(|(title, detail)| format!("{title} · {detail}"));
            let title = joined.as_deref().unwrap_or(title);
            let label = linux_label(title, title, s.fullscreen.get());
            // A row can target a different terminal from the one with
            // focus. Only show a shortcut if it invokes the same action.
            let accel = s.menus.borrow().iter().flat_map(|(_, items)| items.iter())
                .find_map(|item| match (item, target) {
                    (MenuItem::Command(_, tag, key, flags), Target::Command(id)) if *tag == id => Some((*key, *flags)),
                    (MenuItem::Action(_, action, key, flags), Target::Action(id))
                        if action_bytes(id) == Some(action.to_bytes()) => Some((*key, *flags)),
                    _ => None,
                })
                .map(|(key, flags)| gtk_accel(key, flags, s.browser_commands.get()))
                .unwrap_or_default();
            let entry = Entry {
                label,
                target,
                accel,
                checked,
            };
            sections.last_mut().unwrap().1.push(entry);
        }
        sections.retain(|(_, section)| !section.is_empty());
        // SAFETY: GTK owns the popover through its parent (`s.overlay`), and
        // the popover owns its "ctx" action group.
        unsafe {
            let old = s.popover.replace(ptr::null_mut());
            if !old.is_null() {
                gtk_widget_unparent(old);
            }
            if sections.is_empty() {
                return;
            }
            let group = g_simple_action_group_new();
            let menu = g_menu_new();
            let mut added = HashSet::new();
            for (title, entries) in &sections {
                let section = g_menu_new();
                for entry in entries {
                    append(section, group, &mut added, "ctx", entry);
                }
                let title = title.as_deref().map(|title| name(&escape_label(title)));
                g_menu_append_section(menu, title.as_ref().map_or(ptr::null(), |title| title.as_ptr()), section);
                g_object_unref(section);
            }
            let popup = gtk_popover_menu_new_from_model_full(menu, GTK_POPOVER_MENU_NESTED);
            g_object_unref(menu);
            gtk_widget_insert_action_group(popup, c"ctx".as_ptr(), group);
            g_object_unref(group);
            gtk_popover_set_has_arrow(popup, 0);
            gtk_widget_set_halign(popup, GTK_ALIGN_START);
            connect(popup, c"closed", context_popover_closed as *const ());
            gtk_widget_set_parent(popup, s.overlay);
            s.popover.set(popup);
            close_others();
            gtk_popover_set_pointing_to(popup, &[(x / scale) as i32, (y / scale) as i32, 1, 1]);
            gtk_popover_popup(popup);
        }
    }
}

/// The path of a file that a dialog gave, which is let go of.
///
/// # Safety
/// `file` is null, or a file owned here.
unsafe fn path_of(file: Ptr) -> Option<String> {
    if file.is_null() {
        return None;
    }
    // SAFETY: the file is owned here, and so is its path.
    unsafe {
        let path = g_file_get_path(file);
        g_object_unref(file);
        (!path.is_null()).then(|| {
            let text = CStr::from_ptr(path).to_string_lossy().into_owned();
            g_free(path.cast());
            text
        })
    }
}

/// Where the folder chosen in the desktop's own dialog is told.
extern "C" fn folder_chosen(dialog: Ptr, result: Ptr, window: Ptr) {
    // SAFETY: GTK calls this once with the dialog and the result of the
    // request it was passed to. The file is owned here.
    let path = unsafe { path_of(gtk_file_dialog_select_folder_finish(dialog, result, ptr::null_mut())) };
    let Some(_here) = Here::of(window) else { return };
    emit(Event::Folder(path));
}

/// Where the place chosen in the desktop's own dialog is told.
extern "C" fn place_chosen(dialog: Ptr, result: Ptr, window: Ptr) {
    // SAFETY: as in `folder_chosen`.
    let path = unsafe { path_of(gtk_file_dialog_save_finish(dialog, result, ptr::null_mut())) };
    let Some(_here) = Here::of(window) else { return };
    emit(Event::Place(path));
}

/// Where the files chosen in the desktop's own dialog are told.
extern "C" fn files_chosen(dialog: Ptr, result: Ptr, window: Ptr) {
    let mut paths = Vec::new();
    // SAFETY: GTK calls this once with the dialog and the result of the
    // request it was passed to. The list, its files and their paths are
    // owned here.
    unsafe {
        let list = gtk_file_dialog_open_multiple_finish(dialog, result, ptr::null_mut());
        if !list.is_null() {
            for i in 0..g_list_model_get_n_items(list) {
                let file = g_list_model_get_item(list, i);
                if file.is_null() {
                    continue;
                }
                let path = g_file_get_path(file);
                if !path.is_null() {
                    paths.push(CStr::from_ptr(path).to_string_lossy().into_owned());
                    g_free(path.cast());
                }
                g_object_unref(file);
            }
            g_object_unref(list);
        }
    }
    let Some(_here) = Here::of(window) else { return };
    emit(Event::Files(paths));
}

impl View {
    /// Asks for files of this computer in the desktop's own dialog, any
    /// number of them. [`Event::Files`] tells the answer. That dialog has
    /// files or folders, never both: a folder is dropped instead.
    pub fn choose_files(self, says: &str, choose: &str, _folders: bool) -> Result<(), String> {
        let Some((_here, s)) = self.enter() else { return closed() };
        // SAFETY: the dialog lives as long as its request, which holds it.
        unsafe {
            let dialog = gtk_file_dialog_new();
            gtk_file_dialog_set_title(dialog, name(says).as_ptr());
            gtk_file_dialog_set_accept_label(dialog, name(choose).as_ptr());
            gtk_file_dialog_open_multiple(dialog, s.native, ptr::null_mut(), files_chosen as *const (), Here::data());
            g_object_unref(dialog);
        }
        Ok(())
    }

    /// Asks where to keep a file called `file` in the desktop's own dialog,
    /// which asks by itself before another is written over. [`Event::Place`]
    /// tells the answer.
    pub fn choose_place(self, file: &str) -> Result<(), String> {
        let Some((_here, s)) = self.enter() else { return closed() };
        // SAFETY: the dialog lives as long as its request, which holds it.
        unsafe {
            let dialog = gtk_file_dialog_new();
            gtk_file_dialog_set_initial_name(dialog, name(file).as_ptr());
            gtk_file_dialog_save(dialog, s.native, ptr::null_mut(), place_chosen as *const (), Here::data());
            g_object_unref(dialog);
        }
        Ok(())
    }

    /// Asks for a folder of this computer in the desktop's own dialog.
    /// [`Event::Folder`] tells the answer.
    pub fn choose_folder(self, says: &str, choose: &str) -> Result<(), String> {
        let Some((_here, s)) = self.enter() else { return closed() };
        // SAFETY: the dialog lives as long as its request, which holds it.
        unsafe {
            let dialog = gtk_file_dialog_new();
            gtk_file_dialog_set_title(dialog, name(says).as_ptr());
            gtk_file_dialog_set_accept_label(dialog, name(choose).as_ptr());
            gtk_file_dialog_select_folder(dialog, s.native, ptr::null_mut(), folder_chosen as *const (), Here::data());
            g_object_unref(dialog);
        }
        Ok(())
    }
}

/// What the App offers from outside its windows: the first one has it.
fn dock() -> &'static [MenuItem] {
    windows().first().and_then(|view| view.at(|s| s.dock.get())).unwrap_or_default()
}

pub fn dock_titles() -> Vec<String> {
    dock()
        .iter()
        .filter_map(|item| match item {
            MenuItem::Command(title, ..) => Some((*title).to_string()),
            _ => None,
        })
        .collect()
}

pub fn choose_in_dock(title: &str) -> Result<(), String> {
    let _here = Here::first();
    for item in dock() {
        if let MenuItem::Command(label, tag, ..) = item
            && *label == title
        {
            emit(Event::Command(*tag));
            return Ok(());
        }
    }
    Err("unknown command".into())
}

/// The App's menus as `moonship app` sets them, for the tests here and in `input`.
#[cfg(test)]
pub(super) mod sample {
    use super::super::MenuItem::{self, Action, Command as Do, Hidden, Separator, Services};
    use super::{COMMAND, CONTROL, OPTION, SHIFT};

    pub const APP: &[(&str, &[MenuItem])] = &[
        (
            "Moonship",
            &[
                Action("About Moonship", c"orderFrontStandardAboutPanel:", "", 0),
                Do("What’s New…", 80, "", 0),
                Do("Check for Updates…", 22, "", 0),
                Separator,
                Do("Settings…", 1, ",", COMMAND),
                Do("Keyboard Shortcuts…", 230, ",", COMMAND | OPTION),
                Do("Agents…", 343, "a", COMMAND | SHIFT),
                Do("Set Up Your Agents…", 52, "", 0),
                Separator,
                Separator,
                Services,
                Separator,
                Action("Hide Moonship", c"hide:", "h", COMMAND),
                Action("Hide Others", c"hideOtherApplications:", "h", COMMAND | OPTION),
                Action("Show All", c"unhideAllApplications:", "", COMMAND),
                Separator,
                Do("Quit Moonship", 23, "q", COMMAND),
            ],
        ),
        (
            "File",
            &[
                Do("New Work…", 81, "n", COMMAND),
                Do("New Work without a Project…", 350, "n", COMMAND | OPTION),
                Do("New Tab without a Project…", 344, "n", COMMAND | SHIFT),
                Do("New Tab", 2, "t", COMMAND),
                Do("Split Right", 19, "d", COMMAND),
                Do("Split Down", 20, "d", COMMAND | SHIFT),
                Separator,
                Do("Open Folder…", 69, "o", COMMAND),
                Separator,
                Do("Rename Tab…", 44, "", 0),
                Do("Copy Terminal Number", 85, "", 0),
                Do("Close Tab", 7, "w", COMMAND),
                Do("Reopen Closed Tab", 60, "t", COMMAND | SHIFT),
            ],
        ),
        (
            "Edit",
            &[
                Action("Undo", c"undo:", "z", COMMAND),
                Action("Redo", c"redo:", "z", COMMAND | SHIFT),
                Separator,
                Action("Cut", c"cut:", "x", COMMAND),
                Action("Copy", c"copy:", "c", COMMAND),
                Action("Paste", c"paste:", "v", COMMAND),
                Do("Select All", 21, "a", COMMAND),
                Do("Copy Mode", 53, "c", COMMAND | SHIFT),
                Separator,
                Do("Find…", 8, "f", COMMAND),
                Do("Find Next", 9, "g", COMMAND),
                Do("Find Previous", 10, "g", COMMAND | SHIFT),
                Do("Use Selection for Find", 43, "e", COMMAND),
                Separator,
                Do("Clear Scrollback", 14, "k", COMMAND),
            ],
        ),
        (
            "View",
            &[
                Do("Hide Sidebar", 26, "b", COMMAND),
                Hidden(26, "/", COMMAND),
                Do("Toggle Right Panel", 79, "", 0),
                Do("Changes", 67, "g", COMMAND | OPTION),
                Separator,
                Do("Browser", 55, "b", COMMAND | SHIFT),
                Do("New Browser Page", 58, "", 0),
                Do("Mark Up Browser Screenshot…", 61, "m", COMMAND | SHIFT),
                Do("Open Development Server…", 63, "", 0),
                Separator,
                Do("Bigger", 11, "+", COMMAND),
                Hidden(11, "=", COMMAND),
                Do("Smaller", 12, "-", COMMAND),
                Do("Actual Size", 13, "0", COMMAND),
                Separator,
                Do("Scroll to Top", 15, "\u{f729}", COMMAND),
                Do("Page Up", 16, "\u{f72c}", COMMAND),
                Do("Page Down", 17, "\u{f72d}", COMMAND),
                Do("Scroll to Bottom", 18, "\u{f72b}", COMMAND),
                Separator,
                Action("Enter Full Screen", c"toggleFullScreen:", "f", CONTROL | COMMAND),
            ],
        ),
        (
            "Go",
            &[
                Do("Search…", 25, "p", COMMAND),
                Do("Command Palette…", 57, "p", COMMAND | SHIFT),
                Do("Next Waiting Agent", 24, "j", COMMAND),
                Separator,
                Do("Back", 45, "[", COMMAND | OPTION),
                Do("Forward", 46, "]", COMMAND | OPTION),
                Separator,
                Do("Next Tab", 3, "\t", CONTROL),
                Hidden(3, "]", COMMAND | SHIFT),
                Do("Previous Tab", 4, "\u{19}", CONTROL | SHIFT),
                Hidden(4, "[", COMMAND | SHIFT),
                Hidden(27, "1", COMMAND),
                Hidden(28, "2", COMMAND),
                Hidden(29, "3", COMMAND),
                Hidden(30, "4", COMMAND),
                Hidden(31, "5", COMMAND),
                Hidden(32, "6", COMMAND),
                Hidden(33, "7", COMMAND),
                Hidden(34, "8", COMMAND),
                Hidden(35, "9", COMMAND),
                Separator,
                Do("Next Pane", 5, "]", COMMAND),
                Do("Previous Pane", 6, "[", COMMAND),
                Do("Pane on the Left", 36, "\u{f702}", COMMAND | OPTION),
                Do("Pane on the Right", 37, "\u{f703}", COMMAND | OPTION),
                Do("Pane Above", 38, "\u{f700}", COMMAND | OPTION),
                Do("Pane Below", 39, "\u{f701}", COMMAND | OPTION),
                Separator,
                Do("Computers and Phones…", 62, "", 0),
            ],
        ),
        (
            "Window",
            &[
                Action("Minimize", c"performMiniaturize:", "m", COMMAND),
                Action("Zoom", c"performZoom:", "", 0),
                Separator,
                Do("Zoom Pane", 40, "\r", COMMAND | SHIFT),
                Do("Move Divider Left", 47, "\u{f702}", CONTROL | COMMAND),
                Do("Move Divider Right", 48, "\u{f703}", CONTROL | COMMAND),
                Do("Move Divider Up", 49, "\u{f700}", CONTROL | COMMAND),
                Do("Move Divider Down", 50, "\u{f701}", CONTROL | COMMAND),
                Do("Balance Split", 51, "=", CONTROL | COMMAND),
                Separator,
                Action("Bring All to Front", c"arrangeInFront:", "", 0),
            ],
        ),
        (
            "Help",
            &[
                Do("Moonship Help", 41, "", 0),
            ],
        ),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planned(browser: bool, full: bool) -> Vec<Vec<Node>> {
        plan(
            sample::APP,
            &Shown {
                titles: &HashMap::new(),
                checked: &HashSet::new(),
                hidden: &HashSet::new(),
                full,
                browser,
            },
        )
    }

    fn entries(sections: &[Vec<Node>]) -> Vec<&Entry> {
        let mut all = Vec::new();
        for node in sections.iter().flatten() {
            match node {
                Node::Item(entry) => all.push(entry),
                Node::Page(_, groups) => all.extend(groups.iter().flatten()),
            }
        }
        all
    }

    fn labels(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .map(|node| match node {
                Node::Item(entry) => entry.label.clone(),
                Node::Page(title, _) => format!("{title} >"),
            })
            .collect()
    }

    #[test]
    fn the_primary_menu_is_a_first_page_of_sections_that_leads_to_grouped_pages() {
        let menu = planned(false, false);
        let first: Vec<Vec<String>> = menu.iter().map(|section| labels(section)).collect();
        assert_eq!(
            first,
            [
                vec!["New Work…", "New Work without a Project…", "New Tab without a Project…", "New Tab", "Split Right", "Split Down"],
                vec!["Search…", "Command Palette…", "Open Folder…"],
                vec!["Workspace >", "Agent >", "Edit >", "View >", "Go >", "Panes >", "Browser >"],
                vec!["Computers and Phones…", "Agents…", "Settings…", "Keyboard Shortcuts…", "Check for Updates…"],
                vec!["Help", "What’s New…", "About Moonship"],
                vec!["Quit"],
            ]
        );
        let Node::Page(_, view) = &menu[2][3] else { panic!("View is a page") };
        let view: Vec<Vec<&str>> = view.iter().map(|group| group.iter().map(|e| e.label.as_str()).collect()).collect();
        assert_eq!(
            view,
            [
                vec!["Hide Sidebar", "Toggle Right Panel", "Changes"],
                vec!["Zoom In", "Zoom Out", "Reset Zoom"],
                vec!["Scroll to Top", "Page Up", "Page Down", "Scroll to Bottom"],
                vec!["Fullscreen"],
            ]
        );
        // With Chromium installed its commands have a page of their own.
        let with_browser = planned(true, true);
        assert_eq!(labels(&with_browser[2]), ["Workspace >", "Agent >", "Edit >", "View >", "Go >", "Panes >", "Browser >"]);
        assert!(entries(&with_browser).iter().any(|e| e.label == "Leave Fullscreen"));
    }

    #[test]
    fn every_command_of_the_app_is_in_the_menu_once_and_nothing_of_macos_is() {
        for browser in [false, true] {
            let menu = planned(browser, false);
            let shown = entries(&menu);
            for &(_, items) in sample::APP {
                for item in items {
                    if let MenuItem::Command(title, tag, ..) = *item {
                        let times = shown.iter().filter(|e| e.target == Target::Command(tag)).count();
                        assert_eq!(times, usize::from(is_linux_command(title, browser)), "{title}");
                    }
                }
            }
            for gone in ["Zoom", "Minimize", "Bring All to Front", "Hide Moonship", "Hide Others", "Show All", "Undo", "Cut"] {
                assert!(shown.iter().all(|e| e.label != gone), "{gone}");
            }
            for entry in shown {
                assert!(!entry.accel.contains("Super") && !entry.accel.contains("Meta"), "{entry:?}");
            }
        }
    }

    #[test]
    fn a_command_the_layout_does_not_know_keeps_a_place_on_its_menus_page() {
        static NEWER: &[(&str, &[MenuItem])] = &[
            ("File", &[MenuItem::Command("Add Computer…", 90, "", 0)]),
            ("View", &[MenuItem::Command("Hide Sidebar", 26, "/", COMMAND), MenuItem::Command("Show Map", 91, "", 0)]),
            ("Agents", &[MenuItem::Command("Ask Every Agent…", 92, "", 0)]),
            ("Moonship", &[MenuItem::Command("Send Feedback…", 93, "", 0)]),
        ];
        let (titles, checked) = (HashMap::from([(26, "Show Sidebar".to_owned())]), HashSet::from([91]));
        let shown = Shown {
            titles: &titles,
            checked: &checked,
            hidden: &HashSet::new(),
            full: false,
            browser: false,
        };
        let menu = plan(NEWER, &shown);
        assert_eq!(labels(&menu[0]), ["Workspace >", "View >", "Agents >"]);
        assert_eq!(labels(&menu[1]), ["Send Feedback…"]);
        let Node::Page(_, view) = &menu[0][1] else { panic!("View is a page") };
        // The App's own title for a command wins, and its check mark shows.
        assert_eq!(view[0][0].label, "Show Sidebar");
        assert_eq!((view[1][0].label.as_str(), view[1][0].checked), ("Show Map", true));
        // One the window hides is not there, nor its page with nothing else.
        let menu = plan(NEWER, &Shown { hidden: &HashSet::from([92, 91]), ..shown });
        assert_eq!(labels(&menu[0]), ["Workspace >", "View >"]);
        let Node::Page(_, view) = &menu[0][1] else { panic!("View is a page") };
        assert_eq!(view.len(), 1);
    }

    #[test]
    fn linux_keys_are_the_ones_linux_terminals_use() {
        let accel = |key, flags| gtk_accel(key, flags, false);
        assert_eq!(accel("t", COMMAND), "<Control><Shift>t");
        assert_eq!(accel("c", COMMAND), "<Control><Shift>c");
        assert_eq!(accel("v", COMMAND), "<Control><Shift>v");
        assert_eq!(accel(",", COMMAND), "<Control><Shift>comma");
        assert_eq!(accel("/", COMMAND), "<Control><Shift>slash");
        assert_eq!(accel("t", COMMAND | OPTION), "<Control><Shift><Alt>t");
        assert_eq!(accel("\t", CONTROL), "<Control>Tab");
        assert_eq!(accel("\u{19}", CONTROL | SHIFT), "<Control><Shift>Tab");
        assert_eq!(accel("\u{f729}", COMMAND), "<Control><Shift>Home");
        // The palette and the list of Terminals, neither with Super.
        assert_eq!(accel("p", COMMAND | SHIFT), "<Control><Shift>p");
        assert_eq!(accel("p", COMMAND), "<Control><Shift>o");
        assert_eq!(accel("o", COMMAND), "<Control><Shift>l");
        // A terminal in the home folder and work without a project, beside
        // New Work's Ctrl+Shift+N.
        assert_eq!(accel("n", COMMAND), "<Control><Shift>n");
        assert_eq!(accel("n", COMMAND | SHIFT), "<Control><Alt>n");
        assert_eq!(accel("n", COMMAND | OPTION), "<Control><Shift><Alt>w");
        // The text's size and full screen, as on every Linux desktop.
        assert_eq!(accel("+", COMMAND), "<Control>plus");
        assert_eq!(accel("-", COMMAND), "<Control>minus");
        assert_eq!(accel("0", COMMAND), "<Control>0");
        assert_eq!(accel("f", CONTROL | COMMAND), "F11");
        // What macOS reaches with Shift and Command has a key of its own.
        assert_eq!(accel("c", COMMAND | SHIFT), "<Control><Shift>x");
        assert_eq!(accel("g", COMMAND | SHIFT), "<Control><Shift>h");
        assert_eq!(accel("f", COMMAND | SHIFT), "<Control><Shift><Alt>f");
        assert_eq!(accel("f", COMMAND | OPTION), "<Control><Shift><Alt>h");
        assert_eq!(accel("d", COMMAND | SHIFT), "<Control><Shift><Alt>d");
        assert_eq!(accel("\r", COMMAND | SHIFT), "<Control><Shift>Return");
        assert_eq!(accel("\u{f702}", COMMAND | OPTION), "<Control><Shift>Left");
        assert_eq!(accel("\u{f702}", CONTROL | COMMAND), "<Shift><Alt>Left");
        // The agent's model and effort, clear of Settings' comma.
        assert_eq!(accel("m", CONTROL | COMMAND), "<Control><Shift><Alt>m");
        assert_eq!(accel(",", CONTROL | SHIFT), "<Control><Alt>comma");
        assert_eq!(accel(".", CONTROL | SHIFT), "<Control><Alt>period");
        assert_eq!(accel(".", COMMAND | SHIFT), "<Control><Shift>period");
        // Keys the desktop keeps, or that only Chromium's commands use.
        assert_eq!(accel("m", COMMAND), "");
        assert_eq!(accel("=", CONTROL | COMMAND), "");
        assert_eq!(accel("t", COMMAND | SHIFT), "");
        assert_eq!(accel("b", COMMAND | SHIFT), "");
        assert_eq!(gtk_accel("b", COMMAND | SHIFT, true), "<Control><Shift>b");
        assert_eq!(gtk_accel("m", COMMAND | SHIFT, true), "<Control><Shift>m");
    }

    #[test]
    fn no_two_commands_share_a_linux_key() {
        for browser in [false, true] {
            let mut keys: HashMap<(String, usize), isize> = HashMap::new();
            for &(_, items) in sample::APP {
                for item in items {
                    let (tag, key, flags) = match *item {
                        MenuItem::Command(title, tag, key, flags) if is_linux_command(title, browser) => (tag, key, flags),
                        MenuItem::Hidden(tag, key, flags) => (tag, key, flags),
                        MenuItem::Action(_, action, key, flags) if is_linux_action(action.to_bytes()) => {
                            (-(action_spec(action.to_bytes()).unwrap().0 as isize), key, flags)
                        }
                        _ => continue,
                    };
                    let Some((key, held)) = linux_accel(key, flags, browser) else { continue };
                    // Shift and Tab type the back tab: one key, spelled two ways.
                    let key = if key == "\u{19}" { "\t" } else { key };
                    let other = keys.insert((key.to_owned(), held), tag);
                    assert!(other.is_none_or(|other| other == tag), "{key:?} {held:x}: {other:?} and {tag}");
                }
            }
        }
    }

    #[test]
    fn the_palette_spells_the_same_keys_in_words() {
        let label = |key, flags| key_label(key, flags, false);
        assert_eq!(label("t", COMMAND), "Ctrl+Shift+T");
        assert_eq!(label("t", COMMAND | OPTION), "Ctrl+Alt+Shift+T");
        assert_eq!(label("p", COMMAND), "Ctrl+Shift+O");
        assert_eq!(label("+", COMMAND), "Ctrl++");
        assert_eq!(label("/", COMMAND), "Ctrl+Shift+/");
        assert_eq!(label("\u{f702}", COMMAND | OPTION), "Ctrl+Shift+Left");
        assert_eq!(label("\u{f72c}", COMMAND), "Ctrl+Shift+PgUp");
        assert_eq!(label("\r", COMMAND | SHIFT), "Ctrl+Shift+Enter");
        assert_eq!(label("\u{19}", CONTROL | SHIFT), "Ctrl+Shift+Tab");
        assert_eq!(label("f", CONTROL | COMMAND), "F11");
        assert_eq!(label("t", COMMAND | SHIFT), "");
        assert_eq!(label("", 0), "");
    }

    #[test]
    fn macos_only_items_excluded_from_linux_menu() {
        assert!(!is_linux_command("Secure Keyboard Entry", false));
        assert!(is_linux_command("Check for Updates…", false));
        assert!(is_linux_command("Settings…", false));
        assert!(is_linux_command("New Tab", false));
        assert!(!is_linux_command("New Browser Page", false));
        assert!(is_linux_command("New Browser Page", true));
        assert!(!is_linux_command("Import Cookies…", false));
        assert!(is_linux_command("Open Development Server…", false));
        assert!(is_linux_command("Open Development Server…", true));
        assert!(is_linux_action(b"copy:"));
        assert!(is_linux_action(b"paste:"));
        assert!(is_linux_action(b"toggleFullScreen:"));
        assert!(is_linux_action(b"orderFrontStandardAboutPanel:"));
        assert!(!is_linux_action(b"hide:"));
        assert!(!is_linux_action(b"undo:"));
        for id in ACT_COPY..=ACT_ABOUT {
            assert_eq!(action_spec(action_bytes(id).unwrap()), Some((id, action_name(id))));
        }
    }

    #[test]
    fn menu_labels_escape_underscores() {
        assert_eq!(escape_label("a_b_c"), "a__b__c");
        assert_eq!(escape_label("Settings…"), "Settings…");
    }
}
