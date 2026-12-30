# Profile-guided experiment on Linux x86-64

The reports in this directory use the optional [profile-guided build](../PROFILE-GUIDED.md). The comparison uses the same browser source as dev.60. The Cargo version identifier changed. The two builds use Rust 1.99.0, the native CPU, optimization level 3, one codegen unit, fat LTO and abort on panic. Training used a separate catalog with 173 items and 346 clicks. The catalog checks passed on the instrumented and optimized builds.

| Property | Ordinary dev.60 | Profile-guided dev.61 |
| --- | --- | --- |
| Bytes | 92,037,864 | 85,153,240 |
| Revision | `93ec9296d85d8c359047de7eba4d5258cf5ab949` | `76937d82afc0ac2ec5f1e73ed72e785c8581b981` |
| SHA-256 | `9d1d80b4a9741651a7221dc99fbf56a9eaad4cddc92d66b2e881b2ef2cb2e753` | `15c86b5d2a075ddac0b1eb616d1856594e59a8839b81424366656e8fd09d8473` |

[Paired framework results](PAIRED.md) showed improvements on three React operations and four Svelte operations. Preact and Vue changes were inconclusive. Svelte load fell from 312.13 to 243.49 ms and React filter from 113.67 to 93.19 ms. Each task used 12 measured pairs.

[Paired interaction results](PAIRED-INTERACTIONS.md) showed five improvements and one slowdown. Dispatching 1,000 bubbling events took 6.38 ms compared with 8.58 ms. Repainting and capturing 300 tiles took 9.80 ms compared with 8.45 ms. Each task used 48 measured pairs. Confidence intervals apply per task.

All 49 smoke tests passed. Crowser passed [92 application checks](crowser-apps.json). The [older three-browser framework protocol](FRAMEWORKS.md) and [interaction protocol](README.md) retain the historical Blood 0.1.1 executable. The local comparison against Blood 0.1.12 and Chrome 151 is a separate run. No framework operation was faster than either of those controls at the chosen confidence level.
