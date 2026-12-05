#!/usr/bin/env python3
"""Test vectors for the engine's tokenizer (docs/ENGINE.md, *Tokenizer*).

    python tools/tokenizer_vectors.py

Tokenizes a fixed set of texts (written out below, plus random ones from a fixed seed) with Hugging
Face `tokenizers` on SmolLM2-135M's pinned tokenizer.json, the reference, and with the pinned
llama.cpp on the dev edition's Q8_0 GGUF, and writes engine/likely-engine/tests/tokenizer_vectors.txt.
Needs the source and the GGUF (`python tools/weights.py build SmolLM2-135M-Q8_0`).

Texts are plain text: special-token strings such as `<|endoftext|>` are tokenized as text, as find
does (HF: `encode_special_tokens`; llama.cpp: `parse_special` off). Where llama.cpp disagrees with
HF, the file records llama.cpp's ids in a comment and this script lists the texts.

It also checks the pre-tokenizer's Unicode tables (tools/unicode_tables.py) against HF's, code
point by code point, by asking HF's pre-tokenizer how it splits short probes. The file's header
lists where they differ, and random texts leave those code points out.

The file, per text: a comment with the text's repr, then one line of four tab-separated fields:
the text's UTF-8 as hex, the byte length of each pre-tokenizer piece, HF's token ids, and, for a
text holding a byte no token has, the byte offset of the first character holding one (empty
otherwise). The engine refuses such a text with that offset; HF drops the bytes.
"""

import random
import subprocess
import sys
import unicodedata
from pathlib import Path

import measure
import reference
import unicode_tables
import weights
from weights import Failed

OUT = weights.ROOT / "engine" / "likely-engine" / "tests" / "tokenizer_vectors.txt"
GGUF = "SmolLM2-135M-Q8_0"

TEXTS = [
    "",
    " ",
    "Hello, world!",
    "The quick brown fox jumps over the lazy dog.",
    " leading space",
    "trailing space ",
    "two  spaces, three   spaces, and a tab\there",
    "line one\nline two\n\nline four\n",
    "\n\n\n",
    "   ",
    " \t \n \r\n x",
    "\u00a0non-breaking\u00a0space and\u3000ideographic space",
    "It's, I'm, you're, we've, they'll, he'd, don't",
    "IT'S, 'tis, ''quoted'', 'sup, rock'n'roll",
    "1234567890",
    "3.14159, 1,000,000 and -42e10",
    "x2 + y² = z³; ½ ⅓ Ⅻ ٣ ३",
    "Price: $1,299.99 (incl. 20% VAT)",
    "Ünïcödé, naïve café, Straße, ŁÓDŹ",
    "Привет, мир! Ελληνικά. עברית. العربية.",
    "日本語のテキスト、中文文本，한국어 텍스트。",
    "混合mixed文本text",
    "Emoji: 😀🎉👍🏽 👨\u200d👩\u200d👧\u200d👦 🇭🇺 ❤\ufe0f",
    "Combining: é ä ñ, Devanagari: हिन्दी",
    "def f(x):\n    return x ** 2  # square\n",
    "fn main() {\n\tprintln!(\"{}\", 1 + 1);\n}\n",
    "<html><body class=\"a\">&nbsp;</body></html>",
    "if (a != b && c <= d) { x->y[0] = *p++; }",
    "https://example.com/path?query=1&b=2#frag",
    "!!!???...,,,;;;",
    "----====____****",
    "<|endoftext|>",
    "a<|im_start|>b<|im_end|>c",
    "\x00\x01\x1f\x7f control bytes",
    "\ufffd replacement, \U0010fffd private use, \u2028 line sep",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "Supercalifragilisticexpialidocious antidisestablishmentarianism",
    " " * 40 + "indented",
    "end with spaces    ",
    "mixed \t\n whitespace \u2003 run",
    # Bytes no token has: find refuses these texts.
    "a\x04b",
    "x \x13\x14 y",
    "plane 4: \U00040000, plane 11: \U000bffff",
]


def hf_classes(hf) -> bytearray:
    """Each code point's class (numbered as in unicode_tables) as HF's pre-tokenizer sees it: other
    joins `!`, a letter joins a letter, a number is split from itself, whitespace is the rest.
    Surrogates are left as other."""
    pre = hf.pre_tokenizer.pre_tokenize_str
    cls = bytearray(0x110000)
    for cp in range(0x110000):
        if 0xD800 <= cp < 0xE000:
            continue
        c = chr(cp)
        if len(pre("!" + c)) == 1:
            cls[cp] = unicode_tables.OTHER
        elif len(pre("a" + c)) == 1:
            cls[cp] = unicode_tables.LETTER
        elif len(pre(c + c)) == 2:
            cls[cp] = unicode_tables.NUMBER
        else:
            cls[cp] = unicode_tables.WHITESPACE
    return cls


def random_texts(n: int, seed: int, skip: set[int]) -> list[str]:
    """Random mixes of letters, digits, spaces, punctuation and code points of every plane: those
    assigned in Python's Unicode and not in `skip`."""
    rng = random.Random(seed)
    pools = [
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "0123456789",
        "      \t\n\r",
        "'\"!?.,;:-_()[]{}<>/\\|@#$%^&*+=~`",
        "éüßøñçÆŒЖщλΩאبحक日本語한글ไทย",
    ]
    out = []
    for _ in range(n):
        s = []
        for _ in range(rng.randint(1, 80)):
            k = rng.random()
            if k < 0.85:
                s.append(rng.choice(rng.choice(pools)))
            else:
                while True:
                    c = chr(rng.choice([rng.randrange(0x80, 0x3000), rng.randrange(0x3000, 0x10000),
                                        rng.randrange(0x10000, 0x30000)]))
                    if unicodedata.category(c) not in ("Cn", "Cs", "Co") and ord(c) not in skip:
                        break
                s.append(c)
        out.append("".join(s))
    return out


def hf_tokenizer():
    from tokenizers import Tokenizer

    rec = weights.load("dev")
    path = weights.source_dir("smollm2-135m", rec["sources"]["smollm2-135m"]) / "tokenizer.json"
    tok = Tokenizer.from_file(str(path))
    tok.encode_special_tokens = True
    return tok


def llama_tokenizer():
    """llama_tokenize(add_special=false, parse_special=false) on the dev edition's GGUF."""
    rec = weights.load("dev")
    g = measure.candidates(rec, [GGUF])[0]
    lib = measure.llama_lib()
    reference.bind(lib)
    vocab = lib.llama_model_get_vocab(reference.model(lib, g))
    return lambda text: reference.tokenize(lib, vocab, text, add_special=False)


def missing_bytes(hf) -> set[int]:
    """The bytes whose GPT-2 byte-level character isn't a token."""
    printable = [*range(0x21, 0x7F), *range(0xA1, 0xAD), *range(0xAE, 0x100)]
    unprintable = [b for b in range(256) if b not in printable]
    char = {b: chr(b) for b in printable} | {b: chr(0x100 + i) for i, b in enumerate(unprintable)}
    vocab = hf.get_vocab()
    return {b for b, c in char.items() if c not in vocab}


def refused_at(text: str, missing: set[int]) -> int | None:
    """The byte offset of the first character holding a byte no token has."""
    at = 0
    for c in text:
        b = c.encode()
        if any(x in missing for x in b):
            return at
        at += len(b)
    return None


def main() -> int:
    if Path(sys.prefix).resolve() != weights.VENV.resolve():
        try:
            weights.ensure_venv()
        except Failed as e:
            print(f"error: {e}", file=sys.stderr)
            return 1
        return subprocess.run([weights.VENV_PYTHON, __file__, *sys.argv[1:]]).returncode
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        hf = hf_tokenizer()
        llama = llama_tokenizer()
    except Failed as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    ours, theirs = unicode_tables.classes(), hf_classes(hf)
    skip = {cp for cp in range(0x110000) if ours[cp] != theirs[cp]}
    missing = missing_bytes(hf)
    names = ["other", "letter", "number", "whitespace"]
    lines = ["# Generated by tools/tokenizer_vectors.py; don't edit. Per text: its repr, then",
             "# UTF-8 hex <tab> pre-tokenizer piece lengths in bytes <tab> HF token ids <tab> where",
             "# the engine refuses the text (a byte no token has; empty if it doesn't).",
             f"# Bytes no token has: {' '.join(f'{b:02x}' for b in sorted(missing))}",
             f"# Unicode {unicode_tables.VERSION}'s classes differ from HF's on {len(skip)} code points:"]
    lines += [f"#   U+{cp:04X}: {names[ours[cp]]} here, {names[theirs[cp]]} in HF" for cp in sorted(skip)]
    differ = []
    texts = TEXTS + random_texts(200, seed=1, skip=skip)
    for text in texts:
        enc = hf.encode(text, add_special_tokens=False)
        at = refused_at(text, missing)
        assert (at is None) == (hf.decode(enc.ids, skip_special_tokens=False) == text), text
        pieces = hf.pre_tokenizer.pre_tokenize_str(text)
        # Byte-level pieces: one character per byte.
        lengths = [len(p) for p, _ in pieces]
        assert sum(lengths) == len(text.encode()), text
        lines.append(f"# {text!r}")
        ll = llama(text)
        if ll != enc.ids:
            differ.append(text)
            lines.append(f"# llama.cpp differs: {' '.join(map(str, ll))}")
        lines.append("\t".join([text.encode().hex(), " ".join(map(str, lengths)),
                                " ".join(map(str, enc.ids)), "" if at is None else str(at)]))
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{OUT.relative_to(weights.ROOT)}: {len(texts)} texts; the Unicode tables differ from "
          f"HF's on {len(skip)} code points")
    for text in differ:
        print(f"  llama.cpp differs from HF on {text!r}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
