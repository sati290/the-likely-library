//! `likely`: the engine's native command line (docs/spec/engine.md#crates, docs/spec/validation.md).

// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]
#![forbid(unsafe_code)]

mod files;

use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use files::{check_tokens, load, read_dump, read_tokens};
use likely_engine::coder::Address;
use likely_engine::gguf::{Gguf, Value, type_name};
use likely_engine::{CAP, End, Error, Fnv, Model, Parallel, Serial};

const USAGE: &str = "\
likely: the Likely Library's engine, natively

  likely info GGUF                      SHA-256, metadata and tensors
  likely logits GGUF X.logits.npy...    run the reference dumps' tokens, compare with llama.cpp
  likely compare A.logits.npy B.logits.npy
                                        compare two dumps (e.g. llama.cpp's Q8_0 and F32 runs)
  likely ppl GGUF SLICE.tokens.npy      bits per token as llama-perplexity computes them
  likely bench GGUF                     ms/token at depths 16, 1024 and 4076 (--batch: batched)
  likely fingerprint GGUF               logit fingerprint over greedy steps from token 0
  likely trace GGUF OUT                 token 0's intermediate tensors, for reference.py trace
  likely decode GGUF ADDRESS            the document at an address, to stdout
  likely encode GGUF [TEXT]             the address of a text (or of stdin)

Options: --threads N (default 1), --chunks N (ppl, default 4), --ctx N (ppl, default 4096),
--steps N (fingerprint: default 4096; bench: default 20), --depth A,B,... (bench),
--batch A,B,... (bench: tokens per forward pass, default 1),
--cap N (decode, encode: the token cap, default 4096), --tokens (decode: one line per token).
decode and encode report tokens, bits, the shortest address and the fingerprint on stderr.
A GGUF whose token_embd is F32 runs on the F32 path, otherwise on the Q8_0 path.";

struct Args {
    pos: Vec<String>,
    threads: usize,
    chunks: usize,
    ctx: usize,
    steps: Option<usize>,
    depths: Vec<usize>,
    batches: Vec<usize>,
    cap: usize,
    tokens: bool,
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
        depths: vec![16, 1024, 4076],
        batches: vec![1],
        cap: CAP,
        tokens: false,
    };
    let mut p = lexopt::Parser::from_env();
    while let Some(arg) = p.next()? {
        match arg {
            Long("threads") => a.threads = p.value()?.parse()?,
            Long("chunks") => a.chunks = p.value()?.parse()?,
            Long("ctx") => a.ctx = p.value()?.parse()?,
            Long("steps") => a.steps = Some(p.value()?.parse()?),
            Long("cap") => a.cap = p.value()?.parse()?,
            Long("tokens") => a.tokens = true,
            Long("depth") => a.depths = list(p.value()?.string()?)?,
            Long("batch") => a.batches = list(p.value()?.string()?)?,
            Short('h') | Long("help") => return Ok(None),
            Value(v) => a.pos.push(v.string()?),
            _ => return Err(arg.unexpected()),
        }
    }
    Ok(Some(a))
}

/// A comma-separated list of numbers.
fn list(s: String) -> Result<Vec<usize>, String> {
    s.split(',')
        .map(|v| v.parse().map_err(|e| format!("{v}: {e}")))
        .collect()
}

/// Threads through rayon. Any count gives the same bits (the engine splits only by rows/heads).
struct Pool(rayon::ThreadPool);

impl Parallel for Pool {
    fn threads(&self) -> usize {
        self.0.current_num_threads()
    }
    fn for_each(
        &self,
        parts: &mut [&mut [f32]],
        per: usize,
        f: &(dyn Fn(usize, &mut [&mut [f32]]) + Sync),
    ) {
        use rayon::prelude::*;
        self.0.install(|| {
            parts
                .par_chunks_mut(per)
                .enumerate()
                .for_each(|(j, p)| f(j, p))
        });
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

/// The model in a GGUF file's bytes ([`likely_engine::open`]).
fn open(buf: &[u8]) -> Result<Box<dyn Model<'_> + '_>, String> {
    likely_engine::open(buf).map_err(|e| e.to_string())
}

/// log-softmax in f64.
fn log_softmax(x: &[f32]) -> Vec<f64> {
    let m = x.iter().fold(f32::NEG_INFINITY, |m, &v| m.max(v)) as f64;
    let s: f64 = x.iter().map(|&v| (v as f64 - m).exp()).sum();
    let ls = s.ln();
    x.iter().map(|&v| v as f64 - m - ls).collect()
}

/// The indices of the `k` largest values (all of them if fewer; at least one), largest first.
fn top(x: &[f32], k: usize) -> Vec<usize> {
    let k = k.min(x.len());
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
    let l = load(&a.pos[1])?;
    println!("SHA-256 {}", l.sha256_hex());
    let buf = l.bytes;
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

fn cmd_logits(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let par = pool(a.threads);
    let dumps = a.pos[2..]
        .iter()
        .map(|p| read_dump(p))
        .collect::<Result<Vec<_>, _>>()?;
    let max_n = dumps.iter().map(|d| d.tokens.len()).max().unwrap_or(0);
    let m = open(&buf)?;
    let mut st = m.state(max_n);
    for d in &dumps {
        d.check_vocab(m.cfg().vocab)?;
    }
    println!("{} path, {} thread(s)", m.name(), par.threads());
    let mut all = Stats::default();
    for d in &dumps {
        st.reset();
        let mut s = Stats::default();
        let mut fp = Fnv::default();
        let t0 = Instant::now();
        for (i, &t) in d.tokens.iter().enumerate() {
            let ours = st.step(t, &*par);
            fp.floats(ours);
            s.add(i, d.row(i), ours);
            all.add(i, d.row(i), ours);
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3 / d.tokens.len() as f64;
        s.print(&format!("{} ({ms:.1} ms/token, fingerprint {fp})", d.path));
    }
    all.disagreements.clear();
    if dumps.len() > 1 {
        all.print("all");
    }
    Ok(())
}

fn cmd_compare(a: &Args) -> Result<(), String> {
    let (x, y) = (read_dump(&a.pos[1])?, read_dump(&a.pos[2])?);
    x.check_same_run(&y)?;
    let mut s = Stats::default();
    for i in 0..x.tokens.len() {
        s.add(i, x.row(i), y.row(i));
    }
    s.print("first is the reference");
    Ok(())
}

/// llama-perplexity's procedure: chunks of `--ctx` tokens, the first replaced by BOS if the
/// tokenizer adds one (`tokenizer.ggml.add_bos_token`; required, since llama.cpp's default
/// depends on the tokenizer), the second half of each chunk scored.
fn cmd_ppl(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let g = gguf(&buf)?;
    let tokens = read_tokens(&a.pos[2])?;
    let add_bos =
        match g.get("tokenizer.ggml.add_bos_token") {
            Some(Value::Bool(b)) => *b,
            _ => return Err(
                "no tokenizer.ggml.add_bos_token (llama.cpp's default depends on the tokenizer)"
                    .into(),
            ),
        };
    let bos = g
        .get("tokenizer.ggml.bos_token_id")
        .and_then(|v| v.as_u64());
    let par = pool(a.threads);
    let n_ctx = a.ctx;
    if n_ctx < 2 {
        return Err("--ctx must be at least 2".into());
    }
    let m = open(&buf)?;
    let mut st = m.state(n_ctx);
    check_tokens(&a.pos[2], &tokens, m.cfg().vocab)?;
    let bos = match bos {
        Some(b) if b < m.cfg().vocab as u64 => b as u32,
        Some(b) => return Err(format!("bos_token_id {b} is outside the vocabulary")),
        None if add_bos => return Err("add_bos_token is set but bos_token_id is missing".into()),
        None => 0,
    };
    let chunks = a.chunks.min(tokens.len() / n_ctx);
    let first = n_ctx / 2;
    let (mut nll, mut count) = (0.0f64, 0usize);
    println!(
        "{} path, {} thread(s), {chunks} chunks of {n_ctx}",
        m.name(),
        par.threads()
    );
    for c in 0..chunks {
        let t0 = Instant::now();
        st.reset();
        let chunk = &tokens[c * n_ctx..(c + 1) * n_ctx];
        for (j, &t) in chunk.iter().enumerate().take(n_ctx - 1) {
            let t = if j == 0 && add_bos { bos } else { t };
            let logits = st.step(t, &*par);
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
    if a.batches.contains(&0) {
        return Err("--batch: at least 1".into());
    }
    let buf = load(&a.pos[1])?.bytes;
    let par = pool(a.threads);
    let steps = a.steps.unwrap_or(20);
    if steps == 0 {
        return Err("--steps: at least 1".into());
    }
    let batch = a.batches.iter().max().copied().unwrap_or(1);
    let max = a.depths.iter().max().copied().unwrap_or(0) + steps;
    let m = open(&buf)?;
    let mut st = m.batched_state(max, batch);
    println!(
        "{} path, {} thread(s), {steps} steps after each depth",
        m.name(),
        par.threads()
    );
    // Any tokens in the vocabulary: speed doesn't depend on them.
    let vocab = m.cfg().vocab as u32;
    let tokens: Vec<u32> = (0..max as u32).map(|t| t % vocab).collect();
    // Each batch size from the same depth, refilled each time: the cost per token grows with it.
    for &depth in &a.depths {
        for &b in &a.batches {
            st.reset();
            for chunk in tokens[..depth].chunks(batch) {
                st.step_batch(chunk, &*par);
            }
            let t0 = Instant::now();
            for chunk in tokens[depth..depth + steps].chunks(b) {
                st.step_batch(chunk, &*par);
            }
            let ms = t0.elapsed().as_secs_f64() * 1e3 / steps as f64;
            println!("  depth {depth}, batch {b}: {ms:.2} ms/token");
        }
    }
    Ok(())
}

/// Token 0 through the Q8_0 path, its intermediate tensors into OUT, in order, each as: u32
/// name length, the name (`attn_norm-0`, llama.cpp's), u32 count, the f32s (`tools/reference.py
/// trace` reads it).
fn cmd_trace(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let m = open(&buf)?;
    let mut st = m.state(1);
    let mut out = Vec::new();
    st.step_traced(0, &Serial, &mut |name, layer, x| {
        let name = format!("{name}-{layer}");
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend((x.len() as u32).to_le_bytes());
        for v in x {
            out.extend(v.to_le_bytes());
        }
    })
    .ok_or_else(|| format!("the {} path has no trace", m.name()))?;
    fs::write(&a.pos[2], &out).map_err(|e| format!("{}: {e}", a.pos[2]))
}

fn cmd_fingerprint(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let par = pool(a.threads);
    let steps = a.steps.unwrap_or(4096);
    let m = open(&buf)?;
    let mut st = m.state(steps);
    let (fp, last) = likely_engine::fingerprint(&mut *st, steps, &*par);
    println!("{} steps: fingerprint {fp} (last token {last})", steps);
    Ok(())
}

/// A token's cost in bits: `log2(total / freq)`.
fn bits(freq: u32, total: u64) -> f64 {
    (total as f64 / freq as f64).log2()
}

fn cmd_decode(a: &Args) -> Result<(), String> {
    use std::io::Write;
    let buf = load(&a.pos[1])?.bytes;
    let address = Address::parse(&a.pos[2]).map_err(|e| e.to_string())?;
    let m = open(&buf)?;
    let mut dec = m.decoder(a.cap).map_err(|e| e.to_string())?;
    let par = pool(a.threads);
    dec.start(address);
    let mut out = std::io::stdout().lock();
    let mut total = 0.0;
    while let Some(t) = dec.next(&*par) {
        let b = bits(t.freq, t.total);
        total += b;
        let r = if a.tokens {
            writeln!(out, "{}\t{b:.3}\t{}", t.id, dec.bytes(t.id).escape_ascii())
        } else {
            out.write_all(dec.bytes(t.id))
        };
        match r {
            // A reader that stopped early (`| head`) wants no more.
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => return Ok(()),
            r => r.map_err(|e| e.to_string())?,
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    let end = match dec.end() {
        Some(End::Eot) => "end-of-text",
        _ => "the cap",
    };
    eprintln!(
        "{} tokens, {total:.1} bits, ended by {end}; shortest address \"{}\"; fingerprint {}",
        dec.tokens(),
        dec.shortest().expect("ended"),
        dec.fingerprint()
    );
    Ok(())
}

fn cmd_encode(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let text = match a.pos.get(2) {
        Some(t) => t.clone(),
        None => {
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut std::io::stdin(), &mut b)
                .map_err(|e| format!("stdin: {e}"))?;
            String::from_utf8(b).map_err(|_| "stdin is not UTF-8")?
        }
    };
    let m = open(&buf)?;
    let mut enc = m.encoder(a.cap).map_err(|e| e.to_string())?;
    let par = pool(a.threads);
    enc.start(&text).map_err(|e| match e {
        Error::TooLong { tokens } => format!(
            "the text is {tokens} tokens; a document holds at most {}",
            a.cap
        ),
        e => e.to_string(),
    })?;
    let found = enc
        .step(&*par, usize::MAX)
        .expect("one step codes every token");
    println!("{}", found.address);
    eprintln!(
        "{} tokens, a {}-bit address",
        found.tokens,
        found.address.bits()
    );
    if found.dropped {
        eprintln!(
            "warning: bytes no token has were left out (the address is the text's without them)"
        );
    }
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
        Some("decode") if need(3) => cmd_decode(&a),
        Some("encode") if need(2) => cmd_encode(&a),
        _ => Err(String::new()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.is_empty() => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
