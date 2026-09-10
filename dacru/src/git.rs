//! What git says about a folder — the facts the walk needs to decide
//! whether a repo travels whole or file by file.
//!
//! Empty on purpose. **T2a** moves `GitFacts`, `git_probe`, `git` and
//! `sh_git` here, and teaches the porcelain reader to unquote the paths
//! git quotes (R22).
