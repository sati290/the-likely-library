//! Token 0's intermediate tensors (docs/architecture.md#validation): ours from the Q8_0 path
//! (`State::step_traced`), llama.cpp's from its eval callback (`tools/reference.py trace`), under
//! llama.cpp's names (`attn_norm-0` … `l_out-29`), compared tensor by tensor.
//!
//! A trace file holds the tensors in order, each as: u32 name length, the name, u32 count, the
//! f32s, all little-endian.

use likely_engine::Model;

/// Tensors by name, in the order they were computed.
pub type Trace = Vec<(String, Vec<f32>)>;

/// Token 0 through `m`; `None` on a path that can't trace (the F32 path).
pub fn run(m: &dyn Model) -> Option<Trace> {
    let mut st = m.state(1);
    let mut t = Trace::new();
    st.step_traced(0, &mut |name, layer, x| {
        t.push((format!("{name}-{layer}"), x.to_vec()));
    })?;
    Some(t)
}

/// A trace file's bytes.
pub fn write(t: &Trace) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, x) in t {
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend((x.len() as u32).to_le_bytes());
        for v in x {
            out.extend(v.to_le_bytes());
        }
    }
    out
}

/// A trace file's tensors.
pub fn read(mut b: &[u8]) -> Result<Trace, String> {
    let mut t = Trace::new();
    while !b.is_empty() {
        let n = u32::from_le_bytes(take(&mut b, 4)?.try_into().unwrap()) as usize;
        let name = std::str::from_utf8(take(&mut b, n)?).map_err(|_| "a name isn't UTF-8")?;
        let k = u32::from_le_bytes(take(&mut b, 4)?.try_into().unwrap()) as usize;
        let x = take(&mut b, k.checked_mul(4).ok_or("truncated")?)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&v| f32::from_le_bytes(v))
            .collect();
        t.push((name.to_owned(), x));
    }
    Ok(t)
}

/// The next `n` bytes of `b`.
fn take<'b>(b: &mut &'b [u8], n: usize) -> Result<&'b [u8], String> {
    if b.len() < n {
        return Err("truncated".into());
    }
    let (head, rest) = b.split_at(n);
    *b = rest;
    Ok(head)
}

/// One tensor compared.
#[derive(Clone, Debug)]
pub struct Diff {
    pub name: String,
    /// max |Δ| / max |x|, x the reference's.
    pub rel: f32,
    /// At a Q8_0 activation (an `attn_norm` or `ffn_norm` output), the first value whose rounding
    /// differs: the reference's and ours, scaled to Q8_0's units, before rounding.
    pub rounding: Option<(f32, f32)>,
}

/// Our tensors against the reference's, in our order (those it lacks skipped), up to the first
/// Q8_0 rounding that differs and then to the end of that layer (`l_out`): from there on the
/// difference spreads.
pub fn compare(reference: &Trace, ours: &Trace) -> Result<Vec<Diff>, String> {
    let mut out = Vec::new();
    let mut flipped = false;
    for (name, x) in ours {
        let Some((_, r)) = reference.iter().find(|(n, _)| n == name) else {
            continue;
        };
        if r.len() != x.len() {
            return Err(format!(
                "{name}: {} values, the reference has {}",
                x.len(),
                r.len()
            ));
        }
        let max = r.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-30);
        let delta = r
            .iter()
            .zip(x)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        let mut d = Diff {
            name: name.clone(),
            rel: delta / max,
            rounding: None,
        };
        if !flipped && (name.starts_with("attn_norm") || name.starts_with("ffn_norm")) {
            let (a, b) = (scaled(r), scaled(x));
            if let Some(i) =
                (0..a.len()).find(|&i| a[i].round_ties_even() != b[i].round_ties_even())
            {
                flipped = true;
                d.rounding = Some((a[i], b[i]));
            }
        }
        out.push(d);
        if flipped && name.starts_with("l_out") {
            break;
        }
    }
    Ok(out)
}

/// Q8_0's x × (1/d), per value before rounding: d = max |x| / 127 over each block of 32.
fn scaled(x: &[f32]) -> Vec<f32> {
    x.chunks(32)
        .flat_map(|b| {
            let d = b.iter().fold(0.0f32, |m, v| m.max(v.abs())) / 127.0;
            let id = if d != 0.0 { 1.0 / d } else { 0.0 };
            b.iter().map(move |v| v * id)
        })
        .collect()
}

/// Two values before rounding sit on either side of the same half, within `1e-3` of it (in Q8_0's
/// units): a rounding that a last-bit difference can flip (docs/research/engine-spike.md#criteria).
pub fn is_near_tie((a, b): (f32, f32)) -> bool {
    let half = a.floor() + 0.5;
    (a - half).abs() < 1e-3 && (b - half).abs() < 1e-3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let t: Trace = vec![("a-0".into(), vec![1.0, -2.5]), ("b-1".into(), vec![])];
        assert_eq!(read(&write(&t)).unwrap(), t);
        let b = write(&t);
        assert_eq!(read(&b[..b.len() - 1]).err().unwrap(), "truncated");
    }

    #[test]
    fn first_rounding() {
        // 127 is the block's max, so the scale is 1: 2.4999 rounds to 2, 2.5002 to 3.
        let mut r = vec![0.0f32; 32];
        r[0] = 127.0;
        r[1] = 2.4999;
        let mut x = r.clone();
        x[1] = 2.5002;
        let t = |v: &Vec<f32>| -> Trace {
            ["attn_norm-0", "l_out-0", "attn_norm-1"]
                .iter()
                .map(|n| (n.to_string(), v.clone()))
                .collect()
        };
        let d = compare(&t(&r), &t(&x)).unwrap();
        // Stops at the end of the layer where it flipped.
        assert_eq!(d.len(), 2);
        let (a, b) = d[0].rounding.unwrap();
        assert!(is_near_tie((a, b)), "{a} {b}");
        assert!(d[0].rel > 0.0 && d[1].rounding.is_none());
        assert!(!is_near_tie((2.4, 2.6)));
        let same = compare(&t(&r), &t(&r)).unwrap();
        assert!(same.len() == 3 && same.iter().all(|d| d.rel == 0.0 && d.rounding.is_none()));
    }
}
