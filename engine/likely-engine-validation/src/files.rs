//! The files the tools read: a GGUF, streamed in, and the reference files, all `.npy`: a slice's
//! tokens, and dumps of llama.cpp's logits with their input tokens. Written by
//! `tools/reference.py`; layouts in tools/reference.py. The reader takes only what those
//! are: little-endian `<i4` or `<f4`, C order (why not a crate:
//! docs/decisions/0025-own-code-vs-crates.md).

use std::fs;
use std::io::Read;

use likely_engine::{Loader, Model, Sha256};

/// Reads a whole file, its path in the error.
fn read(path: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// A GGUF's model, its file streamed in ([`stream`]).
pub fn model(path: &str) -> Result<Box<dyn Model>, String> {
    stream(path)?.finish().map_err(|e| format!("{path}: {e}"))
}

/// A GGUF's bytes and hash, streamed in ([`stream`]) but not opened: for any GGUF, the ones this
/// engine can't run too.
pub fn gguf(path: &str) -> Result<(Vec<u8>, Sha256), String> {
    stream(path)?
        .finish_bytes()
        .map_err(|e| format!("{path}: {e}"))
}

/// Streams a GGUF into one buffer, hashing it on the way (docs/decisions/0050-load-write-chunks.md), in 1 MiB reads
/// (as `testdata/weights.rs` does), each hashed while still in cache. A pipe or a device has no
/// length up front, so it is read whole first and loaded in one chunk.
fn stream(path: &str) -> Result<Loader, String> {
    let err = |e: &dyn std::fmt::Display| format!("{path}: {e}");
    let mut f = fs::File::open(path).map_err(|e| err(&e))?;
    let meta = f.metadata().map_err(|e| err(&e))?;
    if !meta.is_file() {
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(|e| err(&e))?;
        let mut l = Loader::new(vec![0; bytes.len()]);
        l.write(&bytes).map_err(|e| err(&e))?;
        return Ok(l);
    }
    let len = usize::try_from(meta.len()).map_err(|e| err(&e))?;
    let mut l = Loader::new(vec![0; len]);
    let mut chunk = vec![0; 1 << 20];
    while l.remaining() > 0 {
        let c = &mut chunk[..l.remaining().min(1 << 20)];
        f.read_exact(c).map_err(|e| err(&e))?;
        l.write(c).map_err(|e| err(&e))?;
    }
    if f.read(&mut [0]).map_err(|e| err(&e))? != 0 {
        return Err(err(&"grew while being read"));
    }
    Ok(l)
}

/// A reference dump: the input tokens and llama.cpp's logits after each.
pub struct Dump {
    pub path: String,
    pub vocab: usize,
    pub tokens: Vec<u32>,
    pub logits: Vec<f32>,
}

impl Dump {
    /// The logits after input token `i`.
    pub fn row(&self, i: usize) -> &[f32] {
        &self.logits[i * self.vocab..(i + 1) * self.vocab]
    }

    /// The dump is for a model with this vocabulary.
    pub fn check_vocab(&self, vocab: usize) -> Result<(), String> {
        if self.vocab != vocab {
            return Err(format!(
                "{}: {} logits per row, the model has {vocab}",
                self.path, self.vocab
            ));
        }
        check_tokens(&self.path, &self.tokens, vocab)
    }

    /// The two dumps ran the same tokens over the same vocabulary.
    pub fn check_same_run(&self, other: &Dump) -> Result<(), String> {
        if self.tokens != other.tokens {
            return Err("the dumps ran different tokens".into());
        }
        if self.vocab != other.vocab {
            return Err(format!(
                "the dumps' vocabularies differ ({} and {})",
                self.vocab, other.vocab
            ));
        }
        Ok(())
    }
}

/// Every id below the vocabulary's size.
pub fn check_tokens(path: &str, tokens: &[u32], vocab: usize) -> Result<(), String> {
    match tokens.iter().find(|&&t| t as usize >= vocab) {
        Some(t) => Err(format!(
            "{path}: token {t} is outside the vocabulary ({vocab})"
        )),
        None => Ok(()),
    }
}

/// Reads `path` (a `.logits.npy`) and the `.inputs.npy` next to it.
pub fn read_dump(path: &str) -> Result<Dump, String> {
    let stem = path
        .strip_suffix(".logits.npy")
        .ok_or_else(|| format!("{path}: a dump's name ends in .logits.npy"))?;
    let a = Npy::read(path, "<f4")?;
    let [n, vocab] = a.shape[..] else {
        return Err(format!("{path}: shape {:?}, not [n, vocab]", a.shape));
    };
    if n == 0 || vocab < 2 {
        return Err(format!("{path}: shape [{n}, {vocab}], too small"));
    }
    let inputs = format!("{stem}.inputs.npy");
    let tokens = read_tokens(&inputs)?;
    if tokens.len() != n {
        return Err(format!(
            "{inputs}: {} tokens for {n} rows of logits",
            tokens.len()
        ));
    }
    Ok(Dump {
        path: path.into(),
        vocab,
        tokens,
        logits: a.words().map(f32::from_bits).collect(),
    })
}

/// A 1-D `.npy` of token ids.
pub fn read_tokens(path: &str) -> Result<Vec<u32>, String> {
    let a = Npy::read(path, "<i4")?;
    if a.shape.len() != 1 {
        return Err(format!("{path}: shape {:?}, not [count]", a.shape));
    }
    a.words()
        .map(|w| match w as i32 {
            t if t < 0 => Err(format!("{path}: negative token id {t}")),
            t => Ok(t as u32),
        })
        .collect()
}

/// A C-order `.npy` of 4-byte little-endian values: its shape and raw data.
struct Npy {
    shape: Vec<usize>,
    data: Vec<u8>,
}

impl Npy {
    /// Reads `path`, which must hold `descr` data (`<f4` or `<i4`).
    fn read(path: &str, descr: &str) -> Result<Npy, String> {
        let mut bytes = read(path)?;
        let err = |what: &str| format!("{path}: {what}");
        let (header, at) = split_header(&bytes).ok_or_else(|| err("not an .npy file"))?;
        let field = |key: &str| {
            let at = header.find(&format!("'{key}':"))? + key.len() + 3;
            Some(header[at..].trim_start())
        };
        if !field("descr").is_some_and(|v| v.starts_with(&format!("'{descr}'"))) {
            return Err(err(&format!("not {descr} data")));
        }
        if !field("fortran_order").is_some_and(|v| v.starts_with("False")) {
            return Err(err("not C order"));
        }
        let shape = field("shape")
            .and_then(|v| v.strip_prefix('('))
            .and_then(|v| v.split_once(')'))
            .ok_or_else(|| err("no shape"))?
            .0
            .split(',')
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| d.parse::<usize>().map_err(|_| err("bad shape")))
            .collect::<Result<Vec<_>, _>>()?;
        let len = shape
            .iter()
            .try_fold(4usize, |n, &d| n.checked_mul(d))
            .ok_or_else(|| err("bad shape"))?;
        if bytes.len() - at != len {
            return Err(err(&format!(
                "{} bytes of data for shape {shape:?}",
                bytes.len() - at
            )));
        }
        bytes.drain(..at);
        Ok(Npy { shape, data: bytes })
    }

    fn words(&self) -> impl Iterator<Item = u32> + '_ {
        self.data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| u32::from_le_bytes(b))
    }
}

/// The header dict as text, and where the data starts: magic, version (1.0: a u16 header length;
/// 2.0 and 3.0: u32), then the header.
fn split_header(b: &[u8]) -> Option<(&str, usize)> {
    let v = b.strip_prefix(b"\x93NUMPY")?;
    let (len, at): (usize, usize) = match *v.first()? {
        1 => (
            u16::from_le_bytes(v.get(2..4)?.try_into().ok()?) as usize,
            10,
        ),
        2 | 3 => (
            u32::from_le_bytes(v.get(2..6)?.try_into().ok()?) as usize,
            12,
        ),
        _ => return None,
    };
    let header = std::str::from_utf8(b.get(at..at.checked_add(len)?)?).ok()?;
    Some((header, at + len))
}
