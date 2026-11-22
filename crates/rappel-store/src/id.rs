use std::{
    fmt,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use rustix::{
    io::Errno,
    rand::{GetRandomFlags, getrandom},
};

const VERSION: u128 = 0x4 << 76;
const VERSION_MASK: u128 = 0xf << 76;
const VARIANT: u128 = 0b10 << 62;
const VARIANT_MASK: u128 = 0b11 << 62;

static FALLBACK: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(u128);

impl TabId {
    pub fn new() -> TabId {
        TabId::from_random(random())
    }

    pub(crate) fn from_bytes(bytes: [u8; 16]) -> TabId {
        TabId(u128::from_be_bytes(bytes))
    }

    pub(crate) fn to_bytes(self) -> [u8; 16] {
        self.0.to_be_bytes()
    }

    fn from_random(bits: u128) -> TabId {
        TabId(bits & !VERSION_MASK & !VARIANT_MASK | VERSION | VARIANT)
    }
}

impl Default for TabId {
    fn default() -> Self {
        TabId::new()
    }
}

impl fmt::Display for TabId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = format!("{:032x}", self.0);
        write!(
            f,
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        )
    }
}

fn random() -> u128 {
    let mut bytes = [0; 16];
    loop {
        match getrandom(&mut bytes[..], GetRandomFlags::empty()) {
            Ok(16) => return u128::from_be_bytes(bytes),
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => {
                tracing::warn!(%error, "the kernel gives no random bytes, so the id of a tab comes from the clock");
                return fallback();
            }
        }
    }
}

fn fallback() -> u128 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let count = FALLBACK.fetch_add(1, Ordering::Relaxed);
    now << 64 ^ u128::from(count) ^ u128::from(std::process::id()) << 32
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    // Exercises the ids that tabs get.
    // Simulates a thousand new tabs, and the bits of a UUID of version 4.
    #[test]
    fn gives_every_tab_a_random_uuid() {
        // A thousand ids are all different.
        let ids: HashSet<TabId> = (0..1000).map(|_| TabId::new()).collect();
        assert_eq!(ids.len(), 1000);
        // Every id reads as a UUID of version 4 in the variant of RFC 9562.
        for id in ids.iter().take(10) {
            let text = id.to_string();
            let parts: Vec<&str> = text.split('-').collect();
            let lengths: Vec<usize> = parts.iter().map(|part| part.len()).collect();
            assert_eq!(lengths, [8, 4, 4, 4, 12], "{text}");
            assert!(parts[2].starts_with('4'), "{text}");
            assert!("89ab".contains(&parts[3][..1]), "{text}");
        }
        // The bits that are not random are set whatever the random bits.
        assert_eq!(
            TabId::from_random(0).to_string(),
            "00000000-0000-4000-8000-000000000000"
        );
        assert_eq!(
            TabId::from_random(u128::MAX).to_string(),
            "ffffffff-ffff-4fff-bfff-ffffffffffff"
        );
        // An id survives its bytes.
        let id = TabId::new();
        assert_eq!(TabId::from_bytes(id.to_bytes()), id);
    }

    // Exercises the ids of a kernel that gives no random bytes.
    // Simulates two tabs that open in a row with ids from the clock.
    #[test]
    fn takes_ids_from_the_clock_without_random_bytes() {
        // Two ids in a row differ, and both are UUIDs of version 4.
        let (first, second) = (fallback(), fallback());
        assert_ne!(first, second);
        for bits in [first, second] {
            let text = TabId::from_random(bits).to_string();
            assert_eq!(&text[14..15], "4", "{text}");
        }
    }
}
