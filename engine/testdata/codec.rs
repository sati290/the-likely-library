//! Decode and find for the API tests (`#[path]`-included by `codec.rs` on the tiny model and
//! `real.rs` on the real one), checking the document rules on the way.

#![allow(dead_code)] // Each test file uses its own share.

use likely_engine::coder::Address;
use likely_engine::{Decoder, EOT, End, Fnv, Found, Model, Serial};

pub const TEXT: &str =
    "The library holds every text there is, and each one has an address of its own.";

/// A whole decoded document.
#[derive(Debug, PartialEq)]
pub struct Doc {
    pub ids: Vec<u32>,
    pub bytes: Vec<u8>,
    pub end: End,
    pub shortest: Address,
    pub fingerprint: Fnv,
}

pub fn decode(dec: &mut Decoder, address: &str) -> Doc {
    dec.start(Address::parse(address).unwrap());
    let (mut ids, mut bytes) = (vec![], vec![]);
    while let Some(t) = dec.next(&Serial) {
        assert!(t.freq >= 1 && (t.freq as u64) < t.total);
        ids.push(t.id);
        bytes.extend(dec.bytes(t.id));
    }
    assert_eq!(dec.next(&Serial), None, "after the end");
    let end = dec.end().unwrap();
    // End-of-text is returned, and not counted.
    assert_eq!(ids.last() == Some(&EOT), end == End::Eot);
    assert_eq!(dec.tokens(), ids.len() - (end == End::Eot) as usize);
    Doc {
        ids,
        bytes,
        end,
        shortest: dec.shortest().unwrap(),
        fingerprint: dec.fingerprint(),
    }
}

pub fn find(m: &dyn Model, cap: usize, text: &str, chunk: usize) -> Found {
    let mut enc = m.encoder(cap).unwrap();
    let steps = enc.start(text).unwrap();
    for i in 1.. {
        if let Some(f) = enc.step(&Serial, chunk) {
            assert_eq!(enc.progress(), (0, 0), "idle after");
            return f;
        }
        assert_eq!(enc.progress(), (i * chunk, steps));
    }
    unreachable!()
}
