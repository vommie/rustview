//! How an option's value reads: the default named in the reset arrow's tooltip, and the choices the search finds.

use serde_json::Value;

use super::super::AppSettings;

/// How an option's value is put in words.
#[derive(Clone, Copy)]
pub enum Show {
    /// A switch: "On" or "Off".
    OnOff,
    /// A number with its unit: "190 px" (an empty unit gives the bare number).
    Unit(&'static str),
    /// One of several stored values, each with the label the page shows: (stored value, label).
    Choices(&'static [(&'static str, &'static str)]),
    /// The value as it is ("Empty" for an empty text, the items of a list joined by commas).
    Plain,
    /// Worded by a function of the defaults (values that are stored in another unit, composite rows).
    Custom(fn(&AppSettings) -> String),
}

impl Show {
    /// `value` in words.
    pub(super) fn words(self, value: &Value, defaults: &AppSettings) -> String {
        match self {
            Self::OnOff => match value {
                Value::Bool(true) => "On".to_owned(),
                Value::Bool(false) => "Off".to_owned(),
                other => plain(other),
            },
            Self::Unit("") | Self::Plain => plain(value),
            Self::Unit(unit) => format!("{} {unit}", plain(value)),
            Self::Choices(choices) => {
                let stored = plain(value);
                choices
                    .iter()
                    .find(|(v, _)| v.eq_ignore_ascii_case(&stored))
                    .map_or(stored, |(_, label)| (*label).to_owned())
            }
            Self::Custom(words) => words(defaults),
        }
    }

    /// The labels of the choices (empty for anything but a choice).
    pub(super) fn choice_labels(self) -> Vec<&'static str> {
        match self {
            Self::Choices(choices) => choices.iter().map(|(_, label)| *label).collect(),
            _ => Vec::new(),
        }
    }

    /// The stored values of the choices (empty for anything but a choice).
    pub fn choice_values(self) -> Vec<&'static str> {
        match self {
            Self::Choices(choices) => choices.iter().map(|(value, _)| *value).collect(),
            _ => Vec::new(),
        }
    }
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(s) if s.is_empty() => "Empty".to_owned(),
        Value::String(s) => s.clone(),
        Value::Array(items) if items.is_empty() => "Empty".to_owned(),
        Value::Array(items) => items.iter().map(plain).collect::<Vec<_>>().join(", "),
        Value::Null => "None".to_owned(),
        other => other.to_string(),
    }
}
