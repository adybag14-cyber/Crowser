# Visible output on CSS corner shapes

The pinned main inventory contains 113 variants of the same test. Each constructs an element and an independent canvas reference. Both pages use DOMRectReadOnly. The earlier engine rejected the constructor and both sides were white. The next version draws the examples and exposes differences in border, shadow and clip geometry. The [primary comparison](README.md) retains the losses.

| Build | Files | Both white | Both have visible pixels | WPT passes | Diagnostic matches |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0.3.1-dev.7 | 113 | 113 | 0 | 113 | 113 |
| 0.3.1-dev.8 | 113 | 0 | 113 | 6 | 6 |
| 0.3.1-dev.10 | 113 | 0 | 113 | 104 | 104 |
| 0.3.1-dev.12 | 113 | 0 | 113 | 113 | 113 |

The [raw audit](corner-pixels.json.gz) counts every RGBA pixel different from opaque white. It also records the maximum channel difference and number of differing pixels. The diagnostic uses the unchanged page, URL parameters and canvas reference on a local HTTP server with an 800 × 600 viewport. The pinned manifest permits differences of at most 112 levels over at most 662 pixels for these files. No diagnostic result replaces a WPT score.

[Reproduction instructions](../../../tests/wpt/README.md#corner-shape-pixel-audit)
