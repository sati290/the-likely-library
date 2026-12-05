//! `likely`: the engine's native command line (docs/ENGINE.md, *Crates*, *Validation*).

// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]

mod files;

use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use files::{read_dump, read_tokens};
use likely_engine::gguf::{GGML_TYPE_F32, Gguf, Value, type_name};
use likely_engine::{Engine, Fnv, Forward, Parallel, Reference, Serial};

const USAGE: &str = "\
likely: the Likely Library's engine, natively

  likely info GGUF                      metadata and tensors
  likely logits GGUF X.logits.npy...    run the reference dumps' tokens, compare with llama.cpp
  likely compare A.logits.npy B.logits.npy
                                        compare two dumps (e.g. llama.cpp's Q8_0 and F32 runs)
  likely ppl GGUF SLICE.tokens.npy      bits per token as llama-perplexity computes them
  likely bench GGUF                     ms/token at depths 16, 1024 and 4096
  likely fingerprint GGUF               logit fingerprint over greedy steps from token 0
  likely trace GGUF OUT                 token 0's intermediate tensors, for reference.py trace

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

/// The arguments, or `None` for `--help`.
fn parse() -> Result<Option<Args>, lexopt::Error> {
    use lexopt::prelude::*;
    let mut a = Args {
        pos: vec![],
        threads: 1,
        chunks: 4,
        ctx: 4096,
        steps: None,
        depths: vec![16, 1024, 4096],
    };
    let mut p = lexopt::Parser::from_env();
    while let Some(arg) = p.next()? {
        match arg {
            Long("threads") => a.threads = p.value()?.parse()?,
            Long("chunks") => a.chunks = p.value()?.parse()?,
            Long("ctx") => a.ctx = p.value()?.parse()?,
            Long("steps") => a.steps = Some(p.value()?.parse()?),
            Long("depth") => {
                a.depths = p
                    .value()?
                    .string()?
                    .split(',')
                    .map(|v| v.parse().map_err(|e| format!("{v}: {e}")))
                    .collect::<Result<_, _>>()?
            }
            Short('h') | Long("help") => return Ok(None),
            Value(v) => a.pos.push(v.string()?),
            _ => return Err(arg.unexpected()),
        }
    }
    Ok(Some(a))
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

/// The Q8_0 engine, or the f32 reference path for a GGUF whose token embedding is F32.
fn open<'a>(g: &Gguf<'a>, max_ctx: usize) -> Result<(Box<dyn Forward + 'a>, &'static str), String> {
    let embd = g
        .tensor("token_embd.weight")
        .ok_or("no token_embd.weight")?;
    Ok(if embd.ty == GGML_TYPE_F32 {
        let r = Reference::new(g, max_ctx).map_err(|e| e.to_string())?;
        (Box::new(r), "f32 reference path")
    } else {
        let e = Engine::new(g, max_ctx).map_err(|e| e.to_string())?;
        (Box::new(e), "Q8_0 engine")
    })
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// log-softmax in f64.
fn log_softmax(x: &[f32]) -> Vec<f64> {
    let m = x.iter().fold(f32::NEG_INFINITY, |m, &v| m.max(v)) as f64;
    let s: f64 = x.iter().map(|&v| (v as f64 - m).exp()).sum();
    let ls = s.ln();
    x.iter().map(|&v| v as f64 - m - ls).collect()
}

/// The indices of the `k` largest values (all of them if fewer), largest first.
fn top(x: &[f32], k: usize) -> Vec<usize> {
    let k = k.min(x.len());
    let mut idx: Vec<usize> = (0..x.len()).collect();
    if k == 0 {
        return idx;
    }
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

fn gguf(buf: &[u8]) -> Result<Gguf<'_>, String> {
    Gguf::parse(buf).map_err(|e| e.to_string())
}

fn cmd_info(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = gguf(&buf)?;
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
            v => v.to_string(),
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

/// Every id below the model's vocabulary.
fn check_tokens(path: &str, tokens: &[u32], vocab: usize) -> Result<(), String> {
    match tokens.iter().find(|&&t| t as usize >= vocab) {
        Some(t) => Err(format!(
            "{path}: token {t} is outside the vocabulary ({vocab})"
        )),
        None => Ok(()),
    }
}

fn cmd_logits(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = gguf(&buf)?;
    let par = pool(a.threads);
    let paths = &a.pos[2..];
    let dumps = paths
        .iter()
        .map(|p| read_dump(p))
        .collect::<Result<Vec<_>, _>>()?;
    let max_n = dumps.iter().map(|d| d.tokens.len()).max().unwrap_or(0);
    let (mut m, name) = open(&g, max_n)?;
    let vocab = m.cfg().vocab;
    for (path, d) in paths.iter().zip(&dumps) {
        if d.vocab != vocab {
            return Err(format!(
                "{path}: {} logits per row, the model has {vocab}",
                d.vocab
            ));
        }
        check_tokens(path, &d.tokens, vocab)?;
    }
    println!("{name}, {} thread(s)", par.threads());
    let mut all = Stats::default();
    for (path, d) in paths.iter().zip(&dumps) {
        m.reset();
        let mut s = Stats::default();
        let mut fp = Fnv::default();
        let t0 = Instant::now();
        for (i, &t) in d.tokens.iter().enumerate() {
            let ours = m.step(t, &*par);
            fp.floats(ours);
            s.add(i, d.row(i), ours);
            all.add(i, d.row(i), ours);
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
    if x.vocab != y.vocab {
        return Err(format!(
            "the dumps' vocabularies differ ({} and {})",
            x.vocab, y.vocab
        ));
    }
    let mut s = Stats::default();
    for i in 0..x.tokens.len() {
        s.add(i, x.row(i), y.row(i));
    }
    s.print("first is the reference");
    Ok(())
}

/// llama-perplexity's procedure: chunks of `--ctx` tokens, the first replaced by BOS if the
/// tokenizer adds one (`tokenizer.ggml.add_bos_token`, false if absent), the second half of each
/// chunk scored.
fn cmd_ppl(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = gguf(&buf)?;
    let tokens = read_tokens(&a.pos[2])?;
    let add_bos = matches!(
        g.get("tokenizer.ggml.add_bos_token"),
        Some(Value::Bool(true))
    );
    let bos = match g
        .get("tokenizer.ggml.bos_token_id")
        .and_then(|v| v.as_u64())
    {
        Some(b) => b as u32,
        None if add_bos => return Err("add_bos_token is set but bos_token_id is missing".into()),
        None => 0,
    };
    let par = pool(a.threads);
    let n_ctx = a.ctx;
    if n_ctx < 2 {
        return Err("--ctx must be at least 2".into());
    }
    let (mut m, name) = open(&g, n_ctx)?;
    check_tokens(&a.pos[2], &tokens, m.cfg().vocab)?;
    let chunks = a.chunks.min(tokens.len() / n_ctx);
    let first = n_ctx / 2;
    let (mut nll, mut count) = (0.0f64, 0usize);
    println!(
        "{name}, {} thread(s), {chunks} chunks of {n_ctx}",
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
    let g = gguf(&buf)?;
    let par = pool(a.threads);
    let steps = a.steps.unwrap_or(20);
    let max = a.depths.iter().max().copied().unwrap_or(0) + steps;
    let (mut m, name) = open(&g, max)?;
    println!(
        "{name}, {} thread(s), {steps} steps after each depth",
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

/// Token 0 through the Q8_0 engine, its intermediate tensors into OUT, in order, each as: u32
/// name length, the name (`attn_norm-0`, llama.cpp's), u32 count, the f32s (`tools/reference.py
/// trace` reads it).
fn cmd_trace(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = gguf(&buf)?;
    let mut e = Engine::new(&g, 1).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    e.step_traced(0, &Serial, &mut |name, layer, x| {
        let name = format!("{name}-{layer}");
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend((x.len() as u32).to_le_bytes());
        for v in x {
            out.extend(v.to_le_bytes());
        }
    });
    fs::write(&a.pos[2], &out).map_err(|e| format!("{}: {e}", a.pos[2]))
}

fn cmd_fingerprint(a: &Args) -> Result<(), String> {
    let buf = read(&a.pos[1])?;
    let g = gguf(&buf)?;
    let par = pool(a.threads);
    let steps = a.steps.unwrap_or(4096);
    let (mut m, _) = open(&g, steps)?;
    let (fp, last) = likely_engine::fingerprint(&mut *m, steps, &*par);
    println!(
        "{} steps: fingerprint {:08x} (last token {last})",
        steps, fp.0
    );
    Ok(())
}

fn main() -> ExitCode {
    let a = match parse() {
        Ok(Some(a)) => a,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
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
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
