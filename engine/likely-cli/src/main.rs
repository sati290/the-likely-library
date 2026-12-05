//! `likely`: the engine's native command line (docs/ENGINE.md, *Crates*, *Validation*).

// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]

use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use likely_engine::gguf::{GGML_TYPE_F32, Gguf, Value, type_name};
use likely_engine::reference::Reference;
use likely_engine::{Engine, Fnv, Parallel, Serial};

const USAGE: &str = "\
likely: the Likely Library's engine, natively

  likely info GGUF                      metadata and tensors
  likely logits GGUF REF.logits...      run the reference dumps' tokens, compare with llama.cpp
  likely compare A.logits B.logits      compare two dumps (e.g. llama.cpp's Q8_0 and F32 runs)
  likely ppl GGUF SLICE.tokens          bits per token as llama-perplexity computes them
  likely bench GGUF                     ms/token at depths 16, 1024 and 4096
  likely fingerprint GGUF               logit fingerprint over greedy steps from token 0

Options: --threads N (default 1), --chunks N (ppl, default 4), --ctx N (ppl, default 4096),
--steps N (fingerprint: default 4096; bench: default 20), --depth A,B,... (bench).
A GGUF whose token_embd is F32 runs on the f32 reference path, otherwise on the Q8_0 engine.";

struct Args {
    pos: Vec<String>,
    threads: usize,
    chunks: usize,
    ctx: usize,
    steps: Option<usize>,
    depths: Vec<usize>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        pos: vec![],
        threads: 1,
        chunks: 4,
        ctx: 4096,
        steps: None,
        depths: vec![16, 1024, 4096],
    };
    let mut it = std::env::args().skip(1);
    while let Some(s) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        let num = |v: String| v.parse::<usize>().map_err(|e| format!("{v}: {e}"));
        match s.as_str() {
            "--threads" => a.threads = num(val("--threads")?)?,
            "--chunks" => a.chunks = num(val("--chunks")?)?,
            "--ctx" => a.ctx = num(val("--ctx")?)?,
            "--steps" => a.steps = Some(num(val("--steps")?)?),
            "--depth" => {
                a.depths = val("--depth")?
                    .split(',')
                    .map(|v| num(v.to_string()))
                    .collect::<Result<_, _>>()?
            }
            "-h" | "--help" => return Err(String::new()),
            _ if s.starts_with("--") => return Err(format!("unknown option {s}")),
            _ => a.pos.push(s),
        }
    }
    Ok(a)
}

/// Threads through rayon. Any count gives the same bits (the engine splits only by rows/heads).
struct Pool(rayon::ThreadPool);

impl Parallel for Pool {
    fn threads(&self) -> usize {
        self.0.current_num_threads()
    }
    fn for_each(&self, n: usize, f: &(dyn Fn(usize) + Sync)) {
        use rayon::prelude::*;
        self.0.install(|| (0..n).into_par_iter().for_each(f));
    }
}

fn pool(threads: usize) -> Box<dyn Parallel> {
    if threads <= 1 {
        Box::new(Serial)
    } else {
        Box::new(Pool(
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap(),
        ))
    }
}

/// Either path, behind one interface (one of each exists at a time: no need to box).
#[allow(clippy::large_enum_variant)]
enum Model<'a> {
    Q8(Engine<'a>),
    F32(Reference<'a>),
}

impl<'a> Model<'a> {
    fn new(g: &Gguf<'a>, max_ctx: usize) -> Result<Self, String> {
        let embd = g
            .tensor("token_embd.weight")
            .ok_or("no token_embd.weight")?;
        Ok(if embd.ty == GGML_TYPE_F32 {
            Model::F32(Reference::new(g, max_ctx).map_err(|e| e.to_string())?)
        } else {
            Model::Q8(Engine::new(g, max_ctx).map_err(|e| e.to_string())?)
        })
    }
    fn step(&mut self, t: u32, par: &dyn Parallel) -> &[f32] {
        match self {
            Model::Q8(e) => e.step(t, par),
            Model::F32(r) => r.step(t, par),
        }
    }
    fn reset(&mut self) {
        match self {
            Model::Q8(e) => e.reset(),
            Model::F32(r) => r.reset(),
        }
    }
    fn name(&self) -> &'static str {
        match self {
            Model::Q8(_) => "Q8_0 engine",
            Model::F32(_) => "f32 reference path",
        }
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// A reference dump (`tools/reference.py logits`).
struct Dump {
    vocab: usize,
    tokens: Vec<u32>,
    logits: Vec<f32>,
}

fn read_dump(path: &str) -> Result<Dump, String> {
    let b = read(path)?;
    if &b[..8] != b"LKLOG\0\0\x01" {
        return Err(format!("{path}: not a logits dump"));
    }
    let (n, vocab) = (u32_at(&b, 8) as usize, u32_at(&b, 12) as usize);
    let tokens = (0..n).map(|i| u32_at(&b, 16 + 4 * i)).collect();
    let at = 16 + 4 * n;
    let logits = b[at..at + 4 * n * vocab]
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    Ok(Dump {
        vocab,
        tokens,
        logits,
    })
}

/// (add_bos, bos, tokens) from a `.tokens` file.
fn read_tokens(path: &str) -> Result<(bool, u32, Vec<u32>), String> {
    let b = read(path)?;
    if &b[..8] != b"LKTOK\0\0\x01" {
        return Err(format!("{path}: not a tokens file"));
    }
    let n = u32_at(&b, 8) as usize;
    Ok((
        u32_at(&b, 12) != 0,
        u32_at(&b, 16),
        (0..n).map(|i| u32_at(&b, 20 + 4 * i)).collect(),
    ))
}

/// log-softmax in f64.
fn log_softmax(x: &[f32]) -> Vec<f64> {
    let m = x.iter().fold(f32::NEG_INFINITY, |m, &v| m.max(v)) as f64;
    let s: f64 = x.iter().map(|&v| (v as f64 - m).exp()).sum();
    let ls = s.ln();
    x.iter().map(|&v| v as f64 - m - ls).collect()
}

fn top(x: &[f32], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..x.len()).collect();
    idx.select_nth_unstable_by(k - 1, |&a, &b| x[b].total_cmp(&x[a]));
    idx.truncate(k);
    idx.sort_by(|&a, &b| x[b].total_cmp(&x[a]));
    idx
}

#[derive(Default)]
struct Stats {
    n: usize,
    max_delta: f32,
    sum_delta: f64,
    kl: f64,
    kl_max: f64,
    top1: usize,
    top5: usize,
    /// (position, reference's gap between its two best logits, max |Δ| at that position)
    disagreements: Vec<(usize, f32, f32)>,
}

impl Stats {
    fn add(&mut self, pos: usize, reference: &[f32], ours: &[f32]) {
        let mut md = 0.0f32;
        let mut sd = 0.0f64;
        for (a, b) in reference.iter().zip(ours) {
            let d = (a - b).abs();
            md = md.max(d);
            sd += d as f64;
        }
        self.max_delta = self.max_delta.max(md);
        self.sum_delta += sd / reference.len() as f64;
        let (p, q) = (log_softmax(reference), log_softmax(ours));
        let kl: f64 = p
            .iter()
            .zip(&q)
            .map(|(&lp, &lq)| lp.exp() * (lp - lq))
            .sum();
        self.kl += kl;
        if std::env::var("LIKELY_VERBOSE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .is_some_and(|v| pos < v)
        {
            println!("    pos {pos}: KL {kl:.3e}, max |Δ| {md:.4}");
        }
        self.kl_max = self.kl_max.max(kl);
        let (tr, to) = (top(reference, 5), top(ours, 5));
        if tr[0] == to[0] {
            self.top1 += 1;
        } else {
            self.disagreements
                .push((pos, reference[tr[0]] - reference[tr[1]], md));
        }
        if tr == to {
            self.top5 += 1;
        }
        self.n += 1;
    }

    fn print(&self, label: &str) {
        let n = self.n as f64;
        println!(
            "  {label}: {} positions, max |Δlogit| {:.5}, mean |Δlogit| {:.2e}, KL mean {:.3e} max {:.3e}, \
             top-1 {}/{}, top-5 {}/{}",
            self.n,
            self.max_delta,
            self.sum_delta / n,
            self.kl / n,
            self.kl_max,
            self.top1,
            self.n,
            self.top5,
            self.n
        );
        for &(pos, gap, md) in &self.disagreements {
            // A near-tie: the two runs' logits differ there by more than the reference's margin.
            let verdict = if gap < md {
                "near-tie"
            } else {
                "NOT A NEAR-TIE"
            };
            println!(
                "    top-1 differs at {pos}: reference gap {gap:.5}, |Δ| there {md:.5} ({verdict})"
            );
        }
    }
}

fn cmd_info(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = Gguf::parse(&buf).map_err(|e| e.to_string())?;
    println!(
        "GGUF v{}, {} metadata keys, {} tensors, alignment {}, data at {}",
        g.version,
        g.metadata.len(),
        g.tensors.len(),
        g.alignment,
        g.data_offset
    );
    for (k, v) in &g.metadata {
        let s = match v {
            Value::Str(s) if s.len() > 60 => format!("{:?}…", &s[..s.floor_char_boundary(60)]),
            Value::Str(s) => format!("{s:?}"),
            Value::Array(arr) => format!("[{} × type {}]", arr.len, arr.ty),
            Value::U8(x) => x.to_string(),
            Value::I8(x) => x.to_string(),
            Value::U16(x) => x.to_string(),
            Value::I16(x) => x.to_string(),
            Value::U32(x) => x.to_string(),
            Value::I32(x) => x.to_string(),
            Value::U64(x) => x.to_string(),
            Value::I64(x) => x.to_string(),
            Value::F32(x) => format!("{x:e}"),
            Value::F64(x) => format!("{x:e}"),
            Value::Bool(x) => x.to_string(),
        };
        println!("  {k} ({}) = {s}", v.type_name());
    }
    for t in &g.tensors {
        let dims: Vec<String> = t.dims[..t.n_dims as usize]
            .iter()
            .map(|d| d.to_string())
            .collect();
        println!(
            "  {} {} [{}] at {}",
            t.name,
            type_name(t.ty),
            dims.join(", "),
            t.offset
        );
    }
    let mut by_type = std::collections::BTreeMap::new();
    for t in &g.tensors {
        *by_type.entry(type_name(t.ty)).or_insert(0) += 1;
    }
    println!("{by_type:?}");
    match likely_engine::Config::from_gguf(&g) {
        Ok(c) => println!("{c:?}"),
        Err(e) => println!("not runnable: {e}"),
    }
    Ok(())
}

fn cmd_logits(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = Gguf::parse(&buf).map_err(|e| e.to_string())?;
    let par = pool(a.threads);
    let dumps: Vec<Dump> = a.pos[2..]
        .iter()
        .map(|p| read_dump(p))
        .collect::<Result<_, _>>()?;
    let max_n = dumps.iter().map(|d| d.tokens.len()).max().unwrap_or(0);
    let mut m = Model::new(&g, max_n)?;
    println!("{}, {} thread(s)", m.name(), par.threads());
    let mut all = Stats::default();
    for (path, d) in a.pos[2..].iter().zip(&dumps) {
        m.reset();
        let mut s = Stats::default();
        let mut fp = Fnv::default();
        let t0 = Instant::now();
        for (i, &t) in d.tokens.iter().enumerate() {
            let ours = m.step(t, &*par);
            fp.floats(ours);
            let r = &d.logits[i * d.vocab..(i + 1) * d.vocab];
            s.add(i, r, ours);
            all.add(i, r, ours);
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3 / d.tokens.len() as f64;
        s.print(&format!(
            "{path} ({ms:.1} ms/token, fingerprint {:08x})",
            fp.0
        ));
    }
    all.disagreements.clear();
    if dumps.len() > 1 {
        all.print("all");
    }
    Ok(())
}

fn cmd_compare(a: &Args) -> Result<(), String> {
    let (x, y) = (read_dump(&a.pos[1])?, read_dump(&a.pos[2])?);
    if x.tokens != y.tokens {
        return Err("the dumps ran different tokens".into());
    }
    let mut s = Stats::default();
    for i in 0..x.tokens.len() {
        s.add(
            i,
            &x.logits[i * x.vocab..(i + 1) * x.vocab],
            &y.logits[i * y.vocab..(i + 1) * y.vocab],
        );
    }
    s.print("first is the reference");
    Ok(())
}

fn cmd_ppl(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = Gguf::parse(&buf).map_err(|e| e.to_string())?;
    let (add_bos, bos, tokens) = read_tokens(&a.pos[2])?;
    let par = pool(a.threads);
    let n_ctx = a.ctx;
    let mut m = Model::new(&g, n_ctx)?;
    let chunks = a.chunks.min(tokens.len() / n_ctx);
    let first = n_ctx / 2;
    let (mut nll, mut count) = (0.0f64, 0usize);
    println!(
        "{}, {} thread(s), {chunks} chunks of {n_ctx}",
        m.name(),
        par.threads()
    );
    for c in 0..chunks {
        let t0 = Instant::now();
        m.reset();
        let chunk = &tokens[c * n_ctx..(c + 1) * n_ctx];
        for (j, &t) in chunk.iter().enumerate().take(n_ctx - 1) {
            let t = if j == 0 && add_bos { bos } else { t };
            let logits = m.step(t, &*par);
            if j >= first {
                nll -= log_softmax(logits)[chunk[j + 1] as usize];
                count += 1;
            }
        }
        let ppl = (nll / count as f64).exp();
        println!(
            "  [{}] ppl {ppl:.4}, {:.4} bits/token ({:.1} s)",
            c + 1,
            ppl.log2(),
            t0.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

fn cmd_bench(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = Gguf::parse(&buf).map_err(|e| e.to_string())?;
    let par = pool(a.threads);
    let steps = a.steps.unwrap_or(20);
    let max = a.depths.iter().max().copied().unwrap_or(0) + steps;
    let mut m = Model::new(&g, max)?;
    println!(
        "{}, {} thread(s), {steps} steps after each depth",
        m.name(),
        par.threads()
    );
    for &depth in &a.depths {
        m.reset();
        let mut t = 0u32;
        for _ in 0..depth {
            m.step(t, &*par);
            t = (t + 1) % 1000 + 1; // any tokens: speed doesn't depend on them
        }
        let t0 = Instant::now();
        for _ in 0..steps {
            m.step(t, &*par);
            t = t % 1000 + 1;
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3 / steps as f64;
        println!("  depth {depth}: {ms:.2} ms/token");
    }
    Ok(())
}

/// Debugging: `likely trace GGUF OUT.bin`: token 0's intermediate tensors (name, n, f32s).
fn cmd_trace(a: &Args) -> Result<(), String> {
    use std::sync::Mutex;
    static OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    fn record(name: &str, x: &[f32]) {
        let mut o = OUT.lock().unwrap();
        o.extend((name.len() as u32).to_le_bytes());
        o.extend(name.as_bytes());
        o.extend((x.len() as u32).to_le_bytes());
        for v in x {
            o.extend(v.to_le_bytes());
        }
    }
    let buf = read(&a.pos[1])?;
    let g = Gguf::parse(&buf).map_err(|e| e.to_string())?;
    let mut e = Engine::new(&g, 16).map_err(|e| e.to_string())?;
    e.trace = Some(record);
    e.step(0, &Serial);
    fs::write(&a.pos[2], &*OUT.lock().unwrap()).map_err(|e| e.to_string())
}

fn cmd_fingerprint(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = Gguf::parse(&buf).map_err(|e| e.to_string())?;
    let par = pool(a.threads);
    let steps = a.steps.unwrap_or(4096);
    let mut m = Model::new(&g, steps)?;
    let (fp, last) = fingerprint(&mut m, steps, &*par);
    println!(
        "{} steps: fingerprint {:08x} (last token {last})",
        steps, fp.0
    );
    Ok(())
}

/// Greedy from token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits: the same
/// procedure as the WASM build's `fingerprint` export.
fn fingerprint(m: &mut Model, steps: usize, par: &dyn Parallel) -> (Fnv, u32) {
    let mut fp = Fnv::default();
    let mut t = 0u32;
    for _ in 0..steps {
        let l = m.step(t, par);
        fp.floats(l);
        t = likely_engine::model::argmax(l) as u32;
    }
    (fp, t)
}

fn main() -> ExitCode {
    let a = match parse() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("error: {e}");
            }
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let need = |n: usize| a.pos.len() >= n;
    let r = match a.pos.first().map(String::as_str) {
        Some("info") if need(2) => cmd_info(&a),
        Some("logits") if need(3) => cmd_logits(&a),
        Some("compare") if need(3) => cmd_compare(&a),
        Some("ppl") if need(3) => cmd_ppl(&a),
        Some("bench") if need(2) => cmd_bench(&a),
        Some("fingerprint") if need(2) => cmd_fingerprint(&a),
        Some("trace") if need(3) => cmd_trace(&a),
        _ => Err(USAGE.to_string()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
