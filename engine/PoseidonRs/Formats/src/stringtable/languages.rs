//! The languages a game supports: `engine/Poseidon/UI/Locale/LanguageRegistry.cpp` and
//! `SupportedLanguages.cpp`, as far as string tables need them.
//!
//! Left out: `LoadFromConfig`, which needs ParamFile (build a list with [`Languages::new`]
//! instead), the name lists for the options menu, voices and `DetectSystemLanguage`.

use poseidon_core::text::eq_ignore_case;

use crate::codepage::Codepage;

/// `LanguageInfo`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Language {
    /// English name; string tables use it as the column title.
    pub name: Vec<u8>,
    /// The name in the language itself, in UTF-8.
    pub autonym: Vec<u8>,
    /// Short code, such as `CZ`.
    pub code: Vec<u8>,
    /// Code page of its column in files that are not UTF-8.
    pub codepage: Codepage,
    /// Starts of POSIX locale names, such as `cs`.
    pub locale_aliases: Vec<Vec<u8>>,
}

/// `LanguageRegistry`. The default is the engine's built-in list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Languages(Vec<Language>);

impl Default for Languages {
    fn default() -> Self {
        use Codepage::{Cp1250, Cp1251, Cp1252};
        let builtin = [
            ("English", "English", "EN", Cp1252, "en"),
            ("French", "Français", "FR", Cp1252, "fr"),
            ("Italian", "Italiano", "IT", Cp1252, "it"),
            ("Spanish", "Español", "ES", Cp1252, "es"),
            ("German", "Deutsch", "DE", Cp1252, "de"),
            ("Czech", "Čeština", "CZ", Cp1250, "cs"),
            ("Polish", "Polski", "PL", Cp1250, "pl"),
            ("Russian", "Русский", "RU", Cp1251, "ru"),
        ];
        Self::new(
            builtin
                .map(|(name, autonym, code, codepage, alias)| Language {
                    name: name.into(),
                    autonym: autonym.into(),
                    code: code.into(),
                    codepage,
                    locale_aliases: vec![alias.into()],
                })
                .into(),
        )
    }
}

impl Languages {
    pub const fn new(languages: Vec<Language>) -> Self {
        Self(languages)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Language> {
        self.0.iter()
    }

    pub fn find(&self, name: &[u8]) -> Option<&Language> {
        self.iter().find(|language| eq_ignore_case(&language.name, name))
    }

    /// `CodepageForLanguage`
    pub fn codepage(&self, name: &[u8]) -> Codepage {
        self.find(name)
            .map_or_else(|| Codepage::of_unlisted_language(name), |language| language.codepage)
    }

    /// `NormalizeSupportedLanguage`: the listed name for a name, autonym, code or POSIX locale.
    /// If there is none, that of `fallback`, else the first in the list.
    pub fn normalize(&self, language: &[u8], fallback: &[u8]) -> &[u8] {
        self.find(language)
            .or_else(|| self.iter().find(|candidate| candidate.is_known_as(language)))
            .or_else(|| self.find(fallback))
            .or_else(|| self.0.first())
            .map_or(b"English", |found| &found.name)
    }
}

impl Language {
    fn is_known_as(&self, text: &[u8]) -> bool {
        let is_text = |name: &[u8]| !name.is_empty() && eq_ignore_case(name, text);
        let starts_text = |alias: &Vec<u8>| {
            !alias.is_empty()
                && text.get(..alias.len()).is_some_and(|start| eq_ignore_case(start, alias))
                && text.get(alias.len()).map_or(true, |next| b"_.@-".contains(next))
        };
        is_text(&self.code) || is_text(&self.autonym) || self.locale_aliases.iter().any(starts_text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_languages_win_over_the_fallback_table() {
        let builtin = Languages::default();
        assert_eq!(builtin.find(b"english").unwrap().codepage, Codepage::Cp1252);
        assert_eq!(builtin.codepage(b"Czech"), Codepage::Cp1250);
        assert_eq!(builtin.codepage(b"RUSSIAN"), Codepage::Cp1251);
        assert_eq!(builtin.codepage(b"Hungarian"), Codepage::Cp1250);
        assert!(builtin.find(b"Klingon").is_none());

        let mut czech = builtin.find(b"Czech").unwrap().clone();
        czech.codepage = Codepage::Utf8;
        assert_eq!(Languages::new(vec![czech]).codepage(b"czech"), Codepage::Utf8);
    }

    #[test]
    fn normalize() {
        let languages = Languages::default();
        for (text, fallback, expected) in [
            ("polish", "English", "Polish"),
            ("cz", "English", "Czech"),
            ("cs_CZ.UTF-8", "English", "Czech"),
            ("Čeština", "English", "Czech"),
            ("de-DE", "English", "German"),
            ("den", "English", "English"),
            ("Esperanto", "Czech", "Czech"),
            ("Esperanto", "Esperanto", "English"),
        ] {
            let found = languages.normalize(text.as_bytes(), fallback.as_bytes());
            assert_eq!(found, expected.as_bytes(), "{text}");
        }
        assert_eq!(Languages::new(Vec::new()).normalize(b"Czech", b"Czech"), b"English");
    }
}
