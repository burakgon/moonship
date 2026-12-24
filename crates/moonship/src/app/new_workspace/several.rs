//! New work in a project with several repositories: each that is ticked gets
//! the branch, from a starting point of its own.
use crate::chat::js::J;

/// The repositories to name so that new work is made in the one of `id` too,
/// beside those that are ticked, as `projects bases` tells them: none where
/// it is one of these, which need no naming.
pub(crate) fn named_beside(bases: &str, id: &str) -> Option<String> {
    let bases = J::parse(bases)?;
    let mut takes: Vec<&str> = bases.arr("repositories").iter().filter(|one| one.flag("ticked")).filter_map(|one| one.str("id")).collect();
    if takes.contains(&id) {
        return None;
    }
    takes.push(id);
    Some(takes.join(","))
}
