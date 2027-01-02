# Rechecking lost URL passes

These are all the functional and visual URLs that passed in the 0.3.3 comparison and missed in 0.3.4. Each ran again once under 0.3.4 with the same executable, limits, runner and fixtures. Each batch used one worker. The number of simultaneous tests, batch sizes and host load differed from the main run. A pass here does not establish a cause or change the original result.

The [Test262 study](DEADLINES.md) covers the other nine lost URLs. All nine passed in that separate run.

| Group | Lost in full run | Passed on repeat | Still missed |
| --- | ---: | ---: | ---: |
| testharness | 23 | 15 | 8 |
| reftest | 13 | 0 | 13 |

## One-worker results

We then ran the 21 remaining misses once with the native 0.3.3 timing build on the same machine. That build passed 2 and missed 19. The 0.3.3 timing build has a different executable digest from the archived 0.3.3 WPT run. These repeats are diagnostic and cannot establish whether code or run conditions caused any particular difference.

Times include launch. A fraction is the number of local checks passed over those reported. A dash means we did not repeat that URL on the earlier build.

| URL | 0.3.4 repeat | 0.3.3 repeat |
| --- | --- | --- |
| <code>IndexedDB/idb-partitioned-coverage.sub.html</code> | ERROR (13.02 s) | ERROR (13.02 s) |
| <code>css/css-ruby/line-break-around-ruby-001.html</code> | 0/6 passed (0.09 s) | 0/6 passed (0.09 s) |
| <code>dom/nodes/NodeList-static-length-getter-tampered-1.html</code> | ERROR (63.02 s) | PASS (57.53 s) |
| <code>dom/nodes/NodeList-static-length-getter-tampered-2.html</code> | PASS (61.71 s) | — |
| <code>dom/nodes/NodeList-static-length-getter-tampered-3.html</code> | PASS (60.95 s) | — |
| <code>dom/nodes/NodeList-static-length-getter-tampered-indexOf-1.html</code> | ERROR (63.02 s) | ERROR (63.02 s) |
| <code>dom/nodes/NodeList-static-length-getter-tampered-indexOf-2.html</code> | ERROR (63.01 s) | PASS (62.80 s) |
| <code>dom/nodes/NodeList-static-length-getter-tampered-indexOf-3.html</code> | ERROR (63.02 s) | ERROR (63.02 s) |
| <code>encoding/encodeInto-tail-unmodified.any.html</code> | PASS (8.80 s) | — |
| <code>encoding/encodeInto-tail-unmodified.any.serviceworker.html</code> | PASS (8.24 s) | — |
| <code>encoding/encodeInto-tail-unmodified.any.sharedworker.html</code> | PASS (9.14 s) | — |
| <code>encoding/encodeInto-tail-unmodified.any.worker.html</code> | PASS (8.07 s) | — |
| <code>html/canvas/element/manual/fill-and-stroke-styles/canvas_colorsandstyles_createlineargradient_001.htm</code> | PASS (9.29 s) | — |
| <code>html/canvas/element/text/2d.text.draw.align.center.complex-shaping.html</code> | 1/2 passed (0.18 s) | 1/2 passed (0.14 s) |
| <code>html/canvas/offscreen/manual/filter/offscreencanvas.filter.w.html</code> | ERROR (13.02 s) | ERROR (13.02 s) |
| <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-credentialless.https.window.html?9-last</code> | PASS (2.00 s) | — |
| <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-none.https.window.html?1-4</code> | PASS (2.02 s) | — |
| <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-require-corp.https.window.html?9-last</code> | PASS (2.20 s) | — |
| <code>html/cross-origin-opener-policy/coop-noopener-allow-popups.https.html</code> | PASS (47.10 s) | — |
| <code>html/cross-origin-opener-policy/coop-popup-opener-navigates.https.html</code> | PASS (6.76 s) | — |
| <code>html/semantics/embedded-content/the-img-element/list-of-available-images-does-not-coalesce-in-flight-requests.sub.tentative.html</code> | PASS (2.52 s) | — |
| <code>mixed-content/gen/top.meta/unset/beacon.https.html</code> | PASS (1.56 s) | — |
| <code>xhr/split-byte-order-mark.any.html</code> | PASS (0.91 s) | — |
| <code>css/css-text/i18n/css3-text-line-break-opclns-201.html</code> | FAIL (0.21 s) | FAIL (0.19 s) |
| <code>css/css-text/letter-spacing/letter-spacing-bengali-yaphala-001.html</code> | FAIL (0.15 s) | FAIL (0.13 s) |
| <code>css/css-text/line-break/line-break-loose-hyphens-001.html</code> | FAIL (0.12 s) | FAIL (0.13 s) |
| <code>css/css-text/line-break/line-break-normal-hyphens-001.html</code> | FAIL (0.13 s) | FAIL (0.13 s) |
| <code>css/css-text/line-break/line-break-strict-hyphens-001.html</code> | FAIL (0.12 s) | FAIL (0.13 s) |
| <code>css/css-text/white-space/white-space-intrinsic-size-022.html</code> | FAIL (0.11 s) | FAIL (0.12 s) |
| <code>css/css-text/white-space/white-space-intrinsic-size-023.html</code> | FAIL (0.12 s) | FAIL (0.11 s) |
| <code>css/css-text/word-break/word-break-break-all-020.html</code> | FAIL (0.15 s) | FAIL (0.14 s) |
| <code>css/css-text/word-break/word-break-keep-all-005.html</code> | FAIL (0.15 s) | FAIL (0.12 s) |
| <code>css/css-text/word-break/word-break-keep-all-006.html</code> | FAIL (0.14 s) | FAIL (0.12 s) |
| <code>css/css-text/word-break/word-break-keep-all-007.html</code> | FAIL (0.14 s) | FAIL (0.11 s) |
| <code>css/css-text/word-break/word-break-keep-all-008.html</code> | FAIL (0.14 s) | FAIL (0.12 s) |
| <code>css/css-text/word-break/word-break-normal-bo-000.html</code> | FAIL (0.16 s) | FAIL (0.13 s) |

[0.3.4 repeats](rechecks.json) · [0.3.3 repeats](rechecks-prior.json) · [All original changes](CHANGES.md) · [Reproduce](../../../tests/wpt/recheck_losses.py)
