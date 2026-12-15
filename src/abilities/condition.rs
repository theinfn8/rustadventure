use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::character::Equipment;

/// A rule about the character's current state, checked each time an ability is
/// used. An ability's `requirements` are a list of these, and every one must hold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    /// Something equipped has at least one of these tags.
    Equipped { tags: Vec<String> },
    /// Nothing equipped has any of these tags.
    NotEquipped { tags: Vec<String> },
}

impl Condition {
    pub fn met_by(&self, gear: &Equipment) -> bool {
        match self {
            Condition::Equipped { tags } => gear.has_any_tag(tags),
            Condition::NotEquipped { tags } => !gear.has_any_tag(tags),
        }
    }

    /// Why the condition fails, for the message shown when an ability is refused.
    pub fn describe(&self) -> String {
        match self {
            Condition::Equipped { tags } => format!("Requires: {}", tags.join(" or ")),
            Condition::NotEquipped { tags } => format!("Can't be used with: {}", tags.join(", ")),
        }
    }

    /// Every tag named must exist on at least one item, so a typo like "Dager"
    /// is caught at load time. `known_tags` is lowercase.
    pub fn validate(&self, known_tags: &HashSet<String>) -> Result<(), String> {
        let tags = match self {
            Condition::Equipped { tags } | Condition::NotEquipped { tags } => tags,
        };
        if tags.is_empty() {
            return Err("a requirement lists no tags".into());
        }
        for tag in tags {
            if !known_tags.contains(&tag.to_lowercase()) {
                return Err(format!("requirement tag '{tag}' isn't on any item"));
            }
        }
        Ok(())
    }
}