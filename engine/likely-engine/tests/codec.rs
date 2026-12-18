//! The API (`open`, `Model`, `Decoder`, `Encoder`) on the tiny test model, with no download and
//! no `validation` feature: the document rules, round trips, errors, restarts, and that decoders and
//! encoders never affect one another (docs/architecture.md#validation).

use likely_engine::{Address, EOT, End, Error, Fnv, Model, open};

#[path = "../../testdata/codec.rs"]
mod codec;
use codec::{Doc, TEXT, decode, find};

const GGUF: &[u8] = include_bytes!("../../testdata/tiny.gguf");

/// The coder fingerprints of fixed addresses, shared with the app's engine test in Node.
const GOLDEN: &str = include_str!("../../testdata/golden.json");

fn model() -> Box<dyn Model> {
    open(GGUF.to_vec()).unwrap()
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
    let golden: serde_json::Value = serde_json::from_str(GOLDEN).unwrap();
    let docs = golden["documents"].as_array().unwrap();
    let ends: Vec<_> = docs.iter().map(|g| g["end"].as_str().unwrap()).collect();
    assert!(ends.contains(&"eot") && ends.contains(&"cap"), "both ends");
    let m = model();
    let mut dec = m.decoder(golden["cap"].as_u64().unwrap() as usize).unwrap();
    for g in docs {
        let address = g["address"].as_str().unwrap();
        let d = decode(&mut dec, address);
        let end = match d.end {
            End::Eot => "eot",
            End::Cap => "cap",
        };
        assert_eq!(
            (dec.tokens() as u64, end, d.fingerprint.to_string()),
            (
                g["tokens"].as_u64().unwrap(),
                g["end"].as_str().unwrap(),
                g["fingerprint"].as_str().unwrap().to_owned()
            ),
            "{address}"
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

/// A continuation as far from all zeros as it goes.
const ALL_V: &str = "vvvvvvvvvvvv";

#[test]
fn used_characters_decide_the_document() {
    let m = model();
    let mut dec = m.decoder(256).unwrap();
    let mut cut = 0;
    for a in addresses(16, 60) {
        let d = decode(&mut dec, &a);
        let used = dec.used().unwrap().div_ceil(Address::CHAR_BITS) as usize;
        // Past the address, its implicit zeros are used too: nothing to cut.
        if used > a.len() {
            continue;
        }
        cut += 1;
        // Whatever follows the used characters, the document is the same.
        let kept = &a[..used];
        assert_eq!(decode(&mut dec, kept), d, "{a} kept to {used}");
        assert_eq!(decode(&mut dec, &format!("{kept}{ALL_V}")), d, "{a} then v");
        // One fewer, and some continuation leaves the document: all zeros or all v.
        if used > 0 {
            let fewer = &a[..used - 1];
            assert!(
                decode(&mut dec, fewer) != d || decode(&mut dec, &format!("{fewer}{ALL_V}")) != d,
                "{a}: {} characters were enough",
                used - 1
            );
        }
    }
    assert!(cut > 0, "some address longer than it needs");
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
    assert_eq!(open(b"nope".to_vec()).err(), Some(Error::File));
    assert_eq!(
        open(GGUF[..GGUF.len() / 2].to_vec()).err(),
        Some(Error::File)
    );
}

/// A tokenizer the engine can't read: the model doesn't open, in every build (the tools' too).
#[test]
fn unreadable_tokenizer() {
    let mut g = GGUF.to_vec();
    let at = g
        .windows(4)
        .position(|w| w == b"gpt2")
        .expect("tokenizer.ggml.model");
    g[at + 3] = b'3';
    assert_eq!(open(g).err(), Some(Error::Unsupported));
}

/// A model this engine can't run: another architecture's keys.
#[test]
fn unsupported_architecture() {
    let mut g = GGUF.to_vec();
    let at = g
        .windows(5)
        .position(|w| w == b"llama")
        .expect("general.architecture");
    g[at + 4] = b'b';
    assert_eq!(open(g).err(), Some(Error::Unsupported));
}

#[test]
fn bad_address() {
    assert_eq!(Address::parse("abc-w"), Err(Error::Address('w')));
}

/// Starting again part way through drops what was under way: the same as starting fresh.
#[test]
fn restart() {
    let m = model();
    let a = addresses(2, 40);
    let alone = decode(&mut m.decoder(256).unwrap(), &a[1]);
    let mut dec = m.decoder(256).unwrap();
    dec.start(Address::parse(&a[0]).unwrap());
    for _ in 0..3 {
        dec.next().unwrap();
    }
    assert_eq!(decode(&mut dec, &a[1]), alone);

    let found = find(&*m, 256, TEXT, usize::MAX);
    let mut enc = m.encoder(256).unwrap();
    enc.start("Another text, left half done.").unwrap();
    assert_eq!(enc.step(2), None);
    let steps = enc.start(TEXT).unwrap();
    assert_eq!(enc.progress(), (0, steps));
    // A step of 0 is a step of 1.
    assert_eq!(enc.step(0), None);
    assert_eq!(enc.progress(), (1, steps));
    let again = loop {
        if let Some(f) = enc.step(5) {
            break f;
        }
    };
    assert_eq!(again, found);
}

#[test]
fn idle() {
    let m = model();
    let mut dec = m.decoder(16).unwrap();
    assert_eq!(dec.next(), None);
    assert_eq!(
        (dec.end(), dec.shortest(), dec.fingerprint()),
        (None, None, Fnv::default())
    );
    let mut enc = m.encoder(16).unwrap();
    assert_eq!(enc.step(1), None);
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
            if let Some(t) = d.next() {
                g.push(t.id);
                busy = true;
            }
        }
        if found2.is_none() {
            found2 = enc.step(1);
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
            if let Some(f) = enc.step(3) {
                break f;
            }
        }
    });
    assert_eq!(d.join().unwrap(), alone);
    assert_eq!(f.join().unwrap(), found);
}
