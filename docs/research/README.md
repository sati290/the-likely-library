# Research

The measurements behind decisions that still stand. An ADR quotes the outcome and links the study;
open a study only when its decision is questioned. A study whose decision is superseded is deleted
(git keeps it). The scripts that produced the numbers are in `tools/` ([tools/README.md](../../tools/README.md)).

| Study | Phase | Question | Outcome |
|---|---|---|---|
| [poc.md](poc.md) | POC | What the proof of concept taught, and its baseline numbers | The mapping, paging and determinism rules; [0002](../decisions/0002-token-id-order.md), [0007](../decisions/0007-coder-exp-and-frequencies.md), [0010](../decisions/0010-batching-safe.md), [0021](../decisions/0021-kv-cache-in-place.md) |
| [model-choice.md](model-choice.md) | 0.5 | Which model, quantization and context | 135M Q8_0 at 4,096: [0014](../decisions/0014-smollm2-135m-q8-0.md) |
| [model-choice-samples.md](model-choice-samples.md) | 0.5 | Raw data: random samples from each candidate, read by eye | (data for model-choice.md) |
| [engine-spike.md](engine-spike.md) | 1 | Go/no-go on our own Rust engine | Go: [0019](../decisions/0019-own-rust-engine.md) |
| [batched-prefill.md](batched-prefill.md) | 2 | ms/token against batch size for find | A batch of 16 and the tile size: [0010](../decisions/0010-batching-safe.md) |
| [no-unsafe.md](no-unsafe.md) | 2 | Speed before and after dropping `unsafe` | No loss: [0035](../decisions/0035-no-unsafe-engine.md), [0037](../decisions/0037-one-thread.md) |
