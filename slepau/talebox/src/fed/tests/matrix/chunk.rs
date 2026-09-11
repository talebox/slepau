//! Floor A, chunk's engine cell: several writers fold the same facts to the
//! same state (`docs/replication.md`, "The engine";
//! `docs/family_implementation.md`, Wave 3a).
//!
//! This module is chunk's landing spot. The shared scaffolding is
//! [`super`]'s (`Box_`, `mesh`, `doc_of`, `converged`); a cell here should
//! prove a *service* fold — two in-process boxes, one dataset, a partition
//! with concurrent edits, union both ways, identical state and exactly one
//! conflict copy, deterministically in either delivery order.
