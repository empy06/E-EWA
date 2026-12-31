use poseidon_core::text;

/// Kinds of picture files. The numbers are those of C++.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Container {
    #[default]
    Unknown,
    Paa,
    /// Can be read but not written.
    Pac,
    Png,
    Bmp,
    Tga,
    Dds,
}

impl Container {
    const EXTENSIONS: [(Self, &'static [u8]); 6] = [
        (Self::Paa, b".paa"),
        (Self::Pac, b".pac"),
        (Self::Png, b".png"),
        (Self::Bmp, b".bmp"),
        (Self::Tga, b".tga"),
        (Self::Dds, b".dds"),
    ];

    /// By extension with its dot, in any case.
    pub fn by_extension(extension: &[u8]) -> Option<Self> {
        let mut known = Self::EXTENSIONS.iter();
        known.find(|(_, known)| text::eq_ignore_case(known, extension)).map(|&(kind, _)| kind)
    }

    /// `detectContainer`. The last dot counts, even if it is in the name of a folder.
    pub fn by_path(path: &[u8]) -> Self {
        let dot = path.iter().rposition(|&byte| byte == b'.');
        dot.and_then(|dot| Self::by_extension(&path[dot..])).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_path() {
        assert_eq!(Container::by_path(b"a.b/c.PaA"), Container::Paa);
        assert_eq!(Container::by_path(b"a.dds/c"), Container::Unknown);
        assert_eq!(Container::by_path(b"dds"), Container::Unknown);
        assert_eq!(Container::by_extension(b"dds"), None);
    }
}
