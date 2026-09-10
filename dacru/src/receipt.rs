//! The receipt: written and parsed in one place, with one escaping rule.
//!
//! Empty on purpose. **T2a** moves `ingest::write_receipt`,
//! `takeout::write_receipt`, the three refusal-line shapes and
//! `adopt::unwindowed` here — a writer and its parser belong in the same
//! file — and gives every path field an escape so a tab in a filename
//! stops inventing a column (R8/R23/D7).
