//! Advertise and validate the same fields. Unknown arguments fail closed,
//! especially attempts to supply a parent, folder or permission level.
use crate::{
    capabilities::TOPICS,
    json::{Kind, Value, quoted},
};

/// As many texts as one field takes.
const WORDS: usize = 64;

#[derive(Clone, Copy)]
pub enum Type {
    Text,
    Boolean,
    Integer(i32, i32),
    /// Several texts, in their order.
    Words,
    Choice(&'static [&'static str]),
    Topic,
    GitKey,
    Receipt,
    RequestKey,
}
impl Type {
    fn schema(self) -> String {
        let choices =
            |items: Vec<String>| format!(r#""type":"string","enum":[{}]"#, items.join(","));
        match self {
            Self::Text => r#""type":"string","minLength":1"#.into(),
            Self::Boolean => r#""type":"boolean""#.into(),
            Self::Integer(low, high) => {
                format!(r#""type":"integer","minimum":{low},"maximum":{high}"#)
            }
            Self::Words => format!(r#""type":"array","items":{{"type":"string"}},"maxItems":{WORDS}"#),
            Self::Topic => choices(TOPICS.iter().map(|t| quoted(t.key)).collect()),
            Self::Choice(values) => choices(values.iter().map(|s| quoted(s)).collect()),
            Self::GitKey => r#""type":"string","pattern":"^[0-9a-f]{64}$""#.into(),
            Self::Receipt => r#""type":"string","pattern":"^[0-9a-f]{32}$""#.into(),
            Self::RequestKey => r#""type":"string","pattern":"^[A-Za-z0-9._-]{1,96}$""#.into(),
        }
    }
    fn accepts(self, source: &str, value: &Value) -> bool {
        let raw = &source[value.start..value.end];
        match self {
            Self::Boolean => matches!(value.kind, Kind::Bool),
            Self::Integer(low, high) => {
                matches!(value.kind, Kind::Number)
                    && raw.parse::<i32>().is_ok_and(|v| (low..=high).contains(&v))
            }
            Self::Words => {
                matches!(&value.kind, Kind::Array(all) if all.len() <= WORDS && all.iter().all(|word| word.as_str().is_some_and(|word| !word.contains('\0'))))
            }
            kind => value.as_str().is_some_and(|s| {
                !s.trim().is_empty()
                    && !s.contains('\0')
                    && match kind {
                        Self::Text => true,
                        Self::Topic => TOPICS.iter().any(|t| t.key == s),
                        Self::Choice(values) => values.contains(&s),
                        Self::GitKey => crate::review::tools::decode(s).is_ok(),
                        Self::Receipt => {
                            s.len() == 32
                                && s.bytes()
                                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                        }
                        Self::RequestKey => {
                            (1..=96).contains(&s.len())
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                        }
                        _ => false,
                    }
            }),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Field {
    name: &'static str,
    description: &'static str,
    ty: Type,
    required: bool,
}
impl Field {
    pub const fn new(name: &'static str, ty: Type, description: &'static str) -> Self {
        Self {
            name,
            ty,
            description,
            required: true,
        }
    }
    pub const fn optional(self) -> Self {
        Self {
            required: false,
            ..self
        }
    }
}
pub struct Tool {
    pub name: &'static str,
    pub purpose: &'static str,
    pub fields: &'static [Field],
    pub read_only: bool,
}

impl Tool {
    pub fn schema(&self) -> String {
        let properties = self
            .fields
            .iter()
            .map(|f| {
                format!(
                    r#""{}":{{{},"description":{}}}"#,
                    f.name,
                    f.ty.schema(),
                    quoted(f.description)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let required = self
            .fields
            .iter()
            .filter(|f| f.required)
            .map(|f| quoted(f.name))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"name":"moonship_{}","description":{},"inputSchema":{{"type":"object","properties":{{{properties}}},"required":[{required}],"additionalProperties":false}},"annotations":{{"readOnlyHint":{}}}}}"#,
            self.name,
            quoted(self.purpose),
            self.read_only
        )
    }
    pub fn validate<'a>(
        &self,
        source: &'a str,
        args: Option<&'a Value>,
    ) -> Result<Args<'a>, String> {
        if let Some(args) = args {
            let Kind::Object(members) = &args.kind else {
                return Err("Provide an object of named arguments".into());
            };
            if members
                .iter()
                .any(|m| !self.fields.iter().any(|f| f.name == m.name))
            {
                return Err(format!(
                    "Unknown argument. Check the moonship_{} schema",
                    self.name
                ));
            }
        }
        for f in self.fields {
            match args.and_then(|a| a.get(f.name)) {
                None if f.required => return Err(format!("Missing {}. {}", f.name, f.description)),
                Some(v) if !f.ty.accepts(source, v) => {
                    return Err(format!("Invalid {}. {}", f.name, f.description));
                }
                _ => (),
            }
        }
        Ok(Args { source, args })
    }
}

pub struct Args<'a> {
    source: &'a str,
    args: Option<&'a Value>,
}
impl<'a> Args<'a> {
    pub fn get(&self, k: &str) -> Option<&'a str> {
        self.args?
            .get(k)
            .map(|v| v.as_str().unwrap_or(&self.source[v.start..v.end]))
    }
    pub fn text(&self, k: &str) -> &'a str {
        self.get(k).unwrap_or_default()
    }
    pub fn words(&self, k: &str) -> Vec<&'a str> {
        match self.args.and_then(|args| args.get(k)).map(|value| &value.kind) {
            Some(Kind::Array(all)) => all.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
    }
    pub fn flag(&self, k: &str, default: bool) -> bool {
        self.get(k).map_or(default, |s| s == "true")
    }
}
