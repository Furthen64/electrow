use crate::json::Value;

pub const MAX_LINK_PAYLOAD_CHARS: usize = 32_768;
pub const MAX_LINK_TEXT_BYTES: usize = 262_144;
pub const MAX_LINK_ELEMENTS: usize = 4096;
pub const MAX_LINK_DICT_ENTRIES: usize = 65_536;

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const LZ_URI: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    TooLarge(String),
    Invalid(String),
}

impl LinkError {
    pub fn code(&self) -> &'static str {
        match self {
            LinkError::TooLarge(_) => "link_too_large",
            LinkError::Invalid(_) => "bad_link",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            LinkError::TooLarge(message) | LinkError::Invalid(message) => message,
        }
    }
}

fn check_payload(payload: &str) -> Result<&[u8], LinkError> {
    if payload.is_empty() {
        return Err(LinkError::Invalid("link payload is empty".to_string()));
    }
    if payload.len() > MAX_LINK_PAYLOAD_CHARS {
        return Err(LinkError::TooLarge(format!(
            "link payload is {} characters; limit is {}",
            payload.len(),
            MAX_LINK_PAYLOAD_CHARS
        )));
    }
    Ok(payload.trim().as_bytes())
}

fn base64url_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

fn lz_value(byte: u8) -> Option<u8> {
    let byte = if byte == b' ' { b'+' } else { byte };
    LZ_URI
        .iter()
        .position(|value| *value == byte)
        .map(|index| index as u8)
}

pub fn encode_electrow_link(text: &str) -> Result<String, LinkError> {
    if text.len() > MAX_LINK_TEXT_BYTES {
        return Err(LinkError::TooLarge(format!(
            "circuit dump is {} bytes; link limit is {} bytes",
            text.len(),
            MAX_LINK_TEXT_BYTES
        )));
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity((bytes.len() * 4) / 3 + 4);
    let mut index = 0;
    while index < bytes.len() {
        let a = bytes[index];
        let b = bytes.get(index + 1).copied().unwrap_or(0);
        let c = bytes.get(index + 2).copied().unwrap_or(0);
        out.push(B64URL[(a >> 2) as usize] as char);
        out.push(B64URL[(((a & 0x03) << 4) | (b >> 4)) as usize] as char);
        if index + 1 < bytes.len() {
            out.push(B64URL[(((b & 0x0f) << 2) | (c >> 6)) as usize] as char);
        }
        if index + 2 < bytes.len() {
            out.push(B64URL[(c & 0x3f) as usize] as char);
        }
        index += 3;
    }
    if out.len() > MAX_LINK_PAYLOAD_CHARS {
        return Err(LinkError::TooLarge(format!(
            "encoded link is {} characters; limit is {}",
            out.len(),
            MAX_LINK_PAYLOAD_CHARS
        )));
    }
    Ok(out)
}

pub fn decode_electrow_link(payload: &str) -> Result<String, LinkError> {
    let bytes = check_payload(payload)?;
    let bytes: Vec<u8> = bytes
        .iter()
        .filter(|byte| **byte != b'=')
        .map(|byte| {
            base64url_value(*byte).ok_or_else(|| {
                LinkError::Invalid(format!("invalid base64url character '{}'", *byte as char))
            })
        })
        .collect::<Result<_, _>>()?;
    if bytes.is_empty() || bytes.len() % 4 == 1 {
        return Err(LinkError::Invalid(
            "invalid base64url link payload".to_string(),
        ));
    }
    let mut decoded = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let a = chunk[0] as u32;
        let b = chunk[1] as u32;
        let c = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        decoded.push(((a << 2) | (b >> 4)) as u8);
        if chunk.len() > 2 {
            decoded.push(((b << 4) | (c >> 2)) as u8);
        }
        if chunk.len() > 3 {
            let d = chunk[3] as u32;
            decoded.push(((c << 6) | d) as u8);
        }
    }
    if decoded.len() > MAX_LINK_TEXT_BYTES {
        return Err(LinkError::TooLarge(format!(
            "decoded link is {} bytes; limit is {} bytes",
            decoded.len(),
            MAX_LINK_TEXT_BYTES
        )));
    }
    String::from_utf8(decoded)
        .map_err(|_| LinkError::Invalid("link payload is not valid UTF-8 text".to_string()))
}

struct BitReader<'a> {
    payload: &'a [u8],
    next: usize,
    value: u8,
    mask: u8,
}

impl<'a> BitReader<'a> {
    fn new(payload: &'a [u8]) -> Result<Self, LinkError> {
        let mut reader = Self {
            payload,
            next: 0,
            value: 0,
            mask: 0,
        };
        reader.value = reader.next_value()?;
        reader.mask = 32;
        Ok(reader)
    }

    fn next_value(&mut self) -> Result<u8, LinkError> {
        if self.next >= self.payload.len() {
            return Err(LinkError::Invalid("truncated compressed link".to_string()));
        }
        let byte = self.payload[self.next];
        self.next += 1;
        lz_value(byte).ok_or_else(|| {
            LinkError::Invalid(format!(
                "invalid compressed-link character '{}'",
                byte as char
            ))
        })
    }

    fn read_bits(&mut self, bits: u8) -> Result<u16, LinkError> {
        let mut out = 0u16;
        let mut power = 1u16;
        for _ in 0..bits {
            if self.mask == 0 {
                self.value = self.next_value()?;
                self.mask = 32;
            }
            if self.value & self.mask != 0 {
                out |= power;
            }
            self.mask >>= 1;
            power <<= 1;
        }
        Ok(out)
    }
}

fn decode_char(bits: u16) -> Result<String, LinkError> {
    if bits > 0x7f {
        return Err(LinkError::Invalid(
            "compressed link contains non-ASCII circuit text".to_string(),
        ));
    }
    Ok((bits as u8 as char).to_string())
}

pub fn decode_ctz_link(payload: &str) -> Result<String, LinkError> {
    let payload = check_payload(payload)?;
    let mut reader = BitReader::new(payload)?;
    let first = match reader.read_bits(2)? {
        0 => decode_char(reader.read_bits(8)?)?,
        1 => decode_char(reader.read_bits(16)?)?,
        2 => return Ok(String::new()),
        _ => unreachable!(),
    };

    let mut dictionary: Vec<String> = vec![
        "0".to_string(),
        "1".to_string(),
        "2".to_string(),
        first.clone(),
    ];
    let mut enlarge_in = 4u32;
    let mut num_bits = 3u8;
    let mut previous = first.clone();
    let mut out = first;

    loop {
        if reader.next >= payload.len() {
            return Err(LinkError::Invalid("truncated compressed link".to_string()));
        }
        let mut code = reader.read_bits(num_bits)? as usize;
        match code {
            0 => {
                dictionary.push(decode_char(reader.read_bits(8)?)?);
                code = dictionary.len() - 1;
                enlarge_in -= 1;
            }
            1 => {
                dictionary.push(decode_char(reader.read_bits(16)?)?);
                code = dictionary.len() - 1;
                enlarge_in -= 1;
            }
            2 => return Ok(out),
            _ => {}
        }
        if enlarge_in == 0 {
            enlarge_in = 1u32 << num_bits;
            num_bits += 1;
        }
        let entry = if code < dictionary.len() && !dictionary[code].is_empty() {
            dictionary[code].clone()
        } else if code == dictionary.len() {
            format!("{}{}", previous, previous.chars().next().unwrap_or(' '))
        } else {
            return Err(LinkError::Invalid(format!(
                "invalid compressed-link dictionary index {code}"
            )));
        };
        out.push_str(&entry);
        if out.len() > MAX_LINK_TEXT_BYTES {
            return Err(LinkError::TooLarge(format!(
                "decoded link is {} bytes; limit is {} bytes",
                out.len(),
                MAX_LINK_TEXT_BYTES
            )));
        }
        if dictionary.len() >= MAX_LINK_DICT_ENTRIES {
            return Err(LinkError::TooLarge(
                "compressed link dictionary is too large".to_string(),
            ));
        }
        let next_entry = format!("{}{}", previous, entry.chars().next().unwrap_or(' '));
        dictionary.push(next_entry);
        enlarge_in -= 1;
        if enlarge_in == 0 {
            enlarge_in = 1u32 << num_bits;
            num_bits += 1;
        }
        previous = entry;
    }
}

pub fn link_error(id: &str, error: &LinkError) -> Value {
    crate::fail(id, error.code(), error.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electrow_link_round_trip() {
        let dump = "$ 1 5.0E-6 10 63 10.0 62\nr 1 0 200 0 0 1000\n";
        let payload = encode_electrow_link(dump).unwrap();
        assert!(payload
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_eq!(decode_electrow_link(&payload).unwrap(), dump);
    }

    #[test]
    fn oversized_electrow_link_is_rejected() {
        let text = "x".repeat(MAX_LINK_TEXT_BYTES + 1);
        assert_eq!(
            encode_electrow_link(&text),
            Err(LinkError::TooLarge(format!(
                "circuit dump is {} bytes; link limit is {} bytes",
                text.len(),
                MAX_LINK_TEXT_BYTES
            )))
        );
    }

    #[test]
    fn invalid_link_payloads_are_rejected() {
        assert!(matches!(
            decode_electrow_link("%not-base64"),
            Err(LinkError::Invalid(_))
        ));
        assert!(matches!(decode_ctz_link("A"), Err(LinkError::Invalid(_))));
        assert!(matches!(
            decode_ctz_link(&"A".repeat(MAX_LINK_PAYLOAD_CHARS + 1)),
            Err(LinkError::TooLarge(_))
        ));
    }

    #[test]
    fn circuitjs_ctz_link_decodes_to_falstad_dump() {
        let payload = "CQAgjCAMB0l3BWcMBMcUHYMGZIA4UA2ATmIxAUgpABZsKBTAWjDACgAncDQkPKlDSr8oySGzTkwPPlTAo8s2iADCAGQDSALgCSAOQBqWle0khBwgUJDYUy9dv1GVKCZHIXwNGubyKw3vaauobG2G5SMgE+0rxgxHY+DiHONJzcvCKxXj5y8OnZ0ebWRXlw6Z5FniJl4kA";
        let dump = decode_ctz_link(payload).unwrap();
        assert!(dump.starts_with("$ "), "unexpected decoded text: {dump:?}");
        assert!(dump.contains("\n"), "expected a multi-line Falstad dump");
        assert!(dump.len() <= MAX_LINK_TEXT_BYTES);
    }
}
