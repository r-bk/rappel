const START: &[u8] = b"\x1b[200~";
const END: &[u8] = b"\x1b[201~";
const SPACED: &[u8] = &[
    0x00, 0x03, 0x04, 0x05, 0x08, 0x0f, 0x11, 0x12, 0x13, 0x15, 0x16, 0x17, 0x1a, 0x1b, 0x1c, 0x7f,
];

pub(crate) fn encode(text: &str, bracketed: bool, out: &mut Vec<u8>) {
    if bracketed {
        out.extend_from_slice(START);
    }
    out.extend(text.bytes().map(|byte| match byte {
        0x00..=0x1f | 0x7f if SPACED.contains(&byte) => b' ',
        b'\n' if !bracketed => b'\r',
        _ => byte,
    }));
    if bracketed {
        out.extend_from_slice(END);
    }
}
