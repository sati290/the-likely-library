//! The API (`open`, `Model`, `Decoder`, `Encoder`) on the tiny test model, with no download and
//! no `validation` feature: the document rules, round trips, errors, and that decoders and
//! encoders never affect one another (DESIGN-ENGINE.md, *Validation*).

use likely_engine::coder::Address;
use likely_engine::{Decoder, EOT, End, Error, Fnv, Found, Model, Serial, open};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");
const TEXT: &str = "The library holds every text there is, and each one has an address of its own.";

/// The coder fingerprints of two fixed addresses (one ends at end-of-text, one at a cap of 256):
/// change only with the engine's numerics, the coder or the tiny model (DESIGN-ENGINE.md, *Validation*).
const GOLDEN: [(&str, usize, u32); 2] = [
    ("abc", 185, 0x207d_84c7),
    ("vutsrqponmlkjihgfedcba9876543210", 256, 0xc7e0_1dbc),
];

fn model() -> Box<dyn Model<'static>> {
    open(GGUF).unwrap()
}

/// A whole decoded document.
#[derive(Debug, PartialEq)]
struct Doc {
    ids: Vec<u32>,
    bytes: Vec<u8>,
    end: End,
    shortest: Address,
    fingerprint: Fnv,
}

fn decode(dec: &mut Decoder, address: &str) -> Doc {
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

fn find(m: &dyn Model, cap: usize, text: &str, chunk: usize) -> Found {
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

/// Addresses from an LCG's high bits, as base32.
fn addresses(n: usize, chars: usize) -> Vec<String> {
    let mut x = 7u32;
    (0..n)
        .map(|_| {
            (0..chars)
                .map(|_| {
                    x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    char::from_digit((x >> 16) % 32, 32).unwrap()
                })
                .collect()
        })
        .collect()
}

#[test]
fn golden_fingerprints() {
    let m = model();
    let mut dec = m.decoder(256).unwrap();
    for (address, tokens, fp) in GOLDEN {
        let d = decode(&mut dec, address);
        assert_eq!(
            (dec.tokens(), d.fingerprint.0),
            (tokens, fp),
            "{address}: {} tokens, {}",
            dec.tokens(),
            d.fingerprint
        );
    }
}

#[test]
fn shortest_address_decodes_the_same() {
    let m = model();
    let mut dec = m.decoder(256).unwrap();
    for a in addresses(8, 40) {
        let d = decode(&mut dec, &a);
        assert_eq!(decode(&mut dec, &d.shortest.to_string()), d, "{a}");
        // Appended zeros change nothing.
        assert_eq!(decode(&mut dec, &format!("{a}000")), d, "{a}000");
    }
}

#[test]
fn find_then_open() {
    let m = model();
    let found = find(&*m, 256, TEXT, usize::MAX);
    assert!(!found.dropped);
    let d = decode(&mut m.decoder(256).unwrap(), &found.address.to_string());
    assert_eq!(d.bytes, TEXT.as_bytes());
    // The merges were used, and end-of-text follows the text's tokens.
    assert!(found.tokens < TEXT.len(), "{} tokens", found.tokens);
    assert_eq!(d.ids.len(), found.tokens + 1);
    assert_eq!(d.end, End::Eot);
    // Find encodes what decoding walks: its address is the document's shortest.
    assert_eq!(d.shortest, found.address);
}

#[test]
fn find_in_any_chunks() {
    let m = model();
    let want = find(&*m, 256, TEXT, usize::MAX);
    for chunk in [1, 2, 3, 7, 64] {
        assert_eq!(find(&*m, 256, TEXT, chunk), want, "chunks of {chunk}");
    }
}

#[test]
fn empty() {
    let m = model();
    let found = find(&*m, 256, "", 1);
    assert_eq!(
        (found.address.to_string(), found.tokens),
        (String::new(), 0)
    );
    let d = decode(&mut m.decoder(256).unwrap(), "");
    assert_eq!((d.ids, d.end), (vec![EOT], End::Eot));
    assert_eq!(d.shortest.to_string(), "");
}

#[test]
fn cap() {
    let m = model();
    // The text's tokens: what start counts, less the end-of-text below the cap.
    let n = m.encoder(256).unwrap().start(TEXT).unwrap() - 1;
    // Exactly at the cap: no end-of-text, and the document stops there.
    let found = find(&*m, n, TEXT, 5);
    let d = decode(&mut m.decoder(n).unwrap(), &found.address.to_string());
    assert_eq!(
        (d.ids.len(), d.bytes, d.end),
        (n, TEXT.as_bytes().to_vec(), End::Cap)
    );
    assert_eq!(d.shortest, found.address);
    // One token over.
    let mut enc = m.encoder(n - 1).unwrap();
    assert_eq!(enc.cap(), n - 1);
    assert_eq!(enc.start(TEXT), Err(Error::TooLong { tokens: n }));
    assert_eq!(enc.progress(), (0, 0), "idle after");
    // Random documents stop at the cap.
    let mut dec = m.decoder(4).unwrap();
    for a in addresses(4, 40) {
        let d = decode(&mut dec, &a);
        assert!(d.ids.len() <= 4 && (d.end == End::Cap) == (d.ids.len() == 4 && d.ids[3] != EOT));
    }
}

#[test]
fn bad_cap() {
    let m = model();
    assert_eq!(m.decoder(0).err(), Some(Error::Cap));
    assert_eq!(m.encoder(0).err(), Some(Error::Cap));
    assert!(m.decoder(8192).is_ok());
    assert_eq!(m.decoder(8193).err(), Some(Error::Cap));
    assert_eq!(m.encoder(8193).err(), Some(Error::Cap));
}

#[test]
fn bad_file() {
    assert_eq!(open(b"nope").err(), Some(Error::File));
    assert_eq!(open(&GGUF[..GGUF.len() / 2]).err(), Some(Error::File));
}

#[test]
fn idle() {
    let m = model();
    let mut dec = m.decoder(16).unwrap();
    assert_eq!(dec.next(&Serial), None);
    assert_eq!(
        (dec.end(), dec.shortest(), dec.fingerprint()),
        (None, None, Fnv::default())
    );
    let mut enc = m.encoder(16).unwrap();
    assert_eq!(enc.step(&Serial, 1), None);
    assert_eq!(enc.progress(), (0, 0));
}

/// Decoders and encoders stepped in turn give what each gives alone.
#[test]
fn interleaved() {
    let m = model();
    let addrs = addresses(2, 40);
    let alone: Vec<Doc> = addrs
        .iter()
        .map(|a| decode(&mut m.decoder(256).unwrap(), a))
        .collect();
    let found = find(&*m, 256, TEXT, usize::MAX);

    let mut decs = [m.decoder(256).unwrap(), m.decoder(256).unwrap()];
    let mut got = [vec![], vec![]];
    for (d, a) in decs.iter_mut().zip(&addrs) {
        d.start(Address::parse(a).unwrap());
    }
    let mut enc = m.encoder(256).unwrap();
    enc.start(TEXT).unwrap();
    let mut found2 = None;
    loop {
        let mut busy = false;
        for (d, g) in decs.iter_mut().zip(&mut got) {
            if let Some(t) = d.next(&Serial) {
                g.push(t.id);
                busy = true;
            }
        }
        if found2.is_none() {
            found2 = enc.step(&Serial, 1);
            busy = true;
        }
        if !busy {
            break;
        }
    }
    for i in 0..2 {
        assert_eq!(got[i], alone[i].ids);
        assert_eq!(decs[i].fingerprint(), alone[i].fingerprint);
        assert_eq!(decs[i].shortest().unwrap(), alone[i].shortest);
    }
    assert_eq!(found2.unwrap(), found);
}

/// A decoder and an encoder moved to two threads after their model is gone: each owns what it
/// uses.
#[cfg(not(target_family = "wasm"))]
#[test]
fn threads() {
    let m = model();
    let a = addresses(1, 40).remove(0);
    let alone = decode(&mut m.decoder(256).unwrap(), &a);
    let found = find(&*m, 256, TEXT, usize::MAX);
    let mut dec = m.decoder(256).unwrap();
    let mut enc = m.encoder(256).unwrap();
    drop(m);
    let d = std::thread::spawn(move || decode(&mut dec, &a));
    let f = std::thread::spawn(move || {
        enc.start(TEXT).unwrap();
        loop {
            if let Some(f) = enc.step(&Serial, 3) {
                break f;
            }
        }
    });
    assert_eq!(d.join().unwrap(), alone);
    assert_eq!(f.join().unwrap(), found);
}
