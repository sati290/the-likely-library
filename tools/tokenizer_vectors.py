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

The file, per text: a comment with the text's repr, then one line of three tab-separated fields:
the text's UTF-8 as hex, the byte length of each pre-tokenizer piece, and HF's token ids. A text
holding a byte that no token has gets `-` for its ids: the engine refuses it, while HF drops the
bytes (its ids are in the comment).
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
    """Each code point's class (numbered as in unicode_tables) as HF's pre-tokenizer sees it: a
    letter joins a letter, other joins `!`, a number is split from itself, whitespace is the rest."""
    pre = hf.pre_tokenizer.pre_tokenize_str
    cls = bytearray(0x110000)
    for cp in range(0x110000):
        if 0xD800 <= cp < 0xE000:
            continue
        c = chr(cp)
        if len(pre("a" + c)) == 1:
            cls[cp] = unicode_tables.LETTER
        elif len(pre("!" + c)) == 1:
            cls[cp] = unicode_tables.OTHER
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
                s.append(rng.choice(pools[rng.randrange(len(pools))]))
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
    import ctypes as C

    rec = weights.load("dev")
    g = measure.candidates(rec, [GGUF])[0]
    lib = measure.llama_lib()
    reference.bind(lib)
    vocab = lib.llama_model_get_vocab(reference.model(lib, g))

    def tokenize(text: str) -> list[int]:
        data = text.encode("utf-8")
        n = lib.llama_tokenize(vocab, data, len(data), None, 0, False, False)
        if n >= 0:
            return []
        buf = (C.c_int32 * -n)()
        if lib.llama_tokenize(vocab, data, len(data), buf, -n, False, False) != -n:
            raise Failed("llama_tokenize failed")
        return list(buf)

    return tokenize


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
    skip = {cp for cp in range(0x110000) if ours[cp] != theirs[cp] and not 0xD800 <= cp < 0xE000}
    names = ["other", "letter", "number", "whitespace"]
    lines = ["# Generated by tools/tokenizer_vectors.py; don't edit. Per text: its repr, then",
             "# UTF-8 hex <tab> pre-tokenizer piece lengths in bytes <tab> HF token ids, or - if",
             "# the engine refuses the text (a byte no token has).",
             f"# Unicode {unicode_tables.VERSION}'s classes differ from HF's on {len(skip)} code points:"]
    lines += [f"#   U+{cp:04X}: {names[ours[cp]]} here, {names[theirs[cp]]} in HF" for cp in sorted(skip)]
    differ = []
    texts = TEXTS + random_texts(200, seed=1, skip=skip)
    for text in texts:
        enc = hf.encode(text, add_special_tokens=False)
        refused = hf.decode(enc.ids, skip_special_tokens=False).encode() != text.encode()
        pieces = hf.pre_tokenizer.pre_tokenize_str(text)
        # Byte-level pieces: one character per byte.
        lengths = [len(p) for p, _ in pieces]
        assert sum(lengths) == len(text.encode()), text
        lines.append(f"# {text!r}")
        ll = llama(text)
        if ll != enc.ids:
            differ.append(text)
            lines.append(f"# llama.cpp differs: {' '.join(map(str, ll))}")
        if refused:
            lines.append(f"# HF drops the bytes no token has: {' '.join(map(str, enc.ids))}")
        ids = "-" if refused else " ".join(map(str, enc.ids))
        lines.append("\t".join([text.encode().hex(), " ".join(map(str, lengths)), ids]))
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{OUT.relative_to(weights.ROOT)}: {len(texts)} texts; the Unicode tables differ from "
          f"HF's on {len(skip)} code points")
    for text in differ:
        print(f"  llama.cpp differs from HF on {text!r}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
