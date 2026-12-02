//! Standard base64 (RFC 4648, with padding): the journal keeps raw bytes in JSON lines, and Ogg files
//! hold their pictures this way. Decoding is strict apart from a missing padding.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn encode(bytes: &[u8]) -> String {
  let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
  for chunk in bytes.chunks(3) {
    let n = chunk.iter().fold(0u32, |n, &b| (n << 8) | u32::from(b)) << (8 * (3 - chunk.len()));
    for i in 0..4 {
      if i <= chunk.len() {
        out.push(ALPHABET[(n >> (18 - 6 * i)) as usize & 63] as char);
      } else {
        out.push('=');
      }
    }
  }
  out
}

/// `None` when `text` is not base64.
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
  let body = text.trim_end_matches('=');
  if text.len() - body.len() > 2 || body.len() % 4 == 1 {
    return None;
  }
  let mut out = Vec::with_capacity(body.len() / 4 * 3 + 2);
  for chunk in body.as_bytes().chunks(4) {
    let mut n = 0u32;
    for &c in chunk {
      let v = match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
      };
      n = (n << 6) | u32::from(v);
    }
    n <<= 6 * (4 - chunk.len());
    out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
  }
  Some(out)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_rfc_vectors_round_trip() {
    let vectors = [
      ("", ""),
      ("f", "Zg=="),
      ("fo", "Zm8="),
      ("foo", "Zm9v"),
      ("foob", "Zm9vYg=="),
      ("fooba", "Zm9vYmE="),
      ("foobar", "Zm9vYmFy"),
    ];
    for (plain, coded) in vectors {
      assert_eq!(encode(plain.as_bytes()), coded);
      assert_eq!(decode(coded).unwrap(), plain.as_bytes());
    }
    let every: Vec<u8> = (0..=255).collect();
    assert_eq!(decode(&encode(&every)).unwrap(), every);
    assert_eq!(decode("Zg").unwrap(), b"f", "a missing padding is read");
  }

  #[test]
  fn anything_else_is_refused() {
    for bad in ["A", "Zg=a", "Zm 9v", "====", "Zm9v\n"] {
      assert!(decode(bad).is_none(), "{bad:?}");
    }
  }
}
