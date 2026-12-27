//! Paths that aren't valid Unicode, kept losslessly (variar/klogg#223).
//!
//! Linux allows any bytes but `/` and NUL in a file name, and Windows any
//! UTF-16 units, paired surrogates or not. TOML strings and kloggr's
//! single-instance messages are Unicode, so such paths are written as their
//! raw units instead: bytes on Unix, UTF-16 units on Windows.
//!
//! - In settings files ([`serde`]), a Unicode path is a string as before,
//!   and any other path an array of its units.
//! - In text ([`encode`], [`decode`]), a Unicode path is itself, and any
//!   other `%` followed by its units in hexadecimal, separated by spaces.
//!   An absolute path never starts with `%`.

use std::path::{Path, PathBuf};

/// The raw units of `path`: bytes on Unix, UTF-16 units on Windows.
#[cfg(unix)]
fn units(path: &Path) -> Vec<u16> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str()
        .as_bytes()
        .iter()
        .map(|&b| b.into())
        .collect()
}

#[cfg(windows)]
fn units(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().collect()
}

#[cfg(not(any(unix, windows)))]
fn units(path: &Path) -> Vec<u16> {
    path.to_string_lossy().encode_utf16().collect()
}

/// The path made of `units`, or `None` if they can't be one here (a unit
/// above 255 on Unix).
#[cfg(unix)]
fn from_units(units: &[u16]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let bytes = units
        .iter()
        .map(|&u| u8::try_from(u).ok())
        .collect::<Option<Vec<u8>>>()?;
    Some(std::ffi::OsString::from_vec(bytes).into())
}

#[cfg(windows)]
fn from_units(units: &[u16]) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    Some(std::ffi::OsString::from_wide(units).into())
}

#[cfg(not(any(unix, windows)))]
fn from_units(units: &[u16]) -> Option<PathBuf> {
    String::from_utf16(units).ok().map(PathBuf::from)
}

/// `path` as one line of text, losslessly (see the module documentation).
pub fn encode(path: &Path) -> String {
    match path.to_str() {
        Some(s) => s.to_owned(),
        None => {
            let hex: Vec<String> = units(path).iter().map(|u| format!("{u:x}")).collect();
            format!("%{}", hex.join(" "))
        }
    }
}

/// The path [`encode`] wrote as `text`. `None` for a malformed `%` form.
pub fn decode(text: &str) -> Option<PathBuf> {
    let Some(hex) = text.strip_prefix('%') else {
        return Some(PathBuf::from(text));
    };
    let units = hex
        .split_whitespace()
        .map(|h| u16::from_str_radix(h, 16).ok())
        .collect::<Option<Vec<u16>>>()?;
    from_units(&units)
}

/// `#[serde(with = "raw_path::serde")]` for a `PathBuf` field.
pub mod serde {
    use std::path::{Path, PathBuf};

    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Repr<'a> {
        Text(std::borrow::Cow<'a, str>),
        Units(Vec<u16>),
    }

    pub fn serialize<S: Serializer>(path: &Path, s: S) -> Result<S::Ok, S::Error> {
        match path.to_str() {
            Some(text) => Repr::Text(text.into()),
            None => Repr::Units(super::units(path)),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<PathBuf, D::Error> {
        match Repr::deserialize(d)? {
            Repr::Text(text) => Ok(PathBuf::from(text.into_owned())),
            Repr::Units(units) => super::from_units(&units)
                .ok_or_else(|| D::Error::custom("path units out of range for this platform")),
        }
    }

    /// The same for a `Vec<PathBuf>` field.
    pub mod vec {
        use std::path::PathBuf;

        use serde::{Deserialize, Deserializer, Serialize, Serializer};

        #[derive(Serialize, Deserialize)]
        #[serde(transparent)]
        struct One(#[serde(with = "super")] PathBuf);

        pub fn serialize<S: Serializer>(paths: &[PathBuf], s: S) -> Result<S::Ok, S::Error> {
            s.collect_seq(paths.iter().map(|p| One(p.clone())))
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<PathBuf>, D::Error> {
            Ok(Vec::<One>::deserialize(d)?
                .into_iter()
                .map(|p| p.0)
                .collect())
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A path that isn't valid Unicode.
    pub(crate) fn odd_path() -> PathBuf {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(b"/var/log/caf\xe9.log".to_vec()).into()
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            let mut wide: Vec<u16> = r"C:\logs\a".encode_utf16().collect();
            wide.push(0xD800); // an unpaired surrogate
            std::ffi::OsString::from_wide(&wide).into()
        }
    }

    #[test]
    fn text_round_trip() {
        let odd = odd_path();
        assert!(odd.to_str().is_none());
        let text = encode(&odd);
        assert!(text.starts_with('%') && !text.contains('\n'));
        assert_eq!(decode(&text), Some(odd));
        let plain = PathBuf::from("/var/log/café.log");
        assert_eq!(encode(&plain), "/var/log/café.log");
        assert_eq!(decode("/var/log/café.log"), Some(plain));
        assert_eq!(decode("%zz"), None);
    }

    #[derive(::serde::Serialize, ::serde::Deserialize, PartialEq, Debug)]
    struct S {
        #[serde(with = "super::serde")]
        one: PathBuf,
        #[serde(with = "super::serde::vec")]
        many: Vec<PathBuf>,
    }

    #[test]
    fn toml_round_trip() {
        let s = S {
            one: odd_path(),
            many: vec![PathBuf::from("/a.log"), odd_path()],
        };
        let text = toml::to_string(&s).unwrap();
        assert_eq!(toml::from_str::<S>(&text).unwrap(), s);
        // Unicode paths are written as before.
        let text = "one = \"/a\"\nmany = [\"/b\"]\n";
        let s: S = toml::from_str(text).unwrap();
        assert_eq!(s.one, PathBuf::from("/a"));
        assert_eq!(toml::to_string(&s).unwrap(), text);
    }
}
