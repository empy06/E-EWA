//! Telling the kinds of `.p3d` model apart: `P3DFormatDetector` in
//! `engine/Poseidon/Asset/Formats/Common/FormatDetector.cpp`.
//!
//! C++ reads the start of a `std::istream` and then moves it back; here the caller passes the
//! bytes, so there is no position to restore.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Signature and version.
const HEADER: usize = 8;

/// Why a model cannot be loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectError {
    CannotOpen,
    TooSmall,
    NoVersion,
    UnsupportedMlod,
    UnsupportedOdol,
    UnknownSignature,
    /// The signature has no printable character at all.
    NotAModel,
}

impl std::fmt::Display for DetectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::CannotOpen => "cannot open file",
            Self::TooSmall => "file too small (less than 4 bytes)",
            Self::NoVersion => "cannot read version field",
            Self::UnsupportedMlod => "unsupported MLOD version (only 1.0 and 1.1 supported)",
            Self::UnsupportedOdol => "unsupported ODOL version (only 7 and 8 supported)",
            Self::UnknownSignature => "unknown format signature",
            Self::NotAModel => "not a valid P3D file (invalid signature)",
        })
    }
}

impl std::error::Error for DetectError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatInfo {
    /// `None` if the file is shorter than that.
    pub signature: Option<[u8; 4]>,
    /// 0 if the file has none.
    pub version: u32,
    /// Without the dot. Not used for the decision.
    pub extension: Vec<u8>,
    /// `None` if the format is supported.
    pub error: Option<DetectError>,
}

impl FormatInfo {
    pub const fn is_supported(&self) -> bool {
        self.error.is_none()
    }

    /// Meaningful for MLOD only.
    pub const fn major_version(&self) -> u8 {
        self.version.to_le_bytes()[1]
    }

    pub const fn minor_version(&self) -> u8 {
        self.version.to_le_bytes()[0]
    }

    /// `1.1` for MLOD, a plain number for the rest.
    pub fn version_string(&self) -> String {
        if self.signature == Some(*b"MLOD") {
            format!("{}.{}", self.major_version(), self.minor_version())
        } else {
            self.version.to_string()
        }
    }
}

/// Look at the start of a model; 8 bytes are enough.
pub fn detect(data: &[u8], extension: &[u8]) -> FormatInfo {
    let word = |at| data.get(at..at + 4).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok());
    let mut info = FormatInfo {
        signature: word(0),
        version: word(4).map_or(0, u32::from_le_bytes),
        extension: extension.to_vec(),
        error: None,
    };
    info.error = match info.signature.as_ref() {
        None => Some(DetectError::TooSmall),
        Some(_) if data.len() < HEADER => Some(DetectError::NoVersion),
        // The upper half of the version is ignored.
        Some(b"MLOD") => (info.major_version() != 1 || info.minor_version() > 1)
            .then_some(DetectError::UnsupportedMlod),
        Some(b"ODOL") => (!matches!(info.version, 7 | 8)).then_some(DetectError::UnsupportedOdol),
        Some(other) if other.iter().any(|b| (b' '..=b'~').contains(b)) => {
            Some(DetectError::UnknownSignature)
        }
        Some(_) => Some(DetectError::NotAModel),
    };
    info
}

/// Look at the start of a file. One that opens but cannot be read counts as empty, which is
/// what C++ makes of a folder on Linux.
pub fn detect_file(path: &Path) -> FormatInfo {
    let extension = extension(path.as_os_str().as_encoded_bytes());
    let Ok(file) = File::open(path) else {
        return FormatInfo {
            signature: None,
            version: 0,
            extension: extension.to_vec(),
            error: Some(DetectError::CannotOpen),
        };
    };
    let mut header = Vec::new();
    // What was read before an error is kept.
    let _ = file.take(HEADER as u64).read_to_end(&mut header);
    detect(&header, extension)
}

/// Everything after the last dot of the whole path, even if that dot is in a folder name.
fn extension(path: &[u8]) -> &[u8] {
    path.iter().rposition(|&b| b == b'.').map_or(&[], |dot| &path[dot + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versioned(signature: &[u8; 4], version: u32) -> FormatInfo {
        detect(&[*signature, version.to_le_bytes()].concat(), b"p3d")
    }

    #[test]
    fn fixtures_are_supported_mlods() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures"));
        for name in [
            "mlod/camera_path_a.p3d",
            "mlod/camera_path_b.p3d",
            "mlod/camera_path_c.p3d",
            "mlod/complex_vehicle_mlod.p3d",
            "p3d/complex_vehicle.p3d",
            "p3d/empty_shape.p3d",
            "p3d/proxy_structure.p3d",
            "p3d/sky_plane.p3d",
        ] {
            let info = detect_file(&root.join(name));
            assert_eq!((info.signature, info.error), (Some(*b"MLOD"), None), "{name}");
            assert_eq!(info.extension, b"p3d");
        }
        let info = detect_file(&root.join("mlod/camera_path_a.p3d"));
        assert_eq!((info.version, info.version_string()), (0x0101, "1.1".into()));
    }

    #[test]
    fn unreadable_files() {
        let info = detect_file(Path::new("nonexistent.p3d"));
        assert_eq!((info.error, &info.extension[..]), (Some(DetectError::CannotOpen), &b"p3d"[..]));
        assert_eq!(detect(b"", b"").error, Some(DetectError::TooSmall));
        assert_eq!(detect(b"ABC", b"").error, Some(DetectError::TooSmall));
        let info = detect(b"MLOD\x01\x01\0", b"");
        assert_eq!((info.version, info.error), (0, Some(DetectError::NoVersion)));
    }

    #[test]
    fn versions() {
        for (signature, version, text, error) in [
            (b"MLOD", 0x0100, "1.0", None),
            (b"MLOD", 0xffff_0101, "1.1", None),
            (b"MLOD", 0x0205, "2.5", Some(DetectError::UnsupportedMlod)),
            (b"MLOD", 0x0102, "1.2", Some(DetectError::UnsupportedMlod)),
            (b"ODOL", 7, "7", None),
            (b"ODOL", 28, "28", Some(DetectError::UnsupportedOdol)),
            (b"UNKN", 1, "1", Some(DetectError::UnknownSignature)),
            (b"\0\x7f\xff\x1f", 1, "1", Some(DetectError::NotAModel)),
        ] {
            let info = versioned(signature, version);
            assert_eq!((info.version_string().as_str(), info.error), (text, error));
            assert_eq!(info.is_supported(), error.is_none());
        }
    }

    #[test]
    fn extensions() {
        for (path, want) in
            [("a.b.P3D", "P3D"), ("a.", ""), ("a", ""), ("d.x/file", "x/file"), (".h", "h")]
        {
            assert_eq!(extension(path.as_bytes()), want.as_bytes());
        }
    }
}
