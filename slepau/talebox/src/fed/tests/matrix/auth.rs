//! Floor A, auth's engine cell: the roster folds, sessions verify at any
//! box, and the revocation watermark only grows
//! (`docs/replication.md`, "Identity under replication";
//! `docs/family_implementation.md`, Wave 3b).
//!
//! This module is auth's landing spot. The shared scaffolding is
//! [`super`]'s (`Box_`, `mesh`, `doc_of`, `converged`); a cell here should
//! prove the identity fold — a fact minted at one in-process box, unioned
//! to the other, and read the same on both; a revocation at one box
//! refusing a token at the other.
