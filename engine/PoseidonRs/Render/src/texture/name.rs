use poseidon_core::text;

/// The number of a texture whose name is made of a name, a number and an extension, or -1.
/// `AbstractTextBank::AnimatedNumber`.
///
/// A name without a folder never counts. Without digits between the dots the number is 0.
///
/// DIVERGENCE: a number that does not fit is undefined in C++. It wraps.
pub fn animated_number(name: &[u8]) -> i32 {
    let Some(separator) = last_separator(name) else { return -1 };
    let mut parts = name[separator + 1..].splitn(3, |&byte| byte == b'.').skip(1);
    let (Some(digits), Some(_)) = (parts.next(), parts.next()) else { return -1 };
    if !digits.iter().all(u8::is_ascii_digit) {
        return -1;
    }
    let digit =
        |number: i32, digit: &u8| number.wrapping_mul(10).wrapping_add((digit - b'0').into());
    digits.iter().fold(0, digit)
}

/// `AbstractTextBank::AnimatedName`: what is before the number, with the dot, and what is behind
/// it, with the dot. `None` if there are no two dots.
///
/// DIVERGENCE: C++ crashes if the name has no folder. Here that makes no difference.
pub fn animated_name(name: &[u8]) -> Option<(&[u8], &[u8])> {
    let file = last_separator(name).map_or(0, |separator| separator + 1);
    let dot_after = |start: usize| {
        name[start..].iter().position(|&byte| byte == b'.').map(|position| start + position)
    };
    let number = dot_after(file)? + 1;
    Some((&name[..number], &name[dot_after(number)?..]))
}

/// The surface of a texture: `AbstractTextBank::GetSurface`. The first of `patterns` that matches
/// the name without folder and extension, or else the first that matches "default".
pub fn find_surface(path: &[u8], patterns: &[&[u8]]) -> Option<usize> {
    const LONGEST: usize = 79;

    let name = &path[last_separator(path).map_or(0, |separator| separator + 1)..];
    // First cut, then without what looks like the extension.
    let name = &name[..name.len().min(LONGEST)];
    let name = &name[..name.iter().rposition(|&byte| byte == b'.').unwrap_or(name.len())];
    let find = |name: &[u8]| patterns.iter().position(|pattern| matches_surface(name, pattern));
    find(name).or_else(|| find(b"default"))
}

/// `PatternMatchQM6`: six question marks at the end can also stand for nothing, because of errors
/// in old data.
fn matches_surface(name: &[u8], pattern: &[u8]) -> bool {
    const LONGEST: usize = 255;

    matches(name, pattern)
        || pattern.strip_suffix(b"??????").is_some_and(|short| {
            short.len() == name.len() && short.len() <= LONGEST && matches(name, short)
        })
}

/// `PatternMatch`: `?` is any byte, and `*` is everything from there on, whatever follows it.
/// Upper and lower case differ.
fn matches(name: &[u8], pattern: &[u8]) -> bool {
    let mut name = name.iter();
    for expected in pattern {
        match name.next() {
            // This is first in C++ too, so a `*` in the name stands only for itself.
            Some(byte) if byte == expected => {}
            _ if *expected == b'*' => return true,
            Some(_) if *expected == b'?' => {}
            _ => return false,
        }
    }
    name.next().is_none()
}

/// The files to look for in place of a texture, the first one that exists counts:
/// `ResolveLooseTexturePath`. Empty for a texture that is not replaced.
///
/// Paths are cut after 511 bytes.
pub fn loose_paths(path: &[u8]) -> Vec<Vec<u8>> {
    const LONGEST: usize = 511;

    let ends_with = |extension: &&[u8]| {
        let start = path.len().checked_sub(extension.len());
        start.is_some_and(|start| text::eq_ignore_case(&path[start..], extension))
    };
    let replaced: [&[u8]; 4] = [b".paa", b".pac", b".jpg", b".jpeg"];
    let Some(extension) = replaced.iter().find(|extension| ends_with(extension)) else {
        return Vec::new();
    };
    let stem = &path[..path.len() - extension.len()];
    let with = |extension: &[u8]| {
        let mut path = [stem, extension].concat();
        path.truncate(LONGEST);
        path
    };
    [&b".png"[..], b".tga", b".jpg", b".jpeg"].map(with).to_vec()
}

/// `findLastSep`
pub(super) fn last_separator(path: &[u8]) -> Option<usize> {
    path.iter().rposition(|byte| b"/\\".contains(byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        let cases: [(&[u8], i32); 9] = [
            (b"a\\fire.07.paa", 7),
            (b"a/fire.12.x.paa", 12),
            (b"a/fire..paa", 0),
            (b"fire.07.paa", -1),
            (b"a.01.b/fire.paa", -1),
            (b"a/fire", -1),
            (b"a/fire.1a.paa", -1),
            (b"a/fire.-1.paa", -1),
            (b"a/fire.4294967295.paa", -1),
        ];
        for (name, expected) in cases {
            assert_eq!(animated_number(name), expected, "{}", name.escape_ascii());
        }
    }

    #[test]
    fn names() {
        let expected = Some((&b"a.b\\fire."[..], &b".x.paa"[..]));
        assert_eq!(animated_name(b"a.b\\fire.07.x.paa"), expected);
        assert_eq!(animated_name(b"fire..paa"), Some((&b"fire."[..], &b".paa"[..])));
        assert_eq!(animated_name(b"a.b/fire.paa"), None);
    }

    #[test]
    fn patterns() {
        for (name, pattern, expected) in [
            (&b"road"[..], &b"road"[..], true),
            (b"road", b"Road", false),
            (b"road", b"r??d", true),
            (b"road", b"r*x", true),
            (b"road", b"road*", true),
            (b"road", b"road?", false),
            (b"roads", b"road", false),
            (b"*a", b"*", false),
            (b"road", b"road??????", true),
            (b"road123456", b"road??????", true),
            (b"road1", b"road??????", false),
            (b"road1", b"road?", true),
        ] {
            let pair = (name.escape_ascii(), pattern.escape_ascii());
            assert_eq!(matches_surface(name, pattern), expected, "{} {}", pair.0, pair.1);
        }
    }

    #[test]
    fn surfaces() {
        let patterns = [&b"road*"[..], b"grass", b"defau??"];
        assert_eq!(find_surface(b"x/road.1.paa", &patterns), Some(0));
        assert_eq!(find_surface(b"x\\grass.paa", &patterns), Some(1));
        assert_eq!(find_surface(b"grass.a.paa", &patterns), Some(2));
        assert_eq!(find_surface(b"grass.a.paa", &patterns[..2]), None);
        // The extension is cut off before it can be found.
        let long = [&[b'a'; 76][..], b".paa"].concat();
        assert_eq!(find_surface(&long, &[&[b'a'; 76]]), Some(0));
        let long = [&[b'a'; 80][..], b".paa"].concat();
        assert_eq!(find_surface(&long, &[&[b'a'; 79]]), Some(0));
    }

    #[test]
    fn loose_files() {
        let names = loose_paths(b"a.b\\c.PAA");
        assert_eq!(names, [&b"a.b\\c.png"[..], b"a.b\\c.tga", b"a.b\\c.jpg", b"a.b\\c.jpeg"]);
        assert!(loose_paths(b"a.png").is_empty() && loose_paths(b"paa").is_empty());
        assert_eq!(loose_paths(&[&[b'a'; 510][..], b".pac"].concat())[0].len(), 511);
    }
}
