//! The reference files the CLI reads (`tools/reference.py` writes them, ENGINE.md, *Validation*),
//! all `.npy`:
//!
//! - `<slice>.tokens.npy`: a slice's token ids, `<i4`, shape `[count]`.
//! - `<dump>.logits.npy`: llama.cpp's logits, `<f4`, shape `[n, vocab]`, row i the logits after
//!   input token i; with `<dump>.inputs.npy` next to it, the `n` input token ids, `<i4`.

use std::fs;

/// A reference dump: the input tokens and llama.cpp's logits after each.
pub struct Dump {
    pub vocab: usize,
    pub tokens: Vec<u32>,
    pub logits: Vec<f32>,
}

impl Dump {
    /// The logits after input token `i`.
    pub fn row(&self, i: usize) -> &[f32] {
        &self.logits[i * self.vocab..(i + 1) * self.vocab]
    }
}

/// Reads `path` (a `.logits.npy`) and the `.inputs.npy` next to it.
pub fn read_dump(path: &str) -> Result<Dump, String> {
    let stem = path
        .strip_suffix(".logits.npy")
        .ok_or_else(|| format!("{path}: a dump's name ends in .logits.npy"))?;
    let (shape, logits) = read::<f32>(path)?;
    let [n, vocab] = shape[..] else {
        return Err(format!("{path}: shape {shape:?}, not [n, vocab]"));
    };
    let inputs = format!("{stem}.inputs.npy");
    let tokens = read_tokens(&inputs)?;
    if tokens.len() != n {
        return Err(format!(
            "{inputs}: {} tokens for {n} rows of logits",
            tokens.len()
        ));
    }
    Ok(Dump {
        vocab,
        tokens,
        logits,
    })
}

/// A 1-D `.npy` of token ids.
pub fn read_tokens(path: &str) -> Result<Vec<u32>, String> {
    let (shape, ids) = read::<i32>(path)?;
    if shape.len() != 1 {
        return Err(format!("{path}: shape {shape:?}, not [count]"));
    }
    ids.into_iter()
        .map(|t| u32::try_from(t).map_err(|_| format!("{path}: negative token id {t}")))
        .collect()
}

/// A C-order `.npy` of `T`: its shape and values.
fn read<T: npyz::Deserialize>(path: &str) -> Result<(Vec<usize>, Vec<T>), String> {
    let err = |e: &dyn std::fmt::Display| format!("{path}: {e}");
    let bytes = fs::read(path).map_err(|e| err(&e))?;
    let npy = npyz::NpyFile::new(&bytes[..]).map_err(|e| err(&e))?;
    if npy.order() != npyz::Order::C {
        return Err(err(&"Fortran order"));
    }
    let shape = npy
        .shape()
        .iter()
        .map(|&d| usize::try_from(d).map_err(|e| err(&e)))
        .collect::<Result<Vec<_>, _>>()?;
    let values = npy.into_vec::<T>().map_err(|e| err(&e))?;
    Ok((shape, values))
}
