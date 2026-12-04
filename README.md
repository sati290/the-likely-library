# The Likely Library

A library of every possible text, browsable by address, in the spirit of Borges' *Library of
Babel*, with one change: address length follows a language model's probabilities. Each address is
a point decoded by arithmetic coding driven by the model, so likely text sits at short addresses
and noise is pushed out to very long ones. How it works is in [docs/DESIGN.md](docs/DESIGN.md);
the plan is in [docs/ROADMAP.md](docs/ROADMAP.md).
