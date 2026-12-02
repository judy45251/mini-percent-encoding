//! Percent-encoding for arbitrary byte sequences per RFC 3986.
//!
//! This crate deliberately does not own a notion of "URI component". RFC 3986
//! defines three disjoint sets of characters that are safe in different
//! positions (unreserved, sub-delims, and a handful of pchar extras). Callers
//! who know their context should pass a predicate; callers who do not are
//! better served by the two concrete helpers [`encode`] and [`decode`], which
//! implement the common "encode everything that is not unreserved" rule and
//! its inverse.

use std::fmt::Write as _;

/// Encodes `input` as a percent-encoded string.
///
/// Every byte for which `safe` returns `false` is replaced by `%` followed by
/// two uppercase hexadecimal digits. Bytes for which `safe` returns `true` are
/// copied through unchanged. This is the primitive; the `encode` function below
/// supplies the usual RFC 3986 unreserved-character predicate.
pub fn encode_with<F>(input: &[u8], safe: F) -> String
where
    F: Fn(u8) -> bool,
{
    // Worst case is 3 bytes per input byte, so reserving up front avoids
    // repeated reallocation for large inputs without over-allocating much.
    let mut out = String::with_capacity(input.len() * 3);
    for &b in input {
        if safe(b) {
            out.push(b as char);
        } else {
            // write! into a String cannot fail, so the unwrap is unreachable.
            write!(out, "%{:02X}", b).expect("writing to a String never fails");
        }
    }
    out
}

/// Encodes `input` using the RFC 3986 `unreserved` set as the safe set.
///
/// `unreserved = ALPHA / DIGIT / "-" / "." / "_" / "~"`. Everything else,
/// including `/` and `:`, is escaped. This is the right default for encoding a
/// single path segment or query value, but it is *not* correct for encoding an
/// entire URI, because it will escape the structural delimiters.
pub fn encode(input: &[u8]) -> String {
    encode_with(input, is_unreserved)
}

/// Decodes a percent-encoded string back into bytes.
///
/// Returns `Err` if the input contains a `%` that is not followed by two
/// hexadecimal digits. The error carries the byte offset of the offending `%`
/// so callers can report a useful position. `+` is *not* treated as a space;
/// that convention belongs to `application/x-www-form-urlencoded`, not RFC 3986.
pub fn decode(input: &str) -> Result<Vec<u8>, DecodeError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(DecodeError { offset: i });
                }
                let hi = hex_val(bytes[i + 1]).ok_or(DecodeError { offset: i })?;
                let lo = hex_val(bytes[i + 2]).ok_or(DecodeError { offset: i })?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    Ok(out)
}

/// Error returned by [`decode`] when the input is not valid percent-encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    /// Byte offset of the `%` that could not be decoded.
    pub offset: usize,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid percent-encoding at byte {}", self.offset)
    }
}

impl std::error::Error for DecodeError {}

/// Returns `true` for RFC 3986 `unreserved` bytes.
///
/// This is public because callers composing their own safe set (for example,
/// adding `/` when encoding a whole path) will usually want to start from the
/// unreserved set rather than re-deriving it.
pub fn is_unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~')
}

/// Maps an ASCII hex digit to its value, or `None` if it is not a hex digit.
///
/// Both uppercase and lowercase are accepted, as required by RFC 3986 section
/// 2.1: "...the hexadecimal digits ... MAY be either uppercase or lowercase".
fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_unreserved_unchanged() {
        let input = b"abcXYZ019-._~";
        assert_eq!(encode(input), "abcXYZ019-._~");
    }

    #[test]
    fn encodes_reserved_and_space() {
        assert_eq!(encode(b"a b/c?d=e&f"), "a%20b%2Fc%3Fd%3De%26f");
    }

    #[test]
    fn encodes_uppercase_hex() {
        // 0xAB must be %AB, not %ab.
        assert_eq!(encode(&[0xAB]), "%AB");
    }

    #[test]
    fn encodes_empty_input() {
        assert_eq!(encode(b""), "");
    }

    #[test]
    fn encode_with_custom_safe_set() {
        // Treat '/' as safe, as a path encoder would.
        let safe = |b: u8| is_unreserved(b) || b == b'/';
        assert_eq!(encode_with(b"a/b c", safe), "a/b%20c");
    }

    #[test]
    fn decodes_plain_ascii() {
        assert_eq!(decode("hello").unwrap(), b"hello");
    }

    #[test]
    fn decodes_percent_triplets() {
        assert_eq!(decode("a%20b%2Fc").unwrap(), b"a b/c");
    }

    #[test]
    fn decodes_lowercase_hex() {
        assert_eq!(decode("%2f").unwrap(), b"/");
    }

    #[test]
    fn decodes_empty_string() {
        assert_eq!(decode("").unwrap(), b"");
    }

    #[test]
    fn decode_rejects_truncated_triplet() {
        // "%2" has only one hex digit after the percent.
        let err = decode("%2").unwrap_err();
        assert_eq!(err.offset, 0);
    }

    #[test]
    fn decode_rejects_non_hex_digit() {
        let err = decode("%zz").unwrap_err();
        assert_eq!(err.offset, 0);
    }

    #[test]
    fn decode_reports_offset_of_bad_percent() {
        // The bad triplet starts at byte 3.
        let err = decode("ab%g0").unwrap_err();
        assert_eq!(err.offset, 2);
    }

    #[test]
    fn decode_does_not_treat_plus_as_space() {
        // RFC 3986 has no notion of '+'; only form encoding does.
        assert_eq!(decode("a+b").unwrap(), b"a+b");
    }

    #[test]
    fn round_trips_arbitrary_bytes() {
        let input: Vec<u8> = (0u8..=255).collect();
        let encoded = encode(&input);
        assert_eq!(decode(&encoded).unwrap(), input);
    }

    #[test]
    fn round_trips_utf8_text() {
        let text = "café — 100% ✓";
        let encoded = encode(text.as_bytes());
        assert_eq!(decode(&encoded).unwrap(), text.as_bytes());
    }
}
