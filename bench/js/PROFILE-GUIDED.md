# Measuring a profile-guided Linux build

This local experiment keeps the native CPU, opt-level 3, fat LTO, one codegen unit and abort-on-panic release settings. It adds an LLVM instrumentation pass and a separate optimized build. The [training scene](profile-catalog.js) creates a catalog, handles delegated button events, updates text and classes, and measures layout. It reads no files or application bundles. Benchmark fixtures and Web Platform Tests are excluded from training.

Use a clean checkout on Linux x86-64 with Rust 1.99.0, Python 3.8 or later and locally cached Cargo dependencies. The merge stage uses the matching `llvm-profdata` from the Rust `llvm-tools-preview` component or the location specified by `LLVM_PROFDATA`. See the [rustc instructions](https://doc.rust-lang.org/rustc/profile-guided-optimization.html). The output directory must be new, private and free of whitespace. There must be enough space for a separate Cargo target and two optimized binaries.

```bash
work="$(mktemp -d)"
bash bench/js/profile-build.sh instrument "$work"
bash bench/js/profile-build.sh train "$work"
bash bench/js/profile-build.sh optimize "$work"
bash bench/js/profile-build.sh check "$work"
```

The training and final checks verify 173 live cards, 346 clicks, computed prices, the selected item counts and nonzero layout height. `JOBS` selects the build concurrency and defaults to two. Keep the same directory, toolchain and source for all stages. Run the trained executable at `$work/optimized` and an ordinary release build on held-out workloads. Record both binary digests and report the training method alongside any performance comparison. The instrumented executable is unsuitable for timing. This workflow is optional and leaves the default release configuration unchanged.

## First local comparison

The [dev.61 measurements](0.3.2-dev.61/PROFILE.md) use the trained binary. Dev.60 is the comparison build. The following development versions retain the ordinary native profile unless specifically labeled.
