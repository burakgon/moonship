//! What a step is called that did not get through. Its agent's tools have two
//! names, one while they work and one for when they have; a file that could
//! not be read was not read, and who hears the line, or does not tell red from
//! grey, has only the words. How a command ended says its exit code.

use super::js::J;

/// The words for a step that failed, where its title says it was done.
pub(super) fn title(step: &J) -> Option<&'static str> {
    if (step.str("kind"), step.str("state")) != (Some("step"), Some("failed")) || !matches!(step.str("verb"), Some("read" | "edit" | "search" | "fetch")) {
        return None;
    }
    Some(match step.str("title")? {
        "Read" => "Tried to read",
        "Looked at" => "Tried to look at",
        "Edited" => "Tried to edit",
        "Wrote" => "Tried to write",
        "Deleted" => "Tried to delete",
        "Searched" => "Tried to search",
        "Found" => "Tried to find",
        "Listed" => "Tried to list",
        "Fetched" => "Tried to fetch",
        "Searched the web" => "Tried to search the web",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_that_failed_says_that_it_was_tried_and_no_other_does() {
        let said = |verb: &str, title: &str, state: &str| super::title(&J::obj().with("kind", "step").with("verb", verb).with("title", title).with("state", state));
        assert_eq!((said("read", "Read", "failed"), said("search", "Listed", "failed"), said("fetch", "Searched the web", "failed")), (Some("Tried to read"), Some("Tried to list"), Some("Tried to search the web")));
        // What was stopped, or not allowed, says that; a command its code.
        assert_eq!((said("read", "Read", "stopped"), said("edit", "Edited", "refused"), said("edit", "Edited", "done"), said("read", "Reading", "doing"), said("run", "Ran", "failed"), said("tool", "Called", "failed")), (None, None, None, None, None, None));
    }
}
