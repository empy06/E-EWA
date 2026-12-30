//! `LocalizedString` (`ParamFile/LocalizedString.{hpp,cpp}`): a config text that follows
//! changes of the language.

use super::hooks::Localizer;
use super::tree::Entry;
use super::value::localize;

/// C++ keeps a pointer to the entry; this keeps a copy of its text before localization, so
/// later changes of the entry do not show.
#[derive(Clone, Debug, Default)]
pub struct LocalizedString {
    raw: Option<Vec<u8>>,
    cache: Vec<u8>,
    /// Language generation of `cache`, 0 for none.
    generation: u32,
}

impl LocalizedString {
    pub fn bind(&mut self, entry: Entry<'_>) {
        self.raw = Some(entry.raw_text().into_owned());
        // As in C++, `cache` keeps the old text until the next `get`.
        self.generation = 0;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub const fn is_bound(&self) -> bool {
        self.raw.is_some()
    }

    /// The text in the current language, looked up again only when the language has changed.
    pub fn get(&mut self, localizer: &dyn Localizer) -> &[u8] {
        if let Some(raw) = &self.raw {
            let generation = localizer.generation();
            if generation != self.generation {
                self.cache = localizer.decode(localize(raw, localizer).into_owned());
                self.generation = generation;
            }
        }
        &self.cache
    }
}
