# Crowser 0.3.4 compared with 0.3.3

Both releases use the same 130,328 URLs and 2,286,038 Chrome subtests. Each subtest is identified by URL, exact name and occurrence. A gain means a new pass. A loss includes both a failed check and a pass that is no longer reported. Run-to-run variation, including timeouts, can also change these counts.

The control columns compare only the later Crowser with Blood 0.1.14 and Chrome 159.0.8154.112. The older report used Blood 0.1.12. Each head-to-head column counts passes unique to one side of the indicated pair.

## Complete URLs

| Group | Earlier | Now | Gained | Lost | Net | Crowser over Blood | Blood over Crowser | Crowser over Chrome | Chrome over Crowser |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| testharness | 23,897 | 24,004 | 130 | 23 | +107 | 5,705 | 2,860 | 1,429 | 12,356 |
| Test262 | 53,476 | 53,467 | 0 | 9 | -9 | 578 | 361 | 1,098 | 329 |
| Visual | 20,514 | 20,521 | 20 | 13 | +7 | 3,904 | 2,683 | 912 | 6,451 |
| Crash | 2,281 | 2,281 | 0 | 0 | +0 | 3 | 1 | 43 | 3 |
| Print | 265 | 265 | 0 | 0 | +0 | 89 | 51 | 22 | 176 |
| WebDriver | 489 | 489 | 0 | 0 | +0 | 95 | 127 | 89 | 148 |
| Accessibility | 299 | 299 | 0 | 0 | +0 | 299 | 0 | 48 | 0 |
| Total | 101,221 | 101,326 | 150 | 45 | +105 | 10,673 | 6,083 | 3,641 | 19,463 |

## Named subtests

| Group | Earlier | Now | Gained | Lost | Net | Crowser over Blood | Blood over Crowser | Crowser over Chrome | Chrome over Crowser |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| testharness | 2,095,114 | 2,098,239 | 3,275 | 150 | +3,125 | 509,113 | 22,911 | 25,184 | 84,725 |
| Test262 | 53,475 | 53,466 | 0 | 9 | -9 | 578 | 361 | 1,097 | 329 |
| Visual | 0 | 0 | 0 | 0 | +0 | 0 | 0 | 0 | 0 |
| Crash | 0 | 0 | 0 | 0 | +0 | 0 | 0 | 0 | 0 |
| Print | 0 | 0 | 0 | 0 | +0 | 0 | 0 | 0 | 0 |
| WebDriver | 10,169 | 10,169 | 1 | 1 | +0 | 601 | 535 | 542 | 589 |
| Accessibility | 385 | 385 | 0 | 0 | +0 | 385 | 0 | 52 | 0 |
| Total | 2,159,143 | 2,162,259 | 3,276 | 160 | +3,116 | 510,677 | 23,807 | 26,875 | 85,643 |

[URL table](urls.csv.gz) · [Every named result](subtests.jsonl.gz) · [Offline explorer](explorer.html)

## Individual changes

The [named changes](changed-names.jsonl.gz) contain 3,436 JSON lines. Each line identifies a Chrome subtest and records its earlier and current Crowser results plus both current controls. A null means that the browser did not report the name.

The lists below show the outcome in the run where the URL did not pass completely. For an OK harness the fraction counts local passing checks over local reported checks.

<details>
<summary>Lost passes (45 URLs)</summary>

| Group | Incomplete outcome | URL |
| --- | --- | --- |
| testharness | ERROR | <code>IndexedDB/idb-partitioned-coverage.sub.html</code> |
| testharness | 0/6 passed | <code>css/css-ruby/line-break-around-ruby-001.html</code> |
| testharness | ERROR | <code>dom/nodes/NodeList-static-length-getter-tampered-1.html</code> |
| testharness | ERROR | <code>dom/nodes/NodeList-static-length-getter-tampered-2.html</code> |
| testharness | ERROR | <code>dom/nodes/NodeList-static-length-getter-tampered-3.html</code> |
| testharness | ERROR | <code>dom/nodes/NodeList-static-length-getter-tampered-indexOf-1.html</code> |
| testharness | ERROR | <code>dom/nodes/NodeList-static-length-getter-tampered-indexOf-2.html</code> |
| testharness | ERROR | <code>dom/nodes/NodeList-static-length-getter-tampered-indexOf-3.html</code> |
| testharness | ERROR | <code>encoding/encodeInto-tail-unmodified.any.html</code> |
| testharness | ERROR | <code>encoding/encodeInto-tail-unmodified.any.serviceworker.html</code> |
| testharness | ERROR | <code>encoding/encodeInto-tail-unmodified.any.sharedworker.html</code> |
| testharness | ERROR | <code>encoding/encodeInto-tail-unmodified.any.worker.html</code> |
| testharness | ERROR | <code>html/canvas/element/manual/fill-and-stroke-styles/canvas_colorsandstyles_createlineargradient_001.htm</code> |
| testharness | 1/2 passed | <code>html/canvas/element/text/2d.text.draw.align.center.complex-shaping.html</code> |
| testharness | ERROR | <code>html/canvas/offscreen/manual/filter/offscreencanvas.filter.w.html</code> |
| testharness | 0/4 passed | <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-credentialless.https.window.html?9-last</code> |
| testharness | 0/4 passed | <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-none.https.window.html?1-4</code> |
| testharness | 0/4 passed | <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-require-corp.https.window.html?9-last</code> |
| testharness | ERROR | <code>html/cross-origin-opener-policy/coop-noopener-allow-popups.https.html</code> |
| testharness | ERROR | <code>html/cross-origin-opener-policy/coop-popup-opener-navigates.https.html</code> |
| testharness | 0/1 passed | <code>html/semantics/embedded-content/the-img-element/list-of-available-images-does-not-coalesce-in-flight-requests.sub.tentative.html</code> |
| testharness | 7/8 passed | <code>mixed-content/gen/top.meta/unset/beacon.https.html</code> |
| testharness | TIMEOUT | <code>xhr/split-byte-order-mark.any.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/built-ins/decodeURI/S15.1.3.1_A2.5_T1.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/built-ins/decodeURIComponent/S15.1.3.2_A2.5_T1.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/staging/sm/Date/dst-offset-caching-2-of-8.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/staging/sm/Date/dst-offset-caching-3-of-8.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/staging/sm/Date/dst-offset-caching-4-of-8.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/staging/sm/Date/dst-offset-caching-5-of-8.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/staging/sm/Date/dst-offset-caching-6-of-8.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/staging/sm/Date/dst-offset-caching-7-of-8.test262.html</code> |
| Test262 | ERROR | <code>third_party/test262/test/staging/sm/Date/dst-offset-caching-8-of-8.test262.html</code> |
| Visual | FAIL | <code>css/css-text/i18n/css3-text-line-break-opclns-201.html</code> |
| Visual | FAIL | <code>css/css-text/letter-spacing/letter-spacing-bengali-yaphala-001.html</code> |
| Visual | FAIL | <code>css/css-text/line-break/line-break-loose-hyphens-001.html</code> |
| Visual | FAIL | <code>css/css-text/line-break/line-break-normal-hyphens-001.html</code> |
| Visual | FAIL | <code>css/css-text/line-break/line-break-strict-hyphens-001.html</code> |
| Visual | FAIL | <code>css/css-text/white-space/white-space-intrinsic-size-022.html</code> |
| Visual | FAIL | <code>css/css-text/white-space/white-space-intrinsic-size-023.html</code> |
| Visual | FAIL | <code>css/css-text/word-break/word-break-break-all-020.html</code> |
| Visual | FAIL | <code>css/css-text/word-break/word-break-keep-all-005.html</code> |
| Visual | FAIL | <code>css/css-text/word-break/word-break-keep-all-006.html</code> |
| Visual | FAIL | <code>css/css-text/word-break/word-break-keep-all-007.html</code> |
| Visual | FAIL | <code>css/css-text/word-break/word-break-keep-all-008.html</code> |
| Visual | FAIL | <code>css/css-text/word-break/word-break-normal-bo-000.html</code> |

</details>

<details>
<summary>New passes (150 URLs)</summary>

| Group | Incomplete outcome | URL |
| --- | --- | --- |
| testharness | ERROR | <code>html/browsers/history/the-location-interface/location-protocol-setter-non-broken.html</code> |
| testharness | 1/4 passed | <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-credentialless.https.window.html?1-4</code> |
| testharness | 1/4 passed | <code>html/cross-origin-embedder-policy/credentialless/iframe-coep-require-corp.https.window.html?1-4</code> |
| testharness | 1/18 passed | <code>html/syntax/parsing/html5lib_url.html?file=adoption01</code> |
| testharness | 0/4 passed | <code>html/syntax/parsing/html5lib_url.html?file=adoption02</code> |
| testharness | 0/48 passed | <code>html/syntax/parsing/html5lib_url.html?file=blocks</code> |
| testharness | 0/16 passed | <code>html/syntax/parsing/html5lib_url.html?file=comments01</code> |
| testharness | 0/37 passed | <code>html/syntax/parsing/html5lib_url.html?file=doctype01</code> |
| testharness | 0/49 passed | <code>html/syntax/parsing/html5lib_url.html?file=domjs-unsafe</code> |
| testharness | 0/75 passed | <code>html/syntax/parsing/html5lib_url.html?file=entities01</code> |
| testharness | 0/26 passed | <code>html/syntax/parsing/html5lib_url.html?file=entities02</code> |
| testharness | 0/30 passed | <code>html/syntax/parsing/html5lib_url.html?file=html5test-com</code> |
| testharness | 0/4 passed | <code>html/syntax/parsing/html5lib_url.html?file=inbody01</code> |
| testharness | 0/4 passed | <code>html/syntax/parsing/html5lib_url.html?file=isindex</code> |
| testharness | 0/3 passed | <code>html/syntax/parsing/html5lib_url.html?file=main-element</code> |
| testharness | 0/20 passed | <code>html/syntax/parsing/html5lib_url.html?file=menuitem-element</code> |
| testharness | 0/1 passed | <code>html/syntax/parsing/html5lib_url.html?file=namespace-sensitivity</code> |
| testharness | 0/3 passed | <code>html/syntax/parsing/html5lib_url.html?file=pending-spec-changes</code> |
| testharness | 0/1 passed | <code>html/syntax/parsing/html5lib_url.html?file=pending-spec-changes-plain-text-unsafe</code> |
| testharness | 11/53 passed | <code>html/syntax/parsing/html5lib_url.html?file=plain-text-unsafe</code> |
| testharness | 0/4 passed | <code>html/syntax/parsing/html5lib_url.html?file=quirks01</code> |
| testharness | 0/21 passed | <code>html/syntax/parsing/html5lib_url.html?file=ruby</code> |
| testharness | 0/26 passed | <code>html/syntax/parsing/html5lib_url.html?file=scriptdata01</code> |
| testharness | 0/1 passed | <code>html/syntax/parsing/html5lib_url.html?file=scripted_adoption01</code> |
| testharness | 0/1 passed | <code>html/syntax/parsing/html5lib_url.html?file=scripted_ark</code> |
| testharness | 0/2 passed | <code>html/syntax/parsing/html5lib_url.html?file=scripted_webkit01</code> |
| testharness | 0/19 passed | <code>html/syntax/parsing/html5lib_url.html?file=tables01</code> |
| testharness | 0/54 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests10</code> |
| testharness | 0/13 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests11</code> |
| testharness | 0/2 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests12</code> |
| testharness | 0/7 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests14</code> |
| testharness | 0/14 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests15</code> |
| testharness | 0/191 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests16</code> |
| testharness | 0/13 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests17</code> |
| testharness | 0/35 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests18</code> |
| testharness | 0/107 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests19</code> |
| testharness | 0/63 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests2</code> |
| testharness | 0/64 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests20</code> |
| testharness | 0/23 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests21</code> |
| testharness | 0/5 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests22</code> |
| testharness | 0/5 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests23</code> |
| testharness | 0/8 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests24</code> |
| testharness | 0/26 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests25</code> |
| testharness | 0/20 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests26</code> |
| testharness | 0/24 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests3</code> |
| testharness | 0/16 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests5</code> |
| testharness | 13/52 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests6</code> |
| testharness | 1/34 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests7</code> |
| testharness | 0/10 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests8</code> |
| testharness | 0/27 passed | <code>html/syntax/parsing/html5lib_url.html?file=tests9</code> |
| testharness | 0/9 passed | <code>html/syntax/parsing/html5lib_url.html?file=tricky01</code> |
| testharness | 0/13 passed | <code>html/syntax/parsing/html5lib_url.html?file=void-in-phrasing</code> |
| testharness | 0/52 passed | <code>html/syntax/parsing/html5lib_url.html?file=webkit01</code> |
| testharness | 9/17 passed | <code>html/syntax/parsing/html5lib_write.html?file=adoption01</code> |
| testharness | 24/48 passed | <code>html/syntax/parsing/html5lib_write.html?file=blocks</code> |
| testharness | 8/16 passed | <code>html/syntax/parsing/html5lib_write.html?file=comments01</code> |
| testharness | 21/37 passed | <code>html/syntax/parsing/html5lib_write.html?file=doctype01</code> |
| testharness | 25/49 passed | <code>html/syntax/parsing/html5lib_write.html?file=domjs-unsafe</code> |
| testharness | 40/75 passed | <code>html/syntax/parsing/html5lib_write.html?file=entities01</code> |
| testharness | 16/26 passed | <code>html/syntax/parsing/html5lib_write.html?file=entities02</code> |
| testharness | 16/30 passed | <code>html/syntax/parsing/html5lib_write.html?file=html5test-com</code> |
| testharness | 12/20 passed | <code>html/syntax/parsing/html5lib_write.html?file=menuitem-element</code> |
| testharness | 24/42 passed | <code>html/syntax/parsing/html5lib_write.html?file=plain-text-unsafe</code> |
| testharness | 13/21 passed | <code>html/syntax/parsing/html5lib_write.html?file=ruby</code> |
| testharness | 16/26 passed | <code>html/syntax/parsing/html5lib_write.html?file=scriptdata01</code> |
| testharness | 11/19 passed | <code>html/syntax/parsing/html5lib_write.html?file=tables01</code> |
| testharness | 30/54 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests10</code> |
| testharness | 8/13 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests11</code> |
| testharness | 8/14 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests15</code> |
| testharness | 96/191 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests16</code> |
| testharness | 8/13 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests17</code> |
| testharness | 19/35 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests18</code> |
| testharness | 55/107 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests19</code> |
| testharness | 32/63 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests2</code> |
| testharness | 32/64 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests20</code> |
| testharness | 15/23 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests21</code> |
| testharness | 16/26 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests25</code> |
| testharness | 12/20 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests26</code> |
| testharness | 16/24 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests3</code> |
| testharness | 8/16 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests5</code> |
| testharness | 23/39 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests6</code> |
| testharness | 17/33 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests7</code> |
| testharness | 8/10 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests8</code> |
| testharness | 16/27 passed | <code>html/syntax/parsing/html5lib_write.html?file=tests9</code> |
| testharness | 8/9 passed | <code>html/syntax/parsing/html5lib_write.html?file=tricky01</code> |
| testharness | 8/13 passed | <code>html/syntax/parsing/html5lib_write.html?file=void-in-phrasing</code> |
| testharness | 28/52 passed | <code>html/syntax/parsing/html5lib_write.html?file=webkit01</code> |
| testharness | 9/17 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=adoption01</code> |
| testharness | 24/48 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=blocks</code> |
| testharness | 8/16 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=comments01</code> |
| testharness | 21/37 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=doctype01</code> |
| testharness | 25/49 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=domjs-unsafe</code> |
| testharness | 40/75 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=entities01</code> |
| testharness | 16/26 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=entities02</code> |
| testharness | 16/30 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=html5test-com</code> |
| testharness | 12/20 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=menuitem-element</code> |
| testharness | 24/42 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=plain-text-unsafe</code> |
| testharness | 13/21 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=ruby</code> |
| testharness | 16/26 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=scriptdata01</code> |
| testharness | 11/19 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tables01</code> |
| testharness | 30/54 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests10</code> |
| testharness | 8/13 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests11</code> |
| testharness | 8/14 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests15</code> |
| testharness | 96/191 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests16</code> |
| testharness | 8/13 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests17</code> |
| testharness | 19/35 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests18</code> |
| testharness | 55/107 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests19</code> |
| testharness | 32/63 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests2</code> |
| testharness | 32/64 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests20</code> |
| testharness | 15/23 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests21</code> |
| testharness | 16/26 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests25</code> |
| testharness | 12/20 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests26</code> |
| testharness | 16/24 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests3</code> |
| testharness | 8/16 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests5</code> |
| testharness | 23/39 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests6</code> |
| testharness | 17/33 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests7</code> |
| testharness | 8/10 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests8</code> |
| testharness | 16/27 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tests9</code> |
| testharness | 8/9 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=tricky01</code> |
| testharness | 8/13 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=void-in-phrasing</code> |
| testharness | 28/52 passed | <code>html/syntax/parsing/html5lib_write_single.html?file=webkit01</code> |
| testharness | 7/8 passed | <code>mixed-content/gen/iframe-data-inherit.http-rp/opt-in/beacon.https.html</code> |
| testharness | 7/8 passed | <code>mixed-content/gen/iframe-data-inherit.meta/unset/beacon.https.html</code> |
| testharness | 7/8 passed | <code>mixed-content/gen/srcdoc-inherit.meta/unset/beacon.https.html</code> |
| testharness | 0/1 passed | <code>websockets/closing-handshake/002.html?default</code> |
| testharness | 0/1 passed | <code>websockets/closing-handshake/002.html?wss</code> |
| testharness | 0/1 passed | <code>websockets/closing-handshake/003.html?default</code> |
| testharness | 0/1 passed | <code>websockets/closing-handshake/003.html?wss</code> |
| testharness | 0/1 passed | <code>websockets/closing-handshake/004.html?default</code> |
| testharness | 0/1 passed | <code>websockets/closing-handshake/004.html?wss</code> |
| Visual | FAIL | <code>css/css-counter-styles/counter-style-at-rule/disclosure-closed-extends-direction-001.html</code> |
| Visual | FAIL | <code>css/css-counter-styles/counter-style-at-rule/disclosure-closed-extends-direction-002.html</code> |
| Visual | FAIL | <code>css/css-counter-styles/counter-style-at-rule/disclosure-closed-extends-direction-003.html</code> |
| Visual | FAIL | <code>css/css-ruby/ruby-overhang-spaces-020.html</code> |
| Visual | FAIL | <code>css/css-text-decor/text-emphasis-line-height-003c.html</code> |
| Visual | FAIL | <code>css/css-text-decor/text-emphasis-line-height-003d.html</code> |
| Visual | FAIL | <code>css/css-text-decor/text-emphasis-line-height-004c.html</code> |
| Visual | FAIL | <code>css/css-text-decor/text-emphasis-line-height-004d.html</code> |
| Visual | FAIL | <code>css/css-text/hanging-punctuation/hanging-punctuation-inline-001.html</code> |
| Visual | FAIL | <code>css/css-text/text-transform/text-transform-capitalize-026.html</code> |
| Visual | FAIL | <code>css/css-text/text-transform/text-transform-full-size-kana-001.html</code> |
| Visual | FAIL | <code>css/css-text/text-transform/text-transform-full-size-kana-002.html</code> |
| Visual | FAIL | <code>css/css-text/text-transform/text-transform-full-size-kana-003.html</code> |
| Visual | FAIL | <code>css/css-text/text-transform/text-transform-full-size-kana-004.html</code> |
| Visual | FAIL | <code>css/css-text/text-transform/text-transform-full-size-kana-008.html</code> |
| Visual | FAIL | <code>css/css-text/white-space/trailing-ideographic-space-003.html</code> |
| Visual | FAIL | <code>css/css-text/white-space/trailing-ideographic-space-006.html</code> |
| Visual | FAIL | <code>css/css-text/white-space/trailing-ideographic-space-008.html</code> |
| Visual | FAIL | <code>css/css-text/word-break/word-break-break-all-008.html</code> |
| Visual | FAIL | <code>html/dom/elements/global-attributes/dir-shadow-33.html</code> |

</details>
