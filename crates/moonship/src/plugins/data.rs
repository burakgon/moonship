//! What a Plugin's commands keep: values by name, for the project of a
//! folder or for the computer, such as the scorecard a sweep found.

use crate::json::{self, Kind, quoted};
use std::path::{Path, PathBuf};

/// The most one value may be.
const LARGEST: usize = 256 * 1024;

/// Whose a value is.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Computer,
    /// The project of this folder: the top of its repository, or the folder.
    Folder(PathBuf),
}

impl Place {
    /// The place of the folder a command runs in: its Project, as its
    /// actions have it, so that every workspace of one shares it; the
    /// computer outside a repository.
    pub fn of(folder: &Path) -> Place {
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
        match folder.to_str().and_then(crate::projects::repositories::root_of) {
            Some(root) => Place::Folder(PathBuf::from(root)),
            None => Place::Computer,
        }
    }

    fn file(&self, data: &Path, id: &str) -> PathBuf {
        self.named(data, id, "json")
    }

    /// Its file of Plugin `id` that ends in `ext`.
    pub fn named(&self, data: &Path, id: &str, ext: &str) -> PathBuf {
        let name = match self {
            Place::Computer => "computer".to_owned(),
            Place::Folder(folder) => super::store::hex(&crate::sys::sha256(folder.as_os_str().as_encoded_bytes()))[..16].to_owned(),
        };
        data.join(id).join(format!("{name}.{ext}"))
    }
}

/// Keeps `value`, JSON, as `name` of Plugin `id` for `place`.
pub fn set(data: &Path, id: &str, place: &Place, name: &str, value: &str) -> Result<(), String> {
    if !super::manifest::valid_id(name) {
        return Err(format!("{name} is no name of a value: lowercase letters, digits and hyphens, a letter first, at most 48."));
    }
    if value.len() > LARGEST {
        return Err("The value is larger than 256 KiB.".into());
    }
    let value = value.trim();
    json::parse(value).ok_or("The value is not JSON.")?;
    let file = place.file(data, id);
    let mut values = read(&file);
    values.retain(|(was, _)| was != name);
    values.push((name.to_owned(), value.to_owned()));
    values.sort();
    let folder = match place {
        Place::Computer => String::new(),
        Place::Folder(folder) => folder.display().to_string(),
    };
    let text = format!("{{\"folder\":{},\"values\":{}}}\n", quoted(&folder), object(&values));
    super::install::write(&file, text.as_bytes())
}

/// The value kept as `name` of Plugin `id` for `place`, or all of them as
/// one object.
pub fn get(data: &Path, id: &str, place: &Place, name: Option<&str>) -> Result<String, String> {
    let values = read(&place.file(data, id));
    match name {
        None => Ok(object(&values)),
        Some(name) => values.into_iter().find(|(was, _)| was == name).map(|(_, value)| value).ok_or_else(|| format!("{id} keeps no {name} here.")),
    }
}

fn object(values: &[(String, String)]) -> String {
    format!("{{{}}}", values.iter().map(|(name, value)| format!("{}:{value}", quoted(name))).collect::<Vec<_>>().join(","))
}

/// The values kept in `file`, each as its text was.
fn read(file: &Path) -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    let Some(values) = json::parse(&text).and_then(|kept| kept.get("values").map(|values| (values.start, values.end))) else { return Vec::new() };
    let Some(Kind::Object(members)) = json::parse(&text[values.0..values.1]).map(|value| value.kind) else { return Vec::new() };
    let inner = &text[values.0..values.1];
    members.into_iter().map(|member| (member.name, inner[member.value.start..member.value.end].to_owned())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::store::tests::Lab;

    #[test]
    fn a_value_is_kept_for_its_project_alone() {
        let lab = Lab::new("data");
        let (here, there) = (Place::Folder(lab.at("repo")), Place::Folder(lab.at("other")));
        set(&lab.0, "sweeper", &here, "scorecard", r#"{"red": 1}"#).unwrap();
        assert_eq!(get(&lab.0, "sweeper", &here, Some("scorecard")).unwrap(), r#"{"red": 1}"#);
        assert_eq!(get(&lab.0, "sweeper", &there, Some("scorecard")).unwrap_err(), "sweeper keeps no scorecard here.");
        assert_eq!(get(&lab.0, "sweeper", &Place::Computer, None).unwrap(), "{}");
    }

    #[test]
    fn a_value_set_again_takes_the_place_of_the_one_before_and_all_are_one_object() {
        let lab = Lab::new("data-again");
        let here = Place::Computer;
        set(&lab.0, "sweeper", &here, "scorecard", "[1]").unwrap();
        set(&lab.0, "sweeper", &here, "last-run", r#""today""#).unwrap();
        set(&lab.0, "sweeper", &here, "scorecard", "[2]").unwrap();
        assert_eq!(get(&lab.0, "sweeper", &here, None).unwrap(), r#"{"last-run":"today","scorecard":[2]}"#);
    }

    #[test]
    fn what_is_no_json_a_wrong_name_or_too_much_is_refused() {
        let lab = Lab::new("data-refused");
        let here = Place::Computer;
        assert_eq!(set(&lab.0, "sweeper", &here, "scorecard", "{red: 1}").unwrap_err(), "The value is not JSON.");
        assert_eq!(set(&lab.0, "sweeper", &here, "Score Card", "1").unwrap_err(), "Score Card is no name of a value: lowercase letters, digits and hyphens, a letter first, at most 48.");
        let big = format!("\"{}\"", "x".repeat(LARGEST));
        assert_eq!(set(&lab.0, "sweeper", &here, "scorecard", &big).unwrap_err(), "The value is larger than 256 KiB.");
    }
}
