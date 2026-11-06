use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf};

pub(crate) fn file_uri(uri: &[u8]) -> Option<(String, PathBuf)> {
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
