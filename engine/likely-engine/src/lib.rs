//! The Likely Library's engine: the forward pass and the arithmetic coder (and, from Phase 2, the
//! tokenizer), compiled natively and to WASM. How it computes: `docs/ENGINE.md`.

#![no_std]
// `chunks_exact` reads more plainly than `as_chunks` here.
#![allow(clippy::chunks_exact_to_as_chunks)]

extern crate alloc;

pub mod coder;
pub mod f16;
pub mod gguf;
pub mod kernels;
pub mod library;
pub mod math;
pub mod model;
pub mod par;
pub mod reference;
pub mod tokenizer;

pub use library::{CAP, Decoder, EOT, Encoder, End, Found, Library, Token, TooLong};
pub use model::{Config, Engine, EngineState};
pub use par::{Parallel, Serial};
pub use reference::{Reference, ReferenceState};

/// A forward pass, one token per call: the Q8_0 [`Engine`] or the f32 [`Reference`] path. It holds
/// only the weights, never changed after loading; each document's KV cache, position and scratch
/// live in a [`State`] of its own, so any number of documents can be stepped, interleaved or (with
/// `Sync` weights) on several threads.
pub trait Forward {
    type State: State;
    fn cfg(&self) -> &Config;
    /// Which path, for reports.
    fn name(&self) -> &'static str;
    /// A new state, at position 0, with a KV cache for `max_ctx` positions: allocated here, once.
    fn state(&self, max_ctx: usize) -> Self::State;
    /// Runs `token` at the state's next position and returns the logits for the one after it.
    fn step<'s>(&self, st: &'s mut Self::State, token: u32, par: &dyn Parallel) -> &'s [f32];
}

/// One document's side of a [`Forward`] pass: its KV cache, position and scratch.
pub trait State {
    /// Forget the document: the next token is at position 0.
    fn reset(&mut self);
    /// The next token's position.
    fn pos(&self) -> usize;
    /// The positions its KV cache holds.
    fn max_ctx(&self) -> usize;
}

/// The forward pass for a GGUF chosen at run time: the f32 [`Reference`] path if its token
/// embedding is F32 (native only, for validation), otherwise the Q8_0 [`Engine`].
pub enum Model<'a> {
    Engine(Engine<'a>),
    Reference(Reference<'a>),
}

/// A [`Model`]'s state, of the same path.
pub enum ModelState {
    Engine(EngineState),
    Reference(ReferenceState),
}

impl<'a> Model<'a> {
    pub fn open(g: &gguf::Gguf<'a>) -> Result<Self, gguf::Error> {
        let embd = g
            .tensor("token_embd.weight")
            .ok_or(gguf::Error::Missing("token_embd.weight"))?;
        Ok(if embd.ty == gguf::GGML_TYPE_F32 {
            Model::Reference(Reference::new(g)?)
        } else {
            Model::Engine(Engine::new(g)?)
        })
    }
}

impl Forward for Model<'_> {
    type State = ModelState;
    fn cfg(&self) -> &Config {
        match self {
            Model::Engine(m) => m.cfg(),
            Model::Reference(m) => m.cfg(),
        }
    }
    fn name(&self) -> &'static str {
        match self {
            Model::Engine(m) => m.name(),
            Model::Reference(m) => m.name(),
        }
    }
    fn state(&self, max_ctx: usize) -> ModelState {
        match self {
            Model::Engine(m) => ModelState::Engine(m.state(max_ctx)),
            Model::Reference(m) => ModelState::Reference(m.state(max_ctx)),
        }
    }
    fn step<'s>(&self, st: &'s mut ModelState, token: u32, par: &dyn Parallel) -> &'s [f32] {
        match (self, st) {
            (Model::Engine(m), ModelState::Engine(s)) => m.step(s, token, par),
            (Model::Reference(m), ModelState::Reference(s)) => m.step(s, token, par),
            _ => panic!("a state from another path"),
        }
    }
}

impl State for ModelState {
    fn reset(&mut self) {
        match self {
            ModelState::Engine(s) => s.reset(),
            ModelState::Reference(s) => s.reset(),
        }
    }
    fn pos(&self) -> usize {
        match self {
            ModelState::Engine(s) => s.pos(),
            ModelState::Reference(s) => s.pos(),
        }
    }
    fn max_ctx(&self) -> usize {
        match self {
            ModelState::Engine(s) => s.max_ctx(),
            ModelState::Reference(s) => s.max_ctx(),
        }
    }
}

/// The engine's version, as recorded in an edition.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 32-bit FNV-1a over whole 32-bit words (ENGINE.md, *Validation*: the logit fingerprint XORs in
/// each logit's bit pattern).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fnv(pub u32);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(0x811c_9dc5)
    }
}

/// The fingerprint as text: 8 hex digits.
impl core::fmt::Display for Fnv {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{:08x}", self.0)
    }
}

impl Fnv {
    pub fn word(&mut self, w: u32) {
        self.0 = (self.0 ^ w).wrapping_mul(0x0100_0193);
    }
    pub fn floats(&mut self, xs: &[f32]) {
        for x in xs {
            self.word(x.to_bits());
        }
    }
}

/// Index of the largest logit, the lowest index on ties.
pub fn argmax(x: &[f32]) -> usize {
    let mut best = 0;
    for (i, &v) in x.iter().enumerate() {
        if v > x[best] {
            best = i;
        }
    }
    best
}

/// The logit fingerprint (ENGINE.md, *Validation*): from a reset of `st`, `steps` greedy steps from
/// token 0 (argmax, lowest id on ties), FNV-1a over every logit's bits. Returns it and the last
/// token chosen.
pub fn fingerprint<F: Forward>(
    m: &F,
    st: &mut F::State,
    steps: usize,
    par: &dyn Parallel,
) -> (Fnv, u32) {
    st.reset();
    let mut fp = Fnv::default();
    let mut t = 0u32;
    for _ in 0..steps {
        let l = m.step(st, t, par);
        fp.floats(l);
        t = argmax(l) as u32;
    }
    (fp, t)
}
