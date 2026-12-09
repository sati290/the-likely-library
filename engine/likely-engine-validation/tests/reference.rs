//! The engine against llama.cpp: the spike's criteria 1–3 (docs/research/engine-spike.md#criteria)
//! on fewer tokens, as regression tests (docs/architecture.md#validation). Local only (`test =
//! false`: run with `--test reference`), since they need what only exists locally: llama.cpp's
//! dumps and traces (`tools/reference.py tokens`, `logits`, `trace`) in `.cache/reference/` or
//! `$LIKELY_REFERENCE`, and the F32 GGUF (`tools/weights.py build`) in `.cache/weights/` or
//! `$LIKELY_GGUF_F32`.

use std::path::PathBuf;
use std::sync::OnceLock;

use likely_engine::gguf::Gguf;
use likely_engine::{Model, open};
use likely_engine_validation::compare::Stats;
use likely_engine_validation::files::{Dump, load, read_dump, read_tokens};
use likely_engine_validation::ppl::Perplexity;
use likely_engine_validation::trace;

#[path = "../../testdata/weights.rs"]
mod weights;

const SLICES: [&str; 3] = ["wiki", "fiction", "code"];
const F32: &str = "SmolLM2-135M-F32";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A file in the reference folder; one that's missing fails with the command that makes it.
fn reference(name: &str) -> String {
    let dir = std::env::var_os("LIKELY_REFERENCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join(".cache/reference"));
    let p = dir.join(name);
    assert!(
        p.exists(),
        "{}: missing; `python tools/reference.py tokens`, `logits` and `trace` make the reference files",
        p.display()
    );
    p.to_string_lossy().into_owned()
}

/// llama.cpp's dump of `slice` on a GGUF (`<name>@<first 8 hex digits of its hash>`).
fn dump(gguf: &str, slice: &str) -> Dump {
    let tag = format!("{gguf}@{}", &weights::pinned_sha256(gguf)[..8]);
    read_dump(&reference(&format!("{tag}.{slice}.n512.logits.npy"))).unwrap()
}

fn q8() -> Box<dyn Model<'static>> {
    open(weights::gguf()).unwrap()
}

/// The F32 GGUF, its hash checked.
fn f32_gguf() -> &'static [u8] {
    static B: OnceLock<Vec<u8>> = OnceLock::new();
    B.get_or_init(|| {
        let path = std::env::var_os("LIKELY_GGUF_F32")
            .map(PathBuf::from)
            .unwrap_or_else(|| root().join(format!(".cache/weights/{F32}.gguf")));
        let path = path.to_string_lossy();
        let l =
            load(&path).unwrap_or_else(|e| panic!("{e}; `python tools/weights.py build` makes it"));
        assert_eq!(l.sha256_hex(), weights::pinned_sha256(F32), "{path}");
        l.bytes
    })
}

/// Our logits for a dump's first `n` inputs against its own.
fn against(m: &dyn Model, d: &Dump, n: usize, s: &mut Stats) {
    d.check_vocab(m.cfg().vocab).unwrap();
    let mut st = m.state(n);
    for (i, &t) in d.tokens[..n].iter().enumerate() {
        s.add(i, d.row(i), st.step(t));
    }
}

/// Criterion 1, the architecture: our F32 path against llama.cpp's F32 run, 128 positions per
/// slice from token 0. Top-1 differs only at near-ties, and |Δlogit| stays at the level of float
/// summation order (measured: 4e-4 over 512 positions).
#[test]
fn f32_path_matches_llama_cpp() {
    let m = open(f32_gguf()).unwrap();
    assert_eq!(m.name(), "F32");
    let mut s = Stats::default();
    for slice in SLICES {
        against(&*m, &dump(F32, slice), 128, &mut s);
    }
    assert!(s.only_near_ties(), "{:?}", s.disagreements);
    assert!(s.max_delta <= 1e-3, "max |Δlogit| {}", s.max_delta);
}

/// Criterion 2, the quantization, over the dumps (512 positions per slice): our KL to llama.cpp's
/// F32 run no larger than llama.cpp's own Q8_0 run's, within 10% (measured: 5.61e-3 against
/// 5.73e-3); top-1 differs from llama.cpp's Q8_0 run only at near-ties.
#[test]
fn q8_path_matches_llama_cpp() {
    let m = q8();
    let (mut ours_f32, mut ours_q8, mut llama) = Default::default();
    for slice in SLICES {
        let (f, q) = (dump(F32, slice), dump("SmolLM2-135M-Q8_0", slice));
        f.check_same_run(&q).unwrap();
        q.check_vocab(m.cfg().vocab).unwrap();
        let n = q.tokens.len();
        let mut st = m.state(n);
        for (i, &t) in q.tokens.iter().enumerate() {
            let x = st.step(t);
            Stats::add(&mut ours_f32, i, f.row(i), x);
            Stats::add(&mut ours_q8, i, q.row(i), x);
            Stats::add(&mut llama, i, f.row(i), q.row(i));
        }
    }
    let (ours, theirs) = (ours_f32.kl_mean(), llama.kl_mean());
    assert!(
        ours <= 1.1 * theirs,
        "KL to F32: ours {ours:.3e}, llama.cpp Q8_0's {theirs:.3e}"
    );
    assert!(ours_q8.only_near_ties(), "{:?}", ours_q8.disagreements);
}

/// Criterion 2 on token 0: every tensor agrees with llama.cpp's at the level of float summation
/// order (measured: ~2e-7) up to the first Q8_0 activation rounding that differs, and that one is
/// a near-tie (measured: 16.500292 against 16.499857, layer 3's FFN input).
#[test]
fn token0_trace_matches_llama_cpp() {
    let llama = trace::read(&std::fs::read(reference("token0.llama.trace")).unwrap()).unwrap();
    let ours = trace::run(&*q8()).unwrap();
    let diffs = trace::compare(&llama, &ours).unwrap();
    assert!(diffs.len() > 10, "only {} tensors in common", diffs.len());
    for d in &diffs {
        assert!(
            d.rel <= 1e-6,
            "{}: max |Δ| / max |x| = {:.1e}",
            d.name,
            d.rel
        );
        if let Some(r) = d.rounding {
            assert!(
                trace::is_near_tie(r),
                "{}: rounding {r:?} isn't a near-tie",
                d.name
            );
            break;
        }
    }
}

/// llama-perplexity's running estimate after the first chunk of 4,096 per slice: v1.1.1, Q8_0 KV
/// cache, KV rotation off (`.cache/spike/llama-ppl-norot.<slice>.log`, `[1]`).
const LLAMA_PPL: [(&str, f64); 3] = [("wiki", 14.8083), ("fiction", 14.2237), ("code", 4.0822)];

/// Criterion 3, bits per token: `ppl` within 0.005 bits/token of llama-perplexity's, per slice,
/// on the same chunk (for scale, a Q8_0 instead of an f16 KV cache costs 0.002).
#[test]
fn bits_per_token_match_llama_cpp() {
    let buf = weights::gguf();
    let (m, g) = (q8(), Gguf::parse(buf).unwrap());
    for (slice, llama) in LLAMA_PPL {
        let path = reference(&format!("{slice}.tokens.npy"));
        let tokens = read_tokens(&path).unwrap();
        let mut p = Perplexity::new(&*m, &g, &path, &tokens, 4096).unwrap();
        assert!(
            p.chunks() >= 1,
            "{path}: {} tokens, fewer than a chunk",
            tokens.len()
        );
        let ours = p.next_chunk();
        let d = (ours.log2() - llama.log2()).abs();
        assert!(
            d <= 0.005,
            "{slice}: ppl {ours:.4} vs llama.cpp's {llama}, {d:.4} bits/token apart"
        );
    }
}
