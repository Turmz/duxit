//! Phase 0 parser spike (see `docs/spike.md`): adapters that run candidate
//! parsers over the synthetic corpus in `tests/corpus/` and compare their
//! output with the expected facts. Not shipped (`publish = false`), and no
//! duxit crate depends on it.

pub mod spike;
