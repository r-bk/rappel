use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf};

use crate::Progress;

pub fn file_uri(uri: &[u8]) -> Option<(String, PathBuf)> {
    const SCHEME: &[u8] = b"file://";
    if !uri.get(..SCHEME.len())?.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let rest = &uri[SCHEME.len()..];
    let (host, path) = rest.split_at(rest.iter().position(|&b| b == b'/')?);
    let end = path
        .iter()
        .position(|&b| b == b'?' || b == b'#')
        .unwrap_or(path.len());
    let host = percent_decode(host)?;
    let path = percent_decode(&path[..end])?;
    if host.contains(&0) || path.contains(&0) {
        return None;
    }
    let host = String::from_utf8(host).ok()?;
    Some((host, PathBuf::from(OsString::from_vec(path))))
}

pub(crate) fn progress(state: &[u8], value: Option<&[u8]>) -> Option<Option<Progress>> {
    let value = value.and_then(number).map(|value| value.min(100) as u8);
    let state = match state {
        [] => 0,
        state => number(state)?,
    };
    Some(match state {
        0 => None,
        1 => Some(Progress::Normal(value.unwrap_or(0))),
        2 => Some(Progress::Error(value)),
        3 => Some(Progress::Indeterminate),
        4 => Some(Progress::Paused(value)),
        _ => return None,
    })
}

pub(crate) fn number(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(bytes.iter().fold(0u64, |number, &digit| {
        number
            .saturating_mul(10)
            .saturating_add(u64::from(digit - b'0'))
    }))
}

fn percent_decode(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut iter = bytes.iter();
    while let Some(&byte) = iter.next() {
        if byte == b'%' {
            let high = hex_digit(*iter.next()?)?;
            let low = hex_digit(*iter.next()?)?;
            out.push(high << 4 | low);
        } else {
            out.push(byte);
        }
    }
    Some(out)
}

fn hex_digit(byte: u8) -> Option<u8> {
    let digit = char::from(byte).to_digit(16)?;
    u8::try_from(digit).ok()
}

pub fn base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    base64_into(input, &mut out)?;
    Some(out)
}

pub(crate) fn base64_into(input: &[u8], out: &mut Vec<u8>) -> Option<bool> {
    let (quads, rest) = input.as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    out.reserve(quads.len() * 3);
    for (i, quad) in quads.iter().enumerate() {
        let pad = quad.iter().rev().take_while(|&&b| b == b'=').count();
        if pad > 2 || (pad > 0 && i + 1 != quads.len()) {
            return None;
        }
        let mut value = 0u32;
        for &byte in &quad[..4 - pad] {
            value = value << 6 | u32::from(sextet(byte)?);
        }
        value <<= 6 * pad;
        out.extend_from_slice(&value.to_be_bytes()[1..4 - pad]);
    }
    Some(quads.last().is_some_and(|quad| quad[3] == b'='))
}

fn sextet(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}
