# CSS follow-up in 0.3.1-dev.17

This is a targeted development check. It covers 32 selected functional IDs and leaves the [dev.16 release measurements](../0.3.1-dev.16/RECHECK.md) unchanged. The source changes followed the portable build. No timing or full WPT result is assigned to dev.17.

| Area | IDs | dev.16 native, full run | dev.17 debug, focused |
| --- | ---: | ---: | ---: |
| HTML and SVG slot defaults | 2 | 1 | 2 |
| Table and block alignment | 20 | 7 | 8 |
| Stylesheet loading and scripts | 7 | 3 | 6 |
| URL whitespace and serialization | 1 | 0 | 1 |
| Image interpolation | 2 | 0 | 0 |
| Total | 32 | 11 | 17 |

[All 32 results](results.csv) include six recovered files and no lost passes. The two image interpolation cases failed assertions in dev.16 and hit the 10-second deadline with the unoptimized dev.17 executable. Both remain misses. The debug build and shorter selection can affect timeouts. The six additional passes cannot be added to the release score.

The follow-up preserves differences between authored CSS URLs even when the detached parser cannot resolve them. Only HTML slots default to display contents. A pending network import exposes its child sheet after delivery, and cross-origin child rules still require access checks. Table cells with first-baseline content alignment join the existing row baseline calculation.

## Reproduction

Build the follow-up with Rust 1.99.0 using `CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 cargo test --locked`. Use the [same isolated WPT lab](../../../tests/wpt/README.md) and original manifest. The checked binary had SHA-256 `c10f6549c5c0661608b79849252691113dabd15f435e0f1b83ed25dc74304e75`. Each group used two workers.

```sh
./isolate.sh check17b testharness post17-0 2 0 css/css-shadow/slot-
./isolate.sh check17b testharness post17-1 2 0 css/css-align/content-distribution/baseline/
./isolate.sh check17b testharness post17-2 2 0 html/semantics/document-metadata/interactions-of-styling-and-scripting/
./isolate.sh check17b testharness post17-3 2 0 css/css-syntax/url-
./isolate.sh check17b testharness post17-4 2 0 css/css-borders/animations/border-image-source-interpolation
./isolate.sh check17b testharness post17-5 2 0 css/css-masking/animations/mask-image-interpolation
./isolate.sh check17b testharness post17-6 2 0 html/rendering/non-replaced-elements/flow-content-0/slot-element-default-display.
```
