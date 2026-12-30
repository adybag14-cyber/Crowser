# Crowser 0.3.2 download checks

The Windows x64 and Linux musl x64 programs came from the [release revision](https://github.com/adybag14-cyber/Crowser/commit/23b2f0f3920b19f13a2291154015513b95ece7c7). We checked their binary digests against the [archive manifests](../../dev/0.3.2-downloads.json). The local [CPU-specific Linux build](https://github.com/adybag14-cyber/Crowser/commit/09ef6d6f1e39f30c178c50b3cb0f410c7c6e76ba) used identical Cargo files, Rust sources, vendored libraries and compiler configuration. The packages use portable CPU flags.

| Verified output | [Windows x64](portable-windows-x64.json) | [Linux musl x64](portable-linux-musl-x64.json) | [Linux native CPU](native-linux-x64.json) |
| --- | ---: | ---: | ---: |
| JavaScript results | 27 / 27 | 27 / 27 | 27 / 27 |
| Complete list rows | 12,000 / 12,000 | 12,000 / 12,000 | 12,000 / 12,000 |
| Captures | 3 / 3 | 3 / 3 | 3 / 3 |
| RGBA pixels | 921,600 / 921,600 | 921,600 / 921,600 | 921,600 / 921,600 |

The [driver](../portable.mjs) uses the same three inputs for nine actions and checks each row's contents. The [independent verifier](../portable_check.mjs) reconstructs the expected data and each 640 × 480 image. Both downloads matched the local build on every checked output. These are correctness checks. The [full WPT comparison](../../wpt/0.3.2/README.md) and [performance trials](current/README.md) used the CPU-specific executable.

The Linux musl download also passed all 49 upstream smoke checks. The Windows x64 program produced different visible glyphs for 中 and 文 with page fonts enabled or blocked. [Viewport, expanded, clipped and MCP screenshots](../../../tests/font_capture.mjs) showed different shapes after pixel decoding.

Both [Intel macOS](https://github.com/adybag14-cyber/Crowser/actions/runs/52836444484/job/163558880317) and [Apple silicon](https://github.com/adybag14-cyber/Crowser/actions/runs/52838304546/job/163565162503) ran the native package tests. Both passed the installed Han font check with and without web fonts and restored the original text width after deleting and clearing a JavaScript-loaded font.

## Verify the saved observations

Run these commands from the repository root with Node.js installed.

```sh
node bench/js/portable_check.mjs bench/js/0.3.2/portable-windows-x64.json bench/js/0.3.2/portable-linux-musl-x64.json
node bench/js/portable_check.mjs bench/js/0.3.2/portable-windows-x64.json bench/js/0.3.2/native-linux-x64.json
```
