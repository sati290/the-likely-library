# The library

What the library is: the idea, the mapping between addresses and documents, and how documents
are paged and navigated.

## The idea

A library of every possible text, browsable by address, in the spirit of Borges' *Library of
Babel*, with one change: address length follows a language model's probabilities. Likely text sits
at short addresses and noise is pushed out to very long ones.

The mechanism is arithmetic coding driven by a language model ([coder.md](coder.md)):

- **Address → document (decoding):** read the address as a bitstream and run the arithmetic
  *decoder*, using the model's next-token distribution at each step.
- **Text → address (find):** run the arithmetic *encoder* on the text; the address is the
  shortest bitstring that decodes back to it.
- **A text's shortest address ≈ −log₂ P(text) bits,** i.e. how surprising the model finds it.

What follows from that:

- **Random addresses read like plausible text, not noise.** Decoding random bits is sampling from
  the model at temperature 1. Gibberish exists, but only at long addresses.
- **The guarantee runs one way.** Every *text* gets an address about as long as its cost. A short
  *address*, however, is not a likely page: once its few bits are used up, the rest is an ordinary
  random sample seeded by the address.
- **The most likely texts are dull and repetitive.** The single most probable sequence is not a
  *typical* one: a loop pays a few bits to start and is then nearly free, while fluent text pays a
  steady few bits per token. Fluent text dominates because there is so much of it, not because
  any one page is likely.
- **Random documents often end on their own, but not always:** most end before the 4,096-token
  cap and the rest run to it ([records/model-choice.md](../records/model-choice.md)). So the
  end-of-text page is a common sight, and so is the cap.
- **Random pages cost far more than ordinary text,** about twice as much per token: temperature-1
  samples drift into high-entropy text (names, lists, code, other scripts), and that costs what it
  is.

## Address

A base32 string (`0-9a-v`, 5 bits per character), read as the binary fraction `0.<bits>` followed
by **implicit trailing zeros**. Any string in the alphabet is a valid address, and appending `0`s
never changes the document. The screen shows it after a fixed `0.` (a point in [0, 1)). How it is
written and read: [coder.md#address-text](coder.md#address-text). Why: [0001](../decisions/0001-base32-address.md).

## Mapping

- **Document:** decoding starts from token 0 (`<|endoftext|>`, also the BOS) and runs until the
  model emits end-of-text or the **token cap of 4,096** is reached.
- **Find** appends end-of-text (unless the text reaches the cap), and encodes the **standard
  tokenization**. The same text can also be reached through other token splits, so it has several
  addresses; the standard split's may not be the shortest. Why: [0003](../decisions/0003-find-standard-tokenization.md).
- **Shortest address:** once a document has ended, the decoder's final interval gives its shortest
  address for free; the end-of-text page shows it.
- **Every address has a document and every text (up to the cap) has an address.** Not
  one-to-one: many addresses share a document. The exception is a text that holds a byte no token
  has ([model.md#tokenizer](model.md#tokenizer)): no document holds it, and find gives the address
  of the text without those bytes.
- **Layout:** sub-intervals in **token-id order**. There is no ordering of addresses to browse (no
  first page, no "next address"). Why: [0002](../decisions/0002-token-id-order.md).
- **Quirk:** end-of-text is token 0, so it owns the bottom of every interval. The empty address
  decodes to the empty document, which costs about 14 bits by probability but has a 0-character
  address.
- **Random document:** 2,048 random bits (`crypto.getRandomValues`), so a 410-character address.
  Past those bits the implicit zeros take over and the rest reads the same.
- **Tokens are bytes, not characters:** a byte-level token can hold part of a UTF-8 character
  (emoji, CJK). The app decodes the stream with a standard `TextDecoder` in streaming mode, which
  holds back incomplete characters; bits stay per token.

## Pages and navigation

Status: planned (Phase 4). Why: [0004](../decisions/0004-pages-and-url.md), [0005](../decisions/0005-prefetch-one-page.md).

- **Pages of 256 tokens, presentation only:** page size is not part of the mapping and changing it
  changes no address.
- **Cut on characters of the full decoded text,** not per page's tokens, so a character spanning
  two tokens is never split.
- **On demand:** NEXT continues the decoder exactly where it stopped. STOP is checked between
  tokens, so a stopped page resumes on the next NEXT and matches an uninterrupted decode.
- **Prefetch, one page ahead only** (Phase 5): the next page is retrieved in the background while
  the reader reads the current one. It never runs further.
- **Retrieved text is kept** for documents visited this session. Going back shows it instantly;
  NEXT past it decodes that document again from the start.

## Rolling context

Status: planned (Phase 10). Why: [0032](../decisions/0032-rolling-context.md).

Documents keep decoding past 4,096 tokens with a fixed-size context (the engine side:
[engine.md#rolling-kv-cache](engine.md#rolling-kv-cache)).

- **`v1` addresses unchanged:** a document's first 4,096 tokens don't change, so every `v1`
  address shows the same pages. Two differences, both at the cap: a document that ran to the cap
  continues past it; and a found text that reaches the cap, which `v1` encodes without
  end-of-text, decodes to that text plus a continuation, while finding it again appends
  end-of-text and gives a new address. Texts below the cap find the same address.
- **No token cap:** documents run until end-of-text or until the reader stops pressing NEXT. Pages
  show no total (`PAGE 12`, not `12/16`), and the `limit` state goes away. Find uses the same
  window rule, so texts of any length can be found.
- **Deep links, if Phase 9 adds them, stop at the old cap:** page 1,000 would mean about 1¾ hours
  of decoding.

## URL

`#e=<edition>&a=<address>`, no page: shared links and reloads open page 1. Back/forward, PREV and
← move only within pages already retrieved; NEXT and → retrieve one page further. No "go to page"
control anywhere. What happens with an edition the app doesn't serve:
[editions.md#editions-in-links](editions.md#editions-in-links).
