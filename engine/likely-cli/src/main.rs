//! `likely`: the engine's native command line (docs/architecture.md#components, docs/architecture.md#validation).

#![forbid(unsafe_code)]

use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use likely_engine::coder::Address;
use likely_engine::gguf::{Gguf, Value, type_name};
use likely_engine::{CAP, End, Error, Fnv, Model};
use likely_engine_validation::compare::Stats;
use likely_engine_validation::files::{load, read_dump, read_tokens};
use likely_engine_validation::ppl::Perplexity;
use likely_engine_validation::trace;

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

Options: --chunks N (ppl, default 4), --ctx N (ppl, default 4096),
--steps N (fingerprint: default 4096; bench: default 20), --depth A,B,... (bench),
--batch A,B,... (bench: tokens per forward pass, default 1),
--cap N (decode, encode: the token cap, default 4096), --tokens (decode: one line per token).
decode and encode report tokens, bits, the shortest address and the fingerprint on stderr.
A GGUF whose token_embd is F32 runs on the F32 path, otherwise on the Q8_0 path.";

struct Args {
    pos: Vec<String>,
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

/// The model in a GGUF file's bytes ([`likely_engine::open`]).
fn open(buf: &[u8]) -> Result<Box<dyn Model<'_> + '_>, String> {
    likely_engine::open(buf).map_err(|e| e.to_string())
}

/// The comparison's line, then each top-1 difference with whether it's a near-tie.
fn print_stats(s: &Stats, label: &str) {
    println!(
        "  {label}: {} positions, max |Δlogit| {:.5}, mean |Δlogit| {:.2e}, KL mean {:.3e} max {:.3e}, \
         top-1 {}/{}, top-5 {}/{}",
        s.n,
        s.max_delta,
        s.mean_delta(),
        s.kl_mean(),
        s.kl_max,
        s.top1,
        s.n,
        s.top5,
        s.n
    );
    for d in &s.disagreements {
        let verdict = if d.is_near_tie() {
            "near-tie"
        } else {
            "NOT A NEAR-TIE"
        };
        println!(
            "    top-1 differs at {}: reference gap {:.5}, |Δ| there {:.5} ({verdict})",
            d.pos, d.gap, d.max_delta
        );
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
    println!("{} path", m.name());
    let mut all = Stats::default();
    for d in &dumps {
        st.reset();
        let mut s = Stats::default();
        let mut fp = Fnv::default();
        let t0 = Instant::now();
        for (i, &t) in d.tokens.iter().enumerate() {
            let ours = st.step(t);
            fp.floats(ours);
            s.add(i, d.row(i), ours);
            all.add(i, d.row(i), ours);
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3 / d.tokens.len() as f64;
        print_stats(
            &s,
            &format!("{} ({ms:.1} ms/token, fingerprint {fp})", d.path),
        );
    }
    all.disagreements.clear();
    if dumps.len() > 1 {
        print_stats(&all, "all");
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
    print_stats(&s, "first is the reference");
    Ok(())
}

/// llama-perplexity's procedure (`likely_engine_validation::ppl`).
fn cmd_ppl(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let g = gguf(&buf)?;
    let tokens = read_tokens(&a.pos[2])?;
    let m = open(&buf)?;
    let mut p = Perplexity::new(&*m, &g, &a.pos[2], &tokens, a.ctx)?;
    let chunks = a.chunks.min(p.chunks());
    println!("{} path, {chunks} chunks of {}", m.name(), a.ctx);
    for c in 0..chunks {
        let t0 = Instant::now();
        let ppl = p.next_chunk();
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
    let steps = a.steps.unwrap_or(20);
    if steps == 0 {
        return Err("--steps: at least 1".into());
    }
    let batch = a.batches.iter().max().copied().unwrap_or(1);
    let max = a.depths.iter().max().copied().unwrap_or(0) + steps;
    let m = open(&buf)?;
    let mut st = m.batched_state(max, batch);
    println!("{} path, {steps} steps after each depth", m.name());
    // Any tokens in the vocabulary: speed doesn't depend on them.
    let vocab = m.cfg().vocab as u32;
    let tokens: Vec<u32> = (0..max as u32).map(|t| t % vocab).collect();
    // Each batch size from the same depth, refilled each time: the cost per token grows with it.
    for &depth in &a.depths {
        for &b in &a.batches {
            st.reset();
            for chunk in tokens[..depth].chunks(batch) {
                st.step_batch(chunk);
            }
            let t0 = Instant::now();
            for chunk in tokens[depth..depth + steps].chunks(b) {
                st.step_batch(chunk);
            }
            let ms = t0.elapsed().as_secs_f64() * 1e3 / steps as f64;
            println!("  depth {depth}, batch {b}: {ms:.2} ms/token");
        }
    }
    Ok(())
}

/// Token 0 through the Q8_0 path, its intermediate tensors into OUT, in order
/// (`likely_engine_validation::trace`; `tools/reference.py trace` reads it).
fn cmd_trace(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let m = open(&buf)?;
    let t = trace::run(&*m).ok_or_else(|| format!("the {} path has no trace", m.name()))?;
    fs::write(&a.pos[2], trace::write(&t)).map_err(|e| format!("{}: {e}", a.pos[2]))
}

fn cmd_fingerprint(a: &Args) -> Result<(), String> {
    let buf = load(&a.pos[1])?.bytes;
    let steps = a.steps.unwrap_or(4096);
    let m = open(&buf)?;
    let mut st = m.state(steps);
    let (fp, last) = likely_engine::fingerprint(&mut *st, steps);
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
    dec.start(address);
    let mut out = std::io::stdout().lock();
    let mut total = 0.0;
    while let Some(t) = dec.next() {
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
    enc.start(&text).map_err(|e| match e {
        Error::TooLong { tokens } => format!(
            "the text is {tokens} tokens; a document holds at most {}",
            a.cap
        ),
        e => e.to_string(),
    })?;
    let found = enc.step(usize::MAX).expect("one step codes every token");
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
