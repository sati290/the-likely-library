//! `likely`: the engine's native command line (docs/architecture.md#components, docs/architecture.md#validation).

#![forbid(unsafe_code)]

use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use likely_engine::gguf::{Gguf, Value, type_name};
use likely_engine::{Address, CAP, End, Error, Fnv};
use likely_engine_validation::compare::Stats;
use likely_engine_validation::files::{gguf as read_gguf, model, read_dump, read_tokens};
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
decode writes the document's bytes exactly, with no newline added; encode reads TEXT, or stdin
exactly (a trailing newline is part of the text). Both report tokens, bits and the shortest
address (decode: and the coder fingerprint) on stderr.
A GGUF whose token_embd is F32 runs on the F32 path, otherwise on the Q8_0 path. Any GGUF runs:
check it is the edition's yourself (info's SHA-256 against the edition record).
Exit codes: 0 done, 1 failed (a file, a model, an address or a text), 2 bad usage.";

struct Args {
    pos: Vec<String>,
    /// The options given, by name, to check them against the command's.
    given: Vec<String>,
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
        given: vec![],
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
            Short('h') | Long("help") => return Ok(None),
            Long(name) => {
                let name = name.to_owned();
                match name.as_str() {
                    "chunks" => a.chunks = p.value()?.parse()?,
                    "ctx" => a.ctx = p.value()?.parse()?,
                    "steps" => a.steps = Some(p.value()?.parse()?),
                    "cap" => a.cap = p.value()?.parse()?,
                    "tokens" => a.tokens = true,
                    "depth" => a.depths = list(p.value()?.string()?)?,
                    "batch" => a.batches = list(p.value()?.string()?)?,
                    _ => return Err(lexopt::Error::UnexpectedOption(format!("--{name}"))),
                }
                a.given.push(name);
            }
            Value(v) => a.pos.push(v.string()?),
            _ => return Err(arg.unexpected()),
        }
    }
    Ok(Some(a))
}

/// A command: its positional arguments after its name (at least `min`, at most `max`), the options
/// it takes, and what it runs.
struct Command {
    name: &'static str,
    min: usize,
    max: usize,
    options: &'static [&'static str],
    run: fn(&Args) -> Result<(), String>,
}

/// One line each: name, arguments (at least, at most), options, what runs.
const COMMANDS: &[Command] = &[
    cmd("info", 1, 1, &[], cmd_info),
    cmd("logits", 2, usize::MAX, &[], cmd_logits),
    cmd("compare", 2, 2, &[], cmd_compare),
    cmd("ppl", 2, 2, &["chunks", "ctx"], cmd_ppl),
    cmd("bench", 1, 1, &["steps", "depth", "batch"], cmd_bench),
    cmd("fingerprint", 1, 1, &["steps"], cmd_fingerprint),
    cmd("trace", 2, 2, &[], cmd_trace),
    cmd("decode", 2, 2, &["cap", "tokens"], cmd_decode),
    cmd("encode", 1, 2, &["cap"], cmd_encode),
];

const fn cmd(
    name: &'static str,
    min: usize,
    max: usize,
    options: &'static [&'static str],
    run: fn(&Args) -> Result<(), String>,
) -> Command {
    Command {
        name,
        min,
        max,
        options,
        run,
    }
}

/// The command the arguments name, or why they name none.
fn command(a: &Args) -> Result<&'static Command, String> {
    let name = a.pos.first().ok_or("no command")?;
    let c = COMMANDS
        .iter()
        .find(|c| c.name == name)
        .ok_or_else(|| format!("unknown command '{name}'"))?;
    let n = a.pos.len() - 1;
    if n < c.min || n > c.max {
        let takes = match (c.min, c.max) {
            (min, max) if min == max => format!("{min}"),
            (min, usize::MAX) => format!("at least {min}"),
            (min, max) => format!("{min} to {max}"),
        };
        return Err(format!("{name} takes {takes} arguments, not {n}"));
    }
    if let Some(o) = a.given.iter().find(|o| !c.options.contains(&o.as_str())) {
        return Err(format!("{name} takes no --{o}"));
    }
    Ok(c)
}

/// Whether an I/O error is a reader that stopped early (`| head`), which wants no more.
fn closed(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::BrokenPipe
}

/// A comma-separated list of numbers.
fn list(s: String) -> Result<Vec<usize>, String> {
    s.split(',')
        .map(|v| v.parse().map_err(|e| format!("{v}: {e}")))
        .collect()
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
    let (buf, sha256) = read_gguf(&a.pos[1])?;
    println!("SHA-256 {sha256}");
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
    let m = model(&a.pos[1])?;
    let dumps = a.pos[2..]
        .iter()
        .map(|p| read_dump(p))
        .collect::<Result<Vec<_>, _>>()?;
    let max_n = dumps.iter().map(|d| d.tokens.len()).max().unwrap_or(0);
    let mut st = m.state(max_n);
    for d in &dumps {
        d.check_vocab(m.config().vocab)?;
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
    let m = model(&a.pos[1])?;
    let g = gguf(m.file())?;
    let tokens = read_tokens(&a.pos[2])?;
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
    let m = model(&a.pos[1])?;
    let steps = a.steps.unwrap_or(20);
    if steps == 0 {
        return Err("--steps: at least 1".into());
    }
    let batch = a.batches.iter().max().copied().unwrap_or(1);
    let max = a.depths.iter().max().copied().unwrap_or(0) + steps;
    let mut st = m.batched_state(max, batch);
    println!("{} path, {steps} steps after each depth", m.name());
    // Any tokens in the vocabulary: speed doesn't depend on them.
    let vocab = m.config().vocab as u32;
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
    let m = model(&a.pos[1])?;
    let t = trace::run(&*m).ok_or_else(|| format!("the {} path has no trace", m.name()))?;
    fs::write(&a.pos[2], trace::write(&t)).map_err(|e| format!("{}: {e}", a.pos[2]))
}

fn cmd_fingerprint(a: &Args) -> Result<(), String> {
    let m = model(&a.pos[1])?;
    let steps = a.steps.unwrap_or(4096);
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
    let m = model(&a.pos[1])?;
    let address = Address::parse(&a.pos[2]).map_err(|e| e.to_string())?;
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
            Err(e) if closed(&e) => return Ok(()),
            r => r.map_err(|e| e.to_string())?,
        }
    }
    match out.flush() {
        Err(e) if closed(&e) => return Ok(()),
        r => r.map_err(|e| e.to_string())?,
    }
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
    use std::io::Write;
    let m = model(&a.pos[1])?;
    let text = match a.pos.get(2) {
        Some(t) => t.clone(),
        None => {
            let mut b = Vec::new();
            std::io::Read::read_to_end(&mut std::io::stdin(), &mut b)
                .map_err(|e| format!("stdin: {e}"))?;
            String::from_utf8(b).map_err(|_| "stdin is not UTF-8")?
        }
    };
    let mut enc = m.encoder(a.cap).map_err(|e| e.to_string())?;
    enc.start(&text).map_err(|e| match e {
        Error::TooLong { tokens } => format!(
            "the text is {tokens} tokens; a document holds at most {}",
            a.cap
        ),
        e => e.to_string(),
    })?;
    let found = enc.step(usize::MAX).expect("one step codes every token");
    match writeln!(std::io::stdout(), "{}", found.address) {
        Err(e) if closed(&e) => return Ok(()),
        r => r.map_err(|e| e.to_string())?,
    }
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

/// Bad usage: the error, the usage, exit code 2.
fn usage(e: &str) -> ExitCode {
    eprintln!("error: {e}\n\n{USAGE}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let a = match parse() {
        Ok(Some(a)) => a,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => return usage(&e.to_string()),
    };
    let c = match command(&a) {
        Ok(c) => c,
        Err(e) => return usage(&e),
    };
    match (c.run)(&a) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
