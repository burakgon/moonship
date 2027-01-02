//! A command of the menu bar, of a key or of Search that finds nothing in
//! front it could be for: one short sentence says what it needs, and
//! nothing else happens. What is in front stays there, with its keys.
use super::*;

impl Viewer {
    pub(super) fn does_not_fit(&mut self, view: View, command: Command) {
        // A chat in front answers its own commands, once it has opened.
        let opening = self.starting.card.is_none() && self.bar.as_ref().is_some_and(|bar| !bar.file_replaces_terminal() && self.talks.typing(&self.connection, bar));
        let lineless = self.changes.is_none() && self.lineless();
        let of_chats = matches!(
            command,
            Command::PreviousMessage | Command::NextMessage | Command::AboutConversation | Command::ChooseModel | Command::LessEffort | Command::MoreEffort | Command::ChooseAccess | Command::NextAccess
        );
        let why = match command {
            _ if command.browser() && crate::app::plain::is() => "This time Moonship opened without its browser. Quit it, and open it once more.",
            _ if lineless && Self::of_lines(command) => "Open a text file first.",
            _ if opening && (of_chats || matches!(command, Command::GoToSymbol)) => "This chat is still opening.",
            _ if of_chats => "Show a chat first.",
            Command::GoToLine
            | Command::FindAndReplace
            | Command::BlameLine
            | Command::NextChange
            | Command::PreviousChange
            | Command::AddNote
            | Command::WordWrap => "Open a file first.",
            Command::GoToSymbol => "Open a file or a chat first.",
            Command::OpenInNewWindow | Command::OpenInMainWindow => "Choose a project or a workspace in the list first.",
            Command::ShowWaitingAgent => "No agent waits.",
            Command::SwitchConversation => "There is no other conversation to go to.",
            Command::ReopenTab => "There is no closed tab to bring back.",
            Command::SwitchBrowserProfile | Command::SwitchPageLook => "Open a browser page first.",
            Command::NavigateBack => "There is nothing to go back to.",
            Command::NavigateForward => "There is nothing to go forward to.",
            Command::SwitchForm => self.one_form(),
            _ => return,
        };
        self.toast_failed(view, why);
    }

    /// Why what is in front shows in one form alone.
    fn one_form(&self) -> &'static str {
        let Some(bar) = &self.bar else { return "Show a chat first." };
        match bar.selection() {
            None => "Show a chat first.",
            Some(id) if bar.chat_of(id).is_none() => "This Terminal has no chat to show.",
            Some(id) if self.talks.state(&self.connection, id).is_none_or(|(agent, _)| agent.is_empty()) => "This chat is still opening.",
            Some(_) => "This agent works only as a chat.",
        }
    }

    /// Whether the file in front has no lines, as a picture and a PDF.
    pub(super) fn lineless(&self) -> bool {
        self.files.as_ref().is_some_and(|file| file.lineless())
    }

    /// Whether a command is about the lines of a file.
    pub(super) fn of_lines(command: Command) -> bool {
        Self::only_of_a_file(command)
            || matches!(
                command,
                Command::Find | Command::FindNext | Command::FindPrevious | Command::UseSelectionForFind | Command::NextChange | Command::PreviousChange | Command::WordWrap
            )
    }

    /// Whether a command is a file's alone: a review and a pull request's
    /// page, which take the others of a document, have nothing for it.
    pub(super) fn only_of_a_file(command: Command) -> bool {
        matches!(command, Command::GoToLine | Command::FindAndReplace | Command::BlameLine | Command::GoToSymbol | Command::AddNote)
    }
}
