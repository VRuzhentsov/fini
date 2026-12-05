//! Task lines in a description. Loro owns text edits and their history.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub text: String,
    pub checked: bool,
}

pub fn parse(src: &str) -> Vec<ChecklistItem> {
    src.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (checked, text) = if let Some(text) = line.strip_prefix("- [ ] ") {
                (false, text)
            } else if let Some(text) = line
                .strip_prefix("- [x] ")
                .or_else(|| line.strip_prefix("- [X] "))
            {
                (true, text)
            } else {
                return None;
            };
            Some(ChecklistItem {
                text: text.to_string(),
                checked,
            })
        })
        .collect()
}

pub fn counts(src: Option<&str>) -> (usize, usize) {
    let items = parse(src.unwrap_or_default());
    (
        items.iter().filter(|item| item.checked).count(),
        items.len(),
    )
}

pub fn reset_unchecked(src: &str) -> String {
    src.lines()
        .map(|line| line.replace("- [x] ", "- [ ] ").replace("- [X] ", "- [ ] "))
        .collect::<Vec<_>>()
        .join("\n")
}
