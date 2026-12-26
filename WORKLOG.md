# Crowser work log

## 2026-12-26 (UTC)

- 04:13–04:16. Cloned the MIT-licensed source and the licence-only target. Read the architecture, package manifests, command and extraction contracts. Verified the Linux x64 release archive (SHA-256 0456b8a9be60a4f03fc6be2628e568885d238a7a9d7c631fa8f5a024e8e0bf03). Ran version and a combined render in Ubuntu WSL.
- 04:17–04:20. Installed Linux Rust 1.99.0 alongside the existing toolchain. Chose a behavioural port with Rust library components for the web platform. Native CPU, opt-level 3, fat LTO, one codegen unit and aborting panics are the requested release profile. Keep timings specific to browser jobs, independent of the illustrative microbenchmarks.

- 04:20–04:27. Implemented the DOM reader, table grid and microdata traversal, structured selection, CLI and batch dispatch, page loading, input events, waits, rendering, captures and PDF page layout. Blood samples established the raw byte vs JSON envelope distinction, title handling, table CSV delimiters, hidden elements and relative links.
- 04:28. The first dependency build started before the paint crates were direct dependencies. Refreshed the lockfile and restarted the release link against the completed manifest. Installed reference client dependencies in a separate test directory.
