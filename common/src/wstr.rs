//! UTF-16 strings for the Win32 API: one conversion for every program (they all used to carry their own copy).
use std::{ffi::OsStr, os::windows::ffi::OsStrExt};

/// `s` as a NUL-terminated UTF-16 buffer, ready for `.as_ptr()` in a `…W` call.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The same for a path or any OS string (keeps what is not valid Unicode, unlike `to_string_lossy`).
pub fn wide_os(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nul_terminated_and_lossless() {
        assert_eq!(wide(""), vec![0]);
        assert_eq!(wide("aé😀"), vec![97, 233, 0xD83D, 0xDE00, 0]);
        assert_eq!(wide_os(std::path::Path::new(r"C:\x")), wide(r"C:\x"));
    }
}
