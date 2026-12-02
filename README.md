# mini-percent-encoding

Percent-encodes and percent-decodes byte slices according to RFC 3986, with no dependencies beyond `std`.

```rust
use mini_percent_encoding::{decode, encode};

let encoded = encode(b"a b/c");
assert_eq!(encoded, "a%20b%2Fc");

let decoded = decode(&encoded).unwrap();
assert_eq!(decoded, b"a b/c");
```

## Why this exists

The tricky part of percent-encoding is not the escaping rule; it is deciding which bytes are safe. RFC 3986 defines several disjoint safe sets depending on where a byte sits in a URI, and getting the choice wrong produces a string that looks fine but breaks when a URI parser sees it. This crate exposes the raw primitive (`encode_with`) plus two concrete helpers: `encode`, which uses the RFC 3986 `unreserved` set, and `decode`, which accepts any valid triplet. The trade-off is that `encode` is deliberately conservative: it escapes `/`, `:`, `?`, `#`, and everything else outside `unreserved`, so it is correct for a single path segment or query value but not for encoding a whole URI. Callers who need a different safe set use `encode_with`.

## The awkward edge

`decode` rejects a `%` that is not followed by exactly two hexadecimal digits, returning `DecodeError { offset }`. It does *not* treat `+` as a space; that rule belongs to `application/x-www-form-urlencoded`, not RFC 3986. It also does not attempt to validate that the decoded bytes form valid UTF-8, because percent-encoding operates on bytes and callers may legitimately decode binary data.
