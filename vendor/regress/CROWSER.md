# Crowser changes to regress

The baseline is the published [regress 0.12.0 crate](https://crates.io/crates/regress/0.12.0), SHA-256 `32eef8b209c3c1c15dbad02c1f30f9539f00dc7253e0cbcdaae442a50a09d7c1`. Its Rust sources, README, normalized library manifest and MIT and Apache licenses are included. External test targets and their declarations are omitted.

The fixed-width reader in `src/indexing.rs` can borrow Latin-1 bytes as well as UTF-16 units. `src/classicalbacktrack.rs` exposes its anchored match operation internally for UTF-16 builds, and `src/api.rs` adds single-result entry points. A sticky invocation attempts one position on the original input. This keeps left context for lookbehind and word boundaries, and keeps capture indices relative to the original string.

The caller in Crowser handles ECMAScript lastIndex and maps a Unicode index within a surrogate pair back to its code-point boundary. Recheck the conditional UTF-16 backend and the JavaScript regular-expression tests when updating this dependency.
