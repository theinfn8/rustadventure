//! Merging entries from several sources by id: a later source replaces an
//! earlier one's entry, but one source using an id twice is an error.

use std::collections::HashMap;
use std::fmt::Display;
use std::hash::Hash;

use super::sources::Source;

/// One entry and where it came from.
#[derive(Debug, Clone)]
pub struct Entry<T> {
    pub value: T,
    /// The file it was read from, for error messages.
    pub file: String,
    pub source: usize,
}

/// Entries by id, in the order their ids first appeared.
#[derive(Debug)]
pub struct Layer<K, T> {
    entries: HashMap<K, Entry<T>>,
    order: Vec<K>,
}

impl<K, T> Default for Layer<K, T> {
    fn default() -> Self {
        Self { entries: HashMap::new(), order: Vec::new() }
    }
}

impl<K: Eq + Hash + Clone + Display, T> Layer<K, T> {
    /// Add an entry. Replacing one from an earlier source is noted in `notes`.
    pub fn add(
        &mut self,
        key: K,
        value: T,
        file: &str,
        source: &Source,
        notes: &mut Vec<String>,
    ) -> Result<(), String> {
        match self.entries.get(&key) {
            Some(old) if old.source == source.index => {
                return Err(format!("{file}: id '{key}' is already used in {}", old.file));
            }
            Some(old) => notes.push(format!("{} replaces '{key}' from {}", source.name, old.file)),
            None => self.order.push(key.clone()),
        }
        self.entries.insert(key, Entry { value, file: file.to_string(), source: source.index });
        Ok(())
    }

    /// Every entry, in first-seen order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &Entry<T>)> {
        self.order.iter().map(|k| (k, &self.entries[k]))
    }

    /// Every entry, in first-seen order, taking them out of the layer.
    pub fn into_entries(mut self) -> Vec<(K, Entry<T>)> {
        self.order
            .into_iter()
            .map(|k| {
                let entry = self.entries.remove(&k).expect("order and entries match");
                (k, entry)
            })
            .collect()
    }
}
