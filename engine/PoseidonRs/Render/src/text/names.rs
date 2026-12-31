/// `FindFontMapping`: the first prefix that the name of a font starts with, or else the name
/// without its language. Both are in lower case.
pub fn find_font(name: &[u8], prefixes: &[&[u8]]) -> Option<usize> {
    let find = |name: &[u8]| prefixes.iter().position(|prefix| name.starts_with(prefix));
    find(name).or_else(|| {
        let languages = [&b"cz_"[..], b"ru_", b"pl_"];
        find(languages.iter().find_map(|language| name.strip_prefix(*language))?)
    })
}

/// `ResolveMappedFontPath`: the files that can be the font, the best one first.
pub fn font_paths(path: &[u8]) -> [Vec<u8>; 3] {
    const LONGEST: usize = 255;
    let last = |separator| path.iter().rposition(|&byte| byte == separator);
    let name = &path[last(b'\\').or_else(|| last(b'/')).map_or(0, |separator| separator + 1)..];
    let mut in_fonts = [b"Fonts\\", name].concat();
    in_fonts.truncate(LONGEST);
    [path.to_vec(), in_fonts, name.to_vec()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts() {
        let prefixes = [&b"cwrbody"[..], b"cwr", b"ru_audrey", b"audrey"];
        let find = |name: &str| find_font(name.as_bytes(), &prefixes);
        assert_eq!(
            (find("cwrbodyb24"), find("cwrtitle"), find("cwr")),
            (Some(0), Some(1), Some(1))
        );
        assert_eq!(
            (find("cz_cwrbody"), find("ru_audreys"), find("pl_audrey")),
            (Some(0), Some(2), Some(3))
        );
        assert_eq!(
            (find("ru_cz_cwr"), find("de_cwr"), find("ru_"), find("")),
            (None, None, None, None)
        );
    }

    #[test]
    fn paths() {
        let names =
            |path: &str| font_paths(path.as_bytes()).map(|path| String::from_utf8(path).unwrap());
        assert_eq!(names("a/b\\c.ttf"), ["a/b\\c.ttf", "Fonts\\c.ttf", "c.ttf"]);
        assert_eq!(names("a\\b/c.ttf")[2], "b/c.ttf");
        assert_eq!(names("a/c.ttf")[1], "Fonts\\c.ttf");
        assert_eq!(names("c.ttf")[2], "c.ttf");
        let long = names(&"x".repeat(300));
        assert_eq!((long[1].len(), long[2].len()), (255, 300));
    }
}
