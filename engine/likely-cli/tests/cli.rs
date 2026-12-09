//! The `likely` commands: those that run a model on the tiny test model (`testdata/tiny.gguf`,
//! written by `tools/tiny.py`, with llama.cpp's logits from `tools/reference.py tiny`), the others
//! on files written here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh directory for one test's files, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("likely-cli-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}

impl std::ops::Deref for Dir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn likely(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_likely"))
        .args(args)
        .output()
        .unwrap()
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// Fails cleanly: exit code 1 (a panic would be 101) and `want` in stderr.
fn fails_with(out: &Output, want: &str) {
    exits_with(out, 1, want);
}

/// Bad usage: exit code 2, `want` in stderr, then the usage.
fn misused(out: &Output, want: &str) {
    exits_with(out, 2, want);
    assert!(String::from_utf8_lossy(&out.stderr).contains("likely info GGUF"));
}

fn exits_with(out: &Output, code: i32, want: &str) {
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(code), "stderr: {err}");
    assert!(err.contains(want), "stderr {err:?} lacks {want:?}");
}

fn stdout(out: &Output) -> String {
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    s
}

/// Values an `.npy` can hold here: numpy's dtype and the little-endian bytes.
trait Elem: Copy {
    const DESCR: &'static str;
    fn bytes(self) -> [u8; 4];
}
impl Elem for f32 {
    const DESCR: &'static str = "<f4";
    fn bytes(self) -> [u8; 4] {
        self.to_le_bytes()
    }
}
impl Elem for i32 {
    const DESCR: &'static str = "<i4";
    fn bytes(self) -> [u8; 4] {
        self.to_le_bytes()
    }
}

/// An `.npy` (version 1.0) as `numpy.save` writes it.
fn npy<T: Elem>(path: &Path, shape: &[u64], data: &[T]) {
    let dims: Vec<String> = shape.iter().map(|d| d.to_string()).collect();
    let shape = match dims.len() {
        1 => format!("({},)", dims[0]),
        _ => format!("({})", dims.join(", ")),
    };
    let mut header = format!(
        "{{'descr': '{}', 'fortran_order': False, 'shape': {shape}, }}",
        T::DESCR
    );
    while (10 + header.len() + 1) % 64 != 0 {
        header.push(' ');
    }
    header.push('\n');
    let mut out = b"\x93NUMPY\x01\x00".to_vec();
    out.extend((header.len() as u16).to_le_bytes());
    out.extend(header.as_bytes());
    for &x in data {
        out.extend(x.bytes());
    }
    fs::write(path, out).unwrap();
}

/// A dump `<stem>.logits.npy` with its `.inputs.npy`.
fn dump(d: &Path, stem: &str, tokens: &[i32], logits: &[f32]) -> PathBuf {
    let n = tokens.len() as u64;
    let vocab = logits.len() as u64 / n.max(1);
    npy(&d.join(format!("{stem}.inputs.npy")), &[n], tokens);
    let p = d.join(format!("{stem}.logits.npy"));
    npy(&p, &[n, vocab], logits);
    p
}

/// A small GGUF: metadata of each kind the CLI prints, one F32 tensor, no model.
fn small_gguf() -> Vec<u8> {
    fn s(out: &mut Vec<u8>, x: &str) {
        out.extend((x.len() as u64).to_le_bytes());
        out.extend(x.as_bytes());
    }
    let mut f = vec![];
    f.extend(b"GGUF");
    f.extend(3u32.to_le_bytes());
    f.extend(1u64.to_le_bytes()); // tensors
    f.extend(3u64.to_le_bytes()); // metadata
    s(&mut f, "general.architecture");
    f.extend(8u32.to_le_bytes());
    s(&mut f, "llama");
    s(&mut f, "llama.block_count");
    f.extend(4u32.to_le_bytes());
    f.extend(2u32.to_le_bytes());
    s(&mut f, "tokens");
    f.extend(9u32.to_le_bytes());
    f.extend(8u32.to_le_bytes());
    f.extend(2u64.to_le_bytes());
    s(&mut f, "a");
    s(&mut f, "bc");
    s(&mut f, "t");
    f.extend(2u32.to_le_bytes()); // dims
    f.extend(2u64.to_le_bytes());
    f.extend(3u64.to_le_bytes());
    f.extend(0u32.to_le_bytes()); // F32
    f.extend(0u64.to_le_bytes()); // offset
    while f.len() % 32 != 0 {
        f.push(0);
    }
    for i in 0..6 {
        f.extend((i as f32).to_le_bytes());
    }
    f
}

#[test]
fn help_and_usage() {
    let out = likely(&["--help"]);
    assert!(stdout(&out).contains("likely info GGUF"));
    misused(&likely(&[]), "error: no command");
    misused(&likely(&["nope"]), "error: unknown command 'nope'");
    misused(&likely(&["info"]), "error: info takes 1 arguments, not 0");
    misused(&likely(&["--bogus"]), "error: invalid option '--bogus'");
    misused(&likely(&["bench", "x", "--steps", "two"]), "error:");
    // Unquoted text would lose its other words: extra arguments are an error.
    misused(
        &likely(&["encode", "x", "two", "words"]),
        "error: encode takes 1 to 2 arguments, not 3",
    );
    // An option the command doesn't use.
    misused(
        &likely(&["encode", "x", "a", "--tokens"]),
        "error: encode takes no --tokens",
    );
}

#[test]
fn info() {
    let d = Dir::new("info");
    let g = d.join("small.gguf");
    fs::write(&g, small_gguf()).unwrap();
    let out = stdout(&likely(&["info", path(&g)]));
    for want in [
        "GGUF v3, 3 metadata keys, 1 tensors",
        "general.architecture (str) = \"llama\"",
        "llama.block_count (u32) = 2",
        "tokens (array) = [2 × str]",
        "t F32 [2, 3] at 192",
        "not runnable: missing llama.embedding_length",
    ] {
        assert!(out.contains(want), "{out}\nlacks {want:?}");
    }
}

#[test]
fn bad_gguf() {
    let d = Dir::new("bad-gguf");
    let g = d.join("short.gguf");
    let full = small_gguf();
    fs::write(&g, &full[..40]).unwrap();
    fails_with(&likely(&["info", path(&g)]), "file truncated");
    fs::write(&g, b"nope").unwrap();
    fails_with(&likely(&["info", path(&g)]), "not a GGUF file");
    fails_with(
        &likely(&["info", path(&d.join("missing.gguf"))]),
        "missing.gguf",
    );
}

#[test]
fn compare() {
    let d = Dir::new("compare");
    let tokens = [0, 5, 7];
    let a = dump(
        &d,
        "a",
        &tokens,
        &[1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 3.0, 2.9],
    );
    let b = dump(
        &d,
        "b",
        &tokens,
        &[1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 2.9, 3.0],
    );
    let same = stdout(&likely(&["compare", path(&a), path(&a)]));
    assert!(same.contains("max |Δlogit| 0.00000"), "{same}");
    assert!(same.contains("top-1 3/3, top-5 3/3"), "{same}");
    let diff = stdout(&likely(&["compare", path(&a), path(&b)]));
    assert!(diff.contains("top-1 2/3"), "{diff}");
    assert!(
        diff.contains("top-1 differs at 2: reference gap 0.10000, |Δ| there 0.10000"),
        "{diff}"
    );
}

#[test]
fn bad_dumps() {
    let d = Dir::new("bad-dumps");
    let a = dump(&d, "a", &[1, 2], &[0.0; 8]);
    // Different input tokens.
    let b = dump(&d, "b", &[1, 3], &[0.0; 8]);
    fails_with(
        &likely(&["compare", path(&a), path(&b)]),
        "the dumps ran different tokens",
    );
    // Not named as a dump.
    let plain = d.join("plain.npy");
    npy(&plain, &[2, 4], &[0.0f32; 8]);
    fails_with(
        &likely(&["compare", path(&plain), path(&a)]),
        "a dump's name ends in .logits.npy",
    );
    // Logits stored as integers.
    let ints = d.join("ints.logits.npy");
    npy(&ints, &[2, 4], &[0i32; 8]);
    npy(&d.join("ints.inputs.npy"), &[2], &[1i32, 2]);
    fails_with(
        &likely(&["compare", path(&ints), path(&a)]),
        "ints.logits.npy",
    );
    // One-dimensional logits.
    let flat = d.join("flat.logits.npy");
    npy(&flat, &[8], &[0.0f32; 8]);
    npy(&d.join("flat.inputs.npy"), &[2], &[1i32, 2]);
    fails_with(
        &likely(&["compare", path(&flat), path(&a)]),
        "not [n, vocab]",
    );
    // Too few inputs for the rows of logits.
    let short = dump(&d, "short", &[1, 2], &[0.0; 8]);
    npy(&d.join("short.inputs.npy"), &[1], &[1i32]);
    fails_with(
        &likely(&["compare", path(&short), path(&a)]),
        "1 tokens for 2 rows",
    );
    // A negative token id.
    let neg = dump(&d, "neg", &[1, -2], &[0.0; 8]);
    fails_with(
        &likely(&["compare", path(&neg), path(&a)]),
        "negative token id -2",
    );
    // No rows.
    let empty = dump(&d, "empty", &[], &[]);
    fails_with(&likely(&["compare", path(&empty), path(&a)]), "too small");
    // Not an .npy file at all, and a truncated one.
    let junk = d.join("junk.logits.npy");
    fs::write(&junk, b"\x93NUMPY junk").unwrap();
    npy(&d.join("junk.inputs.npy"), &[2], &[1i32, 2]);
    fails_with(
        &likely(&["compare", path(&junk), path(&a)]),
        "junk.logits.npy",
    );
    let bytes = fs::read(&a).unwrap();
    let cut = d.join("cut.logits.npy");
    fs::write(&cut, &bytes[..bytes.len() - 4]).unwrap();
    npy(&d.join("cut.inputs.npy"), &[2], &[1i32, 2]);
    fails_with(
        &likely(&["compare", path(&cut), path(&a)]),
        "cut.logits.npy",
    );
}

/// A file in `engine/testdata/`.
fn testdata(name: &str) -> String {
    format!("{}/../testdata/{name}", env!("CARGO_MANIFEST_DIR"))
}

const TINY: &str = "tiny.gguf";
/// llama.cpp's logits on the tiny model, 32 positions; `.inputs.npy` next to it.
const TINY_DUMP: &str = "tiny.n32.logits.npy";
const TINY_INPUTS: &str = "tiny.n32.inputs.npy";

#[path = "../../testdata/npy.rs"]
mod npy;

fn read_testdata(name: &str) -> Vec<u8> {
    fs::read(testdata(name)).unwrap()
}

#[test]
fn logits() {
    let out = stdout(&likely(&["logits", &testdata(TINY), &testdata(TINY_DUMP)]));
    for want in [
        "Q8_0 path\n",
        "): 32 positions",
        "top-1 32/32, top-5 32/32",
        // Measured: 1e-6 or less; reported to 5 places.
        "max |Δlogit| 0.0000",
    ] {
        assert!(out.contains(want), "{out}\nlacks {want:?}");
    }
    // The engine's own logits' fingerprint, 8 hex digits.
    let fp = out.split("fingerprint ").nth(1).unwrap_or_default();
    assert_eq!(fp.find(')'), Some(8), "{out}");
    // A dump for another vocabulary.
    let d = Dir::new("logits");
    let other = dump(&d, "other", &[0, 1], &[0.0; 8]);
    fails_with(
        &likely(&["logits", &testdata(TINY), path(&other)]),
        "4 logits per row, the model has 300",
    );
}

/// `ppl` against the same procedure on llama.cpp's logits: chunks of 32 (one, the dump's inputs),
/// no BOS (the tiny model, as SmolLM2, doesn't add one), the second half scored.
#[test]
fn ppl() {
    let inputs = npy::i32s(&read_testdata(TINY_INPUTS));
    let logits = npy::f32s(&read_testdata(TINY_DUMP));
    let (n, vocab) = (inputs.len(), logits.len() / inputs.len());
    let (mut nll, mut count) = (0.0f64, 0);
    for j in n / 2..n - 1 {
        count += 1;
        let row = &logits[j * vocab..(j + 1) * vocab];
        let m = row.iter().fold(f32::NEG_INFINITY, |m, &v| m.max(v)) as f64;
        let lse = m + row.iter().map(|&v| (v as f64 - m).exp()).sum::<f64>().ln();
        nll += lse - row[inputs[j + 1] as usize] as f64;
    }
    let want = nll / count as f64 / std::f64::consts::LN_2;
    let out = stdout(&likely(&[
        "ppl",
        &testdata(TINY),
        &testdata(TINY_INPUTS),
        "--ctx",
        "32",
    ]));
    assert!(out.contains("1 chunks of 32"), "{out}");
    let bits: f64 = out
        .split(" bits/token")
        .next()
        .and_then(|s| s.rsplit(", ").next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no bits/token in {out}"));
    assert!((bits - want).abs() < 1e-3, "{bits} vs llama.cpp's {want}");
    // Shorter chunks: as many as the tokens fill.
    let out = stdout(&likely(&[
        "ppl",
        &testdata(TINY),
        &testdata(TINY_INPUTS),
        "--ctx",
        "8",
        "--chunks",
        "9",
    ]));
    assert!(
        out.contains("4 chunks of 8") && out.contains("[4] ppl"),
        "{out}"
    );
    fails_with(
        // 2 would score no token: a NaN.
        &likely(&["ppl", &testdata(TINY), &testdata(TINY_INPUTS), "--ctx", "2"]),
        "--ctx must be at least 3",
    );
}

#[test]
fn bench() {
    // Past the vocabulary's size in tokens: the bench's tokens stay in it.
    let out = stdout(&likely(&[
        "bench",
        &testdata(TINY),
        "--depth",
        "2,400",
        "--steps",
        "3",
        "--batch",
        "1,2",
    ]));
    for want in [
        "3 steps after each depth",
        "depth 2, batch 1: ",
        "depth 2, batch 2: ",
        "depth 400, batch 2: ",
    ] {
        assert!(out.contains(want), "{out}\nlacks {want:?}");
    }
    fails_with(
        &likely(&["bench", &testdata(TINY), "--batch", "0"]),
        "--batch: at least 1",
    );
}

#[test]
fn fingerprint() {
    // The golden value is checked by the engine's test (likely-engine/tests/tiny.rs); here, the
    // output's form.
    let out = stdout(&likely(&["fingerprint", &testdata(TINY), "--steps", "256"]));
    let fp = out
        .strip_prefix("256 steps: fingerprint ")
        .unwrap_or_default();
    assert!(
        fp.find(' ') == Some(8) && fp.contains("(last token "),
        "{out}"
    );
}

#[test]
fn trace() {
    let d = Dir::new("trace");
    let out = d.join("token0.trace");
    stdout(&likely(&["trace", &testdata(TINY), path(&out)]));
    let data = fs::read(&out).unwrap();
    let u32_at = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    let mut tensors = vec![];
    let mut i = 0;
    while i < data.len() {
        let n = u32_at(i);
        let name = std::str::from_utf8(&data[i + 4..i + 4 + n])
            .unwrap()
            .to_owned();
        let count = u32_at(i + 4 + n);
        i += 8 + n + 4 * count;
        tensors.push((name, count));
    }
    assert_eq!(i, data.len());
    // Each layer's tensors under llama.cpp's names, all 64 wide but V (one KV head of 32).
    let names = [
        "attn_norm",
        "Qcur",
        "Vcur",
        "kqv_out",
        "attn_out",
        "ffn_inp",
        "ffn_norm",
        "ffn_gate",
        "ffn_up",
        "ffn_swiglu",
        "ffn_out",
        "l_out",
    ];
    let want: Vec<(String, usize)> = (0..2)
        .flat_map(|l| {
            names
                .iter()
                .map(move |n| (format!("{n}-{l}"), if *n == "Vcur" { 32 } else { 64 }))
        })
        .collect();
    assert_eq!(tensors, want);
}

/// `decode` and `encode` round-trip; the summary on stderr. The library's own tests are in
/// `likely-engine/tests/library.rs`.
#[test]
fn decode_and_encode() {
    let g = testdata(TINY);
    let text = "The library holds every text.";
    let out = likely(&["encode", &g, text]);
    let address = stdout(&out).trim().to_string();
    assert!(!address.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("-bit address"));
    // From stdin, the same.
    let mut child = Command::new(env!("CARGO_BIN_EXE_likely"))
        .args(["encode", &g])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), text.as_bytes()).unwrap();
    assert_eq!(stdout(&child.wait_with_output().unwrap()).trim(), address);

    let out = likely(&["decode", &g, &address]);
    assert_eq!(stdout(&out), text);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("ended by end-of-text")
            && err.contains(&format!("shortest address \"{address}\"")),
        "{err}"
    );
    // One line per token: id, bits, escaped bytes; end-of-text last.
    let lines = stdout(&likely(&["decode", &g, &address, "--tokens"]));
    let last = lines.lines().last().unwrap();
    assert!(last.starts_with("0\t") && last.ends_with('\t'), "{last:?}");
    // The cap.
    let out = likely(&["decode", &g, "vutsrq", "--cap", "3"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("3 tokens"));
    assert!(String::from_utf8_lossy(&out.stderr).contains("ended by the cap"));
}

#[test]
fn bad_decode_and_encode() {
    let g = testdata(TINY);
    fails_with(
        &likely(&["decode", &g, "xyz"]),
        "\"x\" is not an address character",
    );
    misused(&likely(&["decode", &g]), "likely decode GGUF ADDRESS");
    fails_with(&likely(&["decode", &g, "a", "--cap", "0"]), "token cap");
    fails_with(&likely(&["encode", &g, "a", "--cap", "9000"]), "token cap");
    fails_with(
        &likely(&["encode", &g, "The library holds", "--cap", "2"]),
        "a document holds at most 2",
    );
}
