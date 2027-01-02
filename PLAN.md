# Crowser port plan

Source snapshot [7930f96](https://github.com/context-dot-dev/blood-browser/tree/7930f96fe879378198cea02b83ea434246986418), reference executable v0.1.1 on Linux x86-64. Target a standalone Cargo build with no runtime dependency on Blood, Node or Chromium.

## Stable 0.3.1 release and next 12 hours

[0.3.1](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.1) became the verified stable release at 18:48 UTC. The separate development window is 18:49 UTC on 29 December through 06:49 UTC on 30 December. Use the fixed Linux native executable from bd005ab for comparisons. Keep the portable musl verification with its own package digest.

- [x] Package 0.3.1 from the dev.17 source and run the project and platform checks, including the CSS and large-result regressions.
- [x] Check ten archives, publish stable release notes and update the README and download guide. Verify latest status, tags, assets and checksums.
- [ ] Measure 0.3.1 on the unchanged heavy JavaScript and WPT inputs and record peak and retained memory for the same workloads.
- [ ] Improve live JavaScript applications, runtime and DOM allocation behavior. Compare new and stable binaries on identical changing inputs with output checks.
- [ ] Close additional gaps against Blood and Chrome. Report timing, memory, same-file coverage and regressions, then fast-forward main and clear generated intermediates.

### Work sequence

1. Measure framework updates, list replacement, browser memory before and after each page, peak memory, app correctness and WPT file coverage.
2. Investigate automatic retention of DOM wrappers, arena layout, collection pressure and the SVG filter’s resource usage. Retain script object identity, weak keys, author state and observable behavior.
3. Reduce interpreter and property costs using real application profiles. Compare the same inputs and live state before accepting changes.
4. Resolve shared WPT gaps in layout and scripting. Keep package results, raw counts, failed cases and retries separate.
5. Repeat paired timings and memory trials against 0.3.1, repeat the controls and client suites and publish the actual gains and remaining gaps.

## Heavy JavaScript rendering · 29 December 2026

[Measured preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.1-dev.16) · [Browser comparison](bench/README.md) · [Remaining test IDs](bench/wpt/0.3.1-dev.16/missing.csv.gz) · [Source follow-up](bench/wpt/0.3.1-dev.17-focused/README.md)

The 16-hour sprint improved all nine measured interactions over 0.3.0. Crowser leads Blood on aggregate functional and visual files, and on the 24 comparable CLI and HTTP jobs in the longer repeat. Full parity remains open. The following work is still outstanding.

- [ ] Close the 1,526 functional and 2,454 visual misses against Blood. Reduce the 3,125 functional and 5,069 visual misses against Chrome. Keep the existing strict gates.
- [ ] Improve list construction and all 20 framework comparisons. Use [CPU profiles](bench/js/0.3.1-dev.16/CPU.md) to prioritize JavaScript execution and property access.
- [ ] Recheck both image interpolation deadlines and run the complete selected suite on an optimized build of the dev.17 source. The focused results have separate denominators.

The follow-up runs from 01:51 to 17:51 UTC. Keep the Rust browser independent, and compare it to the published Blood 0.1.1 binary and Chrome for Testing 151.0.7922.108. Preserve v0.3.0 as a measured baseline. Test local applications and real script work, checking the resulting DOM, text, geometry and pixels before ranking speed. A timeout, error, missing frame or incorrect result cannot win a job.

- [x] Keep the [post-sprint 0.3.0 timing repeat](bench/dev/0.3.0-recheck.md) with its original measurements.
- [x] Establish script-heavy browser workloads that run unchanged on all three engines, including pinned framework applications.
- [x] Measure JavaScript execution separately from navigation, parsing, DOM wrappers, event delivery, layout, rendering and image encoding. Use profiles and scaling measurements to choose changes.
- [x] Improve the most expensive paths in the independent engine. Retain realm isolation, getters, event order, mutation observers and page budgets. Validate speedups with changed inputs and repeat use.
- [x] Recheck the eight existing controller operations, comparable CLI and HTTP jobs, application outcomes, image equality, upstream clients and the 50,743 selected WPT IDs. Keep clear gains, regressions and remaining Blood and Chrome advantages visible.
- [x] Reuse the release build directory, isolate temporary test builds, push measured checkpoints, clear generated build storage and leave source and evidence available.

Blood leads the initial build in seven persistent browser operations. Crowser leads on the eight-operation latency study against Chrome in that first trial, but misses 3,349 functional and 5,279 visual files from Chrome’s fresh run. Improving both performance and per-file compatibility remains the target.

## 0.3.0 sprint · 28–29 December 2026

The sprint runs from 13:48 UTC to 01:48 UTC. Keep the Rust engine independent. The target for a full release is 0.3.0. Reuse one mutable build tree for development and retire intermediate binaries once their results have been recorded.

- [x] Verify local and remote main against the dev.135 evidence. Restore the pinned WPT suite and both reference browsers. Keep the archived controls intact.
- [x] Improve same-origin frames, navigation, script execution and event delivery. Keep cross-origin restrictions and verify the upstream recursion cases.
- [x] Cover more functional files in forms, CSSOM, Fetch, workers, canvas and layout. Track individual Chromium passes missed by Crowser.
- [x] Improve visual rendering in the largest gaps. Include the all-white reference checks.
- [x] Retest all 50,743 IDs with the final CPU-specific Rust binary. Report the previous and current comparison on matching files, including lost passes and crashes.
- [x] Verify the full client matrix, extraction corpus and original smoke suites. Run 100 and 1,000 alternating timing pairs for each browser job.
- [x] Verify Windows, macOS, Linux glibc, Linux musl and Android CLI on both x64 and ARM64. Publish one full release with the verified archives and SHA256SUMS. Keep the operating system and user tool caches intact.

The [release measurements](bench/wpt/0.3.0/RECHECK.md) use source 4865f40. Crowser passed 16,390 functional files, 19,160 visual references and all 1,682 crash checks. Both Blood lead checks passed. The parity checks still fail, with 3,349 functional and 5,279 visual Chrome passes missing in the fresh runs. Keep the [47 lost passes](bench/wpt/0.3.0/REGRESSIONS.md) in the published scores. The repeat passed six of them.

### Remaining compatibility work

- [ ] Resolve the six repeatable functional losses in content visibility, scroll markers and WebSocket navigation. Keep the origin and generation checks on callbacks across frames.
- [ ] Inspect the 35 repeatable visual losses, including fragmented decoration, layout under vertical writing modes, and backdrop filters. Check pixels on both sides of references.
- [ ] Prioritize embedded content, scripting and navigation in the [directory inventory](bench/wpt/PROGRESS.md). Retain separate checks for default and explicitly enabled local files.
- [ ] Require a pass on every matched Chrome success in both control sets. Matching a total on this selection cannot establish browser-wide parity.

### Previous checkpoints

The [seventh checkpoint](bench/wpt/0.3.0-rc.7/README.md) passed 16,024 functional, 19,150 visual and 1,682 crash files. The [fresh per-file comparison](bench/wpt/0.3.0-rc.7/RECHECK.md) counts 3,602 functional and 5,287 visual Chrome passes still missing. This checkpoint preceded changes to controls, events, observers and modules.

The [sixth native checkpoint](bench/wpt/0.3.0-rc.6/README.md) reached 15,902 functional, 18,885 visual and 1,682 crash passes. [Fresh controls](bench/wpt/0.3.0-rc.6/RECHECK.md) leave 3,719 functional and 5,528 visual Chrome passes unmatched. This binary predates the changes to masks, anchors, highlights and resource policies.

The [third interim test run](bench/wpt/0.3.0-rc.3/README.md) added 307 functional passes and 214 visual passes on balance. [Fresh control results](bench/wpt/0.3.0-rc.3/RECHECK.md) still show 3,846 functional and 5,596 visual Chrome passes missing. One crash check also failed. This checkpoint predates the blank-navigation fix and subsequent inspector changes.

## Current checkpoints

| Scope | Source | Evidence |
| --- | --- | --- |
| First simultaneous lead | [dev.98](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.98) at 271616b | [Verified result](bench/wpt/0.3.0-dev.98/README.md) over Blood on both WPT totals. |
| Latest full native run | [dev.135](https://github.com/adybag14-cyber/Crowser/commit/6942aa028377f062368e60b0ce3ef07164153718) at 6942aa0 | [15,459 functional, 18,598 visual and 1,682 crash passes](bench/wpt/0.3.0-dev.135/README.md) on the same 50,743 IDs. |
| Latest portable preview | [dev.135](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.135) | Ten [verified packages](packaging/README.md) from the same source. [Client tests](bench/dev/CONTROLLER.md) and [native timings](bench/dev/0.3.0-dev.135-repeat.md) are independent of WPT. |

- [x] Beat Blood on functional and visual totals with an independent Rust executable. Recheck with `python tests/wpt/progress.py --require-blood-lead --check-only`.
- [ ] Cover every file Chromium passes. Still missing 4,125 functional files and 5,811 visual references. All crash checks completed in budget. Use the [largest remaining groups](bench/wpt/PROGRESS.md#largest-remaining-groups) to choose the next work.
- [ ] Improve client automation and deep recursion handling. The [coverage notes](COVERAGE.md) separate extraction, smoke tests and library compatibility.

## Next work

- [x] [Repeat the 13 changed functional files](bench/wpt/diagnostics/0.3.0-dev.135/README.md) against both native builds. Five of seven losses passed on the repeat. Keep the full-run results unchanged.
- [ ] Investigate the variable media cue, cache freshness and worker fetch results. The two losses still failing on repeat also failed on dev.133 in isolation.
- [ ] Cover more Chromium passes in navigation (156), embedded content (152), scripting (133) and forms (111).
- [ ] Improve writing modes (276 missing Chromium visual passes), fragmentation (219) and multicolumn layouts (162). View transitions still miss 104 Chromium visual passes in the main directory group.
- [x] Complete all 1,682 crash checks at the original deadlines. Check this again after changes to parsing or animation sampling.
- [x] Clear all five depth timeouts and confirm continued access to the next page in the upstream suite.
- [ ] Support the cross-frame callbacks in the four remaining upstream depth checks. Preserve document and origin isolation.
- [ ] Cover the remaining 55 automation cases. Priorities include frame navigation, popup ownership, uploads and cancellation.
- [ ] Improve fresh CLI startup. Repeat all 26 speed jobs and retain unranked PDF results until the outputs are comparable.

## Original port checklist

- [x] Inventory source packages, user interfaces and reference runtime. Verify upstream SHA-256.
- [x] Build a Rust page pipeline with a shared DOM, network policy, JavaScript, actions and waits.
- [x] Port extraction from pkg/extract including structured records, tables, metadata and Markdown.
- [x] Port pkg/app page commands, batch rendering, file output, diagnostics and flags.
- [x] Render screenshots, PDFs and combined outputs.
- [x] Port HTTP jobs, sessions, CDP, WebDriver and BiDi. Exercise real client libraries.
- [x] Port MCP transports, page tools, scripts and agent workflows.
- [x] Check representative upstream behaviours, record coverage and gaps.
- [x] Benchmark the release build against the verified executable on matching inputs, checking outputs before comparing. Include samples, method and limits.
- [x] Package documentation, build instructions and results.

Each checked item above records an implemented work area. [Coverage](COVERAGE.md) lists remaining compatibility limits and [the case inventory](bench/protocol-results.json) records the individual client outcomes.

## Remaining feature work

- [ ] Extend native resource deadlines for deep JS recursion, including automation servers.
- [ ] Complete multi-frame and popup lifecycle, script world isolation and full network events.
- [ ] Extend CDP and WebDriver BiDi command coverage. Recheck unchanged-URL history traversal with the memory-bounded client.
- [ ] Close the gaps in advanced graphics, SVG, fonts, WebGL, codecs, browser storage, worker APIs and print fidelity.
- [ ] Extend authentication, agent controls and platform parity, then run the larger independent conformance suites.


## 0.2 cross-platform release

- [x] Build and test x64 and ARM64 archives for Windows, macOS, Linux glibc, Linux musl and Android CLI. Check binary formats, licences and checksums against the source revision.
- [x] Exercise the Android archives with the API 28 linker and system libraries. Physical phones and app packages remain outside the verified platform set.
- [x] Run 1,682 crash tests per browser in isolated workspaces. Keep the crash criterion separate from functional conformance.
- [x] Record 0.2.0 and Chromium across all 50,743 selected WPT files. Inspect the biggest gaps, including typed CSS and web fonts.
- [x] Publish the 0.2.0 binaries and upload checksums. Verify all eleven downloads against the public API.
- [x] Build a follow-up implementation for web fonts, stylesheet imports, numeric CSS, transform geometry and lazy JavaScript setup.
- [x] Build and check the follow-up packages on the same ten targets.
- [x] Measure Crowser against Chromium on the same pinned Web Platform Tests. Keep timeouts and failures in the denominator.
- [x] Profile JS startup, transport, visibility and capture. Recheck previous losing workloads using the unchanged inputs.
- [x] Publish verified follow-up archives, notices, checksums, per-case results and limitations.
- [ ] Close the remaining Chromium conformance gap. Functional, visual and crash counts must be checked separately.

## 0.2.2 fixes

- [x] Correct repeated global reads, default media queries and editing state. Exercise loops and setter overrides.
- [x] Evaluate an alternative Linux allocator and defer optional page setup.
- [x] Verify the package checks and repeat the same paired measurements for the fixed version.
- [x] Measure resident memory after 5,000 requests and correct delayed purging in the listener.
- [x] Repeat every native speed workload with 1,000 measured pairs. Keep the initial run.
- [x] Report all selected WPT outcomes for 0.2.2, including gains and losses.

## Remaining gaps after the 0.2.2 release

- [ ] Improve HTML element behaviour and canvas operations. The largest functional shortfalls are in html/semantics, html/canvas, encoding and frame navigation.
- [ ] Improve CSS2 layout, vertical writing modes, fragmentation, text shaping and web font selection. A total of 916 passing Crowser visual tests ended in a white image.
- [ ] Investigate the six crash-test non-passes and the remaining automation failures. The case results distinguish timeouts, process errors and ordinary assertion failures.
- [ ] Establish a clear lead on fresh CLI loopback fetch. The 1,000-pair measurement was inconclusive. PDF requires a stronger equivalence check before ranking performance.

See [the WPT report](bench/wpt/README.md), [client results](bench/protocol-results.json) and [native repeat](bench/REPLICATION.md) for the measured gaps.

## Independent engine work

- [x] Fast-forward the licence-only main branch through a4e7c78 and verify its remote tip.
- [x] Identify Chromium passes lost in Crowser and separate cases Blood also passed.
- [x] Carry document encodings into link queries and form submissions, including targeted frame navigation.
- [x] Implement image-source decoding and image bitmaps for both window and dedicated worker canvases.
- [x] Extend canvas paint, image patterns, drawing state and text support.
- [x] Add document-local fonts, native worker ports, XML parsing, transformed geometry and CSS backgrounds.
- [x] Test the service-worker and SVG paths across the independent build.
- [x] Implement first-letter layout, punctuation handling and shaped canvas text metrics.
- [x] Support completed server-sent event responses in windows and workers with native requests and reconnection.
- [x] Deliver uncompressed network events to scripts before EOF and verify cancellation, split characters, origin checks and UTF-8 reconnect IDs.
- [x] Add state-preserving DOM moves, custom element move reactions and safe handling of large explicit grids.
- [x] Build shared table tracks, measure container queries and add HTML presentational hints below author declarations.
- [x] Check synchronous child document creation, local blob loading and document writes.
- [ ] Diagnose the six non-passes on the first independent crash run.
- [ ] Reduce layout and rendering differences in the largest affected groups.
- [x] Recheck the pinned inventory for d223789 against the unchanged control IDs, including prior passes, reference mismatches, white screenshots, errors and timeouts.
- [x] Recheck the full inventory on e031853, compare both prior checkpoints and validate portable packages.
- [x] Improve clipping, CSS image fitting and transformed content with pixel tests and paired pilots.
- [x] Publish ten portable packages, exercise both Android builds, and verify every upload for 0.3.0-dev.2.
- [x] Add live form validation, font-relative sizing, indentation, CSS counters, markers and focus state.
- [ ] Check remaining image and SVG sizing issues and compare the visual regressions by ID.
- [x] Recheck the 100- and 1,000-pair native runs for aa66453. Both sets of outputs match the earlier comparison criteria.
- [x] Measure 0.3.0-dev.3 with the full original WPT inventory and verify the controls.
- [x] Finish and publish the portable 0.3.0-dev.3 packages. The Apple silicon cross-build passed binary checks on Intel macOS. It still needs a native runtime test.
- [x] Run all 40 direct upstream protocol cases on the revised controller, including concurrent clients, timeouts, events and context lifetimes.
- [x] Verify the full client matrix on the optimized controller and preserve unresolved failures.
- [x] Retain same-address history entries, dispatch popstate on traversal and accept dialog replies on active CDP sessions.
- [x] Measure ef8747c across the full paired WPT selection and archive any regressions.
- [ ] Reach Chromium coverage with the independent Rust engine. Keep gaps open until verified.

## Remaining Chromium passes after ef8747c

The [paired history](bench/wpt/PROGRESS.md) groups missing Chromium passes by area. Use the [file-level results](bench/wpt/0.3.0-dev.5/README.md) to identify both gains and regressions.

- [ ] Close 8,057 functional gaps. Start with embedded content, navigation, HTML scripts and forms.
- [ ] Close 11,080 visual gaps. Prioritize writing modes, CSS2 flow, tables, positioning and text. Inspect the 592 completely white passes separately.
- [ ] Diagnose 6 missing crash checks under the same limits. A crash check alone does not show feature correctness.
- [ ] Bring up the Apple silicon dev.3 executable on an ARM64 Mac. The cross-build verified only its binary format, linked libraries and ad hoc signature.
- [ ] Rerun the full automation matrix for the history and modal changes. The two focused passes do not modify the earlier 244-of-360 measurement.

## Active WPT goal

Beat Blood Browser on both functional WPT files and visual reftests with Crowser's independent Rust engine, then keep closing the gap to Chromium. Verify on the same complete file sets and controls, report crash checks separately, and keep the planner and work log current.

- [x] Beat Blood on functional files. The independent [dev.85 build](bench/wpt/0.3.0-dev.85/README.md) passed 15,035/21,686 files against Blood's 14,883. The strict lead is 152.
- [ ] Exceed 14,883 of 21,686 complete functional files and 17,768 of 27,375 visual comparisons in the same build. Require both leads, without changing the selection or tolerances. Track Chromium's 18,710 and 23,543 separately and compare the identities of missing passes.
- [x] Implement byte streams, reader locking, cancellation, backpressure and local transfers with Fetch and Blob integration.
- [x] Extend transfer to worker and frame boundaries.
- [ ] Improve rendering using visual comparisons from the CSS2, writing mode and text groups.
- [x] Run independent regression checks and all three complete suites with the native release flags. Publish the new comparisons, including losses.

### Work beyond 96ee925

- [x] Correct WebSocket buffering, legacy UI events, inline spacing, SVG namespace serialization, vertical sizing and canvas groups. Add regression tests including pixel checks.
- [x] Add per-document selections, editing commands and handling for ordered and parser-inserted scripts.
- [x] Check the new engine on the complete selection. Compare lost passes by ID and keep each executable separate.
- [ ] Close the remaining widely shared gaps in same-origin frame interaction, script timing, form controls, CSS sizing, layout, SVG paint and text.

### Verified at 96ee925

All 50,743 files are [accounted for](bench/wpt/0.3.0-dev.7/README.md). The next comparison is against this revision. Blood passes 4,458 functional files and 5,848 visual files that this build misses. Crowser passes 1,185 and 1,614 that Blood misses. The Chromium comparison still has 7,555 functional, 10,539 visual and seven crash passes to cover.

### Follow-up work

- [x] Support layout and paint containment, explicit intrinsic overrides and hidden-content sizing. Wire visibility checks to the actual layout.
- [x] Implement typed module loading, indexed frame windows, form data events and text-control ranges. Check pixel-aligned SVG pattern output.
- [x] Measure dev.8 and dev.9 with the complete selection. Identify missing passes separately from the total score gaps.
- [x] Verify the ten portable dev.8 downloads against the original 2b394c1 commit, including the Android command-line binaries.

### Verified at 2b394c1

All 50,743 files are [accounted for](bench/wpt/0.3.0-dev.8/README.md). The remaining file totals needed to pass Blood are 3,110 functional and 3,545 visual, assuming the current passes hold. Prioritize missing passes and investigate the 25 functional and 291 visual regressions separately.

### Timing, masking and HTTP requests

- [x] Add document-local freshness, validation, invalidation and Vary handling for eligible Fetch responses.
- [x] Render layered alpha and luminance masks, support positioned clip rectangles and preserve the union of overlapping SVG clip silhouettes.
- [x] Sample CSS animation, transition and script timing in live layout and screenshots.
- [x] Verify the combined changes on all 50,743 IDs and identify the next largest groups of failures.

### Verified at 88013a9

[Dev.9 results](bench/wpt/0.3.0-dev.9/README.md) include every ID. The remaining file totals needed to lead Blood fell to 3,000 functional and 3,372 visual. Of the 7,347 functional and 9,662 visual files Chromium passes that this build misses, Blood passes 3,682 and 4,737 respectively.

- [x] Verify the combined HTTP, masking and animation changes from 79dc205 on the fixed inventory.
- [x] Support live HTML table collections, inherited direction, relative selector invalidation, nested stylesheet encodings and SVG background sizing. Trace previous passes lost to these changes.

### Next comparison

- [x] Measure dev.12 as a single native build. Recheck table layout, global attributes, selector invalidation and scaled SVGs against the complete baseline. Compare the identities of new failures, including any new timeouts.
- [ ] Improve wrapping around floats, computed style and embedded documents. Keep the per-file limits fixed. Verify actual pixels even on groups where Crowser reports more passes than Chromium.

### Geometry and image selection

- [x] Wrap lines against CSS shapes, preserve scroll positions in screenshots and implement sticky constraints. Verify CSS positioning, composition, canvas sizing, image selection and table alignment separately.
- [x] Resolve the lost reparenting transition and test atomic moves separately. Restore both previously lost sticky references.
- [ ] Verify the combined dev.13 engine on the complete selection, including image and path shapes that were still failing in focused runs.
- [x] Implement missing XML document operations that prevent DOM Range tests from reaching their assertions.

### Verified at 79dc205

[Dev.11 results](bench/wpt/0.3.0-dev.11/README.md) cover all 50,743 IDs. The lead check requires another 2,734 functional and 3,121 visual passes. Crowser lacks 7,103 functional and 9,413 visual passes that Chromium records, including 3,545 and 4,507 that Blood also records. Compare the missing files with the next two builds. Recheck the nested frame and script changes separately.

### Text, XML and controls

- [x] Preserve CDATA boundaries, update live ranges on text splits and merges, expose part names and maintain selected option collections.
- [x] Apply line edge trimming and final-line alignment, pass paragraph direction to the shaper, then recheck earlier alignment failures.
- [x] Connect same-origin storage to the frame lifecycle, including session isolation, notification delivery and navigation. Verify independently from the WPT totals.
- [ ] Work through remaining script timing, iframe API and CSS object model failures. Keep native comparison branches tied to exact commits.

### Verified at 2b105b1

[Dev.12 results](bench/wpt/0.3.0-dev.12/README.md) cover all 50,743 IDs. Another 2,619 functional and 2,882 visual passes would give a strict lead over Blood if previous passes hold. Chromium passes 6,989 functional, 9,207 visual and four crash files that this build misses.

- [x] Align vector rasterization for fitted images and their backgrounds. The CSS Images group accounts for 97 of 105 previous visual passes lost at 2b105b1.

### Document APIs

- [x] Share storage for eligible frames. Verify sender exclusion, sandbox isolation and the event payload.
- [x] Add stable CSS rule identities, nested editing, media list mutations and capture of adopted and scoped styles. Recheck duplicate adoptions.
- [ ] Extend script access to live same-origin child documents. Preserve origin restrictions at each navigation.

### Images and scripting

- [x] Recover the 97 CSS Images regressions in a paired diagnostic. Check contain, cover, fill and clipping at exact output pixels.
- [x] Pause the HTML parser at SVG script boundaries. Run script execution and clone checks.
- [x] Carry cyclic objects, collections and typed arrays across frame and worker boundaries with transfer validation.

### Frame and worker messages

- [x] Transfer ArrayBuffers between independent worker and window realms. Check duplicate rejection before detachment, view offsets and shared backing stores.
- [x] Move local MessagePort queues and entanglement. Check identity in MessageEvent.ports.
- [x] Allow same-origin synchronous calls for serializable arguments. Reject calls into detached frames and block sandboxed access.
- [ ] Share live DOM state across same-origin frames.
- [x] Transfer MessagePorts and streams between frames and workers.
- [x] Build and verify a portable preview including the message changes. Compare the native build separately.

### Verified at 249d7d1

The [dev.13 native comparison](bench/wpt/0.3.0-dev.13/README.md) needs another 2,455 functional and 2,492 visual passes to lead Blood. Chromium passes 6,825 functional, 8,828 visual and four crash files that this build misses.

- [x] Verify the speed and output of the same dev.13 executable on every paired browser job.
- [x] Recheck dev.17 with the same 50,743 IDs and fresh timing samples.
- [x] Move queued port messages between workers and frames. Check channel identity, transferred byte buffers and transfer rollback.

### Tables and layout

- [x] Resolve shared table border conflicts, account for the winning edges during cell measurement and paint them once per grid edge.
- [x] Recheck CSS2 borders, table layout, empty tracks and spanning cells.

### Counter styles

- [x] Enable the existing Stylo rule parser, connect effective styles to generated content and implement the predefined numbering systems.
- [x] Verify the counter() and counters() functions, list markers, range, padding, fallback and extends cycles.

### Alignment

- [x] Compute fit-content dimensions for aligned blocks and absolute boxes. Resolve safe and unsafe overflow in the containing block's axes.
- [x] Check mixed writing directions and rerun existing absolute positioning and normal flow cases.

### Script regressions

- [x] Support live author objects and callbacks assigned to same-origin windows. Invalidate the references on removal and navigation.
- [x] Compare script moves across documents and inspect outstanding streaming limitations.

### Performance and coverage

- [x] Reuse the document reader where several outputs describe one page. Avoid stylesheet and URL scans for HTML-only serialization.
- [x] Compare the latest independent build with dev.17 under the same full WPT and speed controls.
- [ ] Extend frame navigation, script timing and cross-document property handling beyond the current supported subset.

### Verified at 00ca656

- [x] Verify all [50,743 paired files](bench/wpt/0.3.0-dev.17/README.md) and [all 26 timing jobs](bench/dev/0.3.0-dev.17.md) on the same native executable.
- [ ] Gain 2,233 functional and 2,248 visual passes to lead Blood, relative to this checkpoint. The missing Chromium set is 6,624 functional, 8,638 visual and four crash files.
- [x] Investigate the 80 writing-mode losses and compare against both dev.13 and dev.17.

- [ ] Resolve the 14 remaining writing-mode regressions relative to 249d7d1. The dev.23 diagnostic regained 66 earlier passes.

### Fragmentation and deadlines

- [x] Expose column fill, rules, forced breaks and line-count constraints, with matching layout, painting, hit testing and geometry.
- [ ] Improve multicolumn placement of flex and grid items and nested spanners. Recheck the full selection after changes.
- [x] Reduce copying in repeated JavaScript string additions while preserving snapshots, mixed encodings and slices. Retry the remaining crash checks with the original limits.

### Media and automation

- [x] Connect markup and script-created text tracks, load WebVTT and expose cue lists and events.
- [ ] Recheck the remaining page deadlines in a complete optimized build. One isolated improvement still needs confirmation.

- [x] Check intermediate cross-origin redirects before following them. Verify allowed and denied requests independently from the track tests.
- [ ] Verify and publish preview downloads with the updated redirect checks.
- [ ] Add decoding, playback-driven media events and caption composition. Preserve the separate text track checks.

### Typed styles and canvas

- [x] Add CSSStyleRule.styleMap and indexed iteration for typed value lists.
- [x] Add mutable typed RGB, HSL and HWB values and normalized RGBA canvas input.
- [ ] Extend typed colors, unsupported CSS properties and style invalidation. Compare missing files even when totals tie.

### Verified at 1a75c61

[Dev.23](bench/wpt/0.3.0-dev.23/README.md) needs an additional 2,092 functional and 1,675 visual file passes to beat Blood. Chromium passes 6,495 functional, 8,212 visual and four crash files this build misses.

- [x] Publish the dev.26 preview with the redirect fix. Verify ten downloads, both Android runtimes and the tag at b4357e7.
- [x] Verify dev.26 across the same complete suites, including all service worker, browser and media cases.
- [x] Include nested scrolling and overflow clips when computing intersection entries and root margins. A dev.28 diagnostic passed 65/167 observer files, up from 47 on dev.23.
- [x] Implement scroll snap positions, relative scroll stops and re-selection when geometry changes.
- [x] Anchor visible content across layout changes, including overflow-anchor exclusions.
- [x] Expose grid track measurements to the CSS object model and preserve them on layout cache hits.
- [x] Position out-of-flow elements against named CSS anchors and resolve direct fallback values.
- [x] Enforce frame embedding permissions on the final navigation response and check nested origins.
- [x] Repeat the full optimized comparison with the grid, scrolling and positioning changes.

## Full comparison at b4357e7

[Dev.26](bench/wpt/0.3.0-dev.26/README.md) still needs 1,926 functional and 1,225 visual passes to lead Blood. Chromium passes 6,350 functional, 7,775 visual and three crash files this build misses. The [100-pair comparison](bench/dev/0.3.0-dev.26.md) leaves CLI HTML, CLI loopback and HTTP DOM scripting unresolved. Keep checking outputs, timings and all WPT outcomes with the same inputs.

## DOM and visual layout

- [x] Avoid repeated range index scans on append. Verify fragment mutation records and shadow-tree callbacks.
- [x] Paint grid and flex gap decorations from layout measurements and test rule declarations.
- [x] Resolve rule lists and repetitions, and skip collapsed tracks when assigning decorations.
- [x] Track scoped custom-element registries during creation, parsing, cloning and upgrades.
- [x] Parse declarative shadow roots, support deferred registries and clone opt-in shadow trees.
- [x] Resolve more aspect-ratio and intrinsic sizing cases, including replaced elements and min/max constraints.
- [x] Defer document editing initialization until it is used. Recheck editing semantics.
- [x] Measure the optimized dev.40 build on all 50,743 IDs and both timing sample sizes. Verify the platform downloads.

## Full comparison at cb76b14

The [dev.33 report](bench/wpt/0.3.0-dev.33/README.md) needs another 1,671 functional and 1,135 visual passes to lead Blood. Chromium passes 6,131 functional, 7,690 visual and three crash files this build misses. Recheck all 50,743 files with the later DOM, CSS gaps, registry, shadow and sizing changes. Repeat the head-to-head browser jobs, checking output agreement before timings.

## Network and transforms

- [x] Support HTTP/2 WebSocket handshakes, retain HTTP/1.1 fallback and verify protocol behavior with local TLS fixtures.
- [x] Resolve CSS transform boxes, perspective and backface visibility for painting, geometry queries and hit testing.

## Dialogs and popovers

- [x] Implement native dialog and popover transitions, focus management, form submission, invokers and events.
- [x] Check top layer ordering, selectors, input, rendering and the matching WPT directory results.

- [x] Generate and paint backdrop boxes. Check intrinsic popover sizing and rerun the dialog and popover files.
- [x] Recheck the four transform regressions unrelated to deadlines.

## Custom elements and registry regressions

- [x] Give template contents an inert owner document and verify upgrades after insertion into an active document.
- [x] Implement custom element internals and state selectors. Check the shadow styling cases lost by dev.40.

## Full comparison at 384899b

The [dev.40 results](bench/wpt/0.3.0-dev.40/README.md) leave 1,552 more functional passes and 908 more visual passes to lead Blood. Chromium passes another 6,023 functional, 7,483 visual and three crash files that dev.40 misses. Check both goals with the same pinned controls on the next native run. The [1,000-pair repeat](bench/dev/0.3.0-dev.40-repeat.md) leaves fresh-process HTML timing unresolved and two PDFs unranked.

- [x] Improve fresh CLI HTML handling while retaining scripting, tree and serialization semantics.
- [x] Consolidate the changes after dev.40 into another complete native comparison.
- [ ] Finish custom element form assignment callbacks for moves and dynamic form and fieldset changes.
- [x] Extend tokenization of ordinary HTML tags with stream-boundary equivalence tests.

## Next native checks

- [x] Recheck all HTML syntax files with the native dev.46 executable and retain timed out cases.
- [x] Repeat the fixed browser jobs and the one remaining inconclusive CLI job with the same input and warmup.
- [x] Extend FileReader, Blob and worker APIs, then check the entire selected FileAPI directory.
- [x] Check canvas pixel bounds and partial writes, including offscreen canvases.
- [x] Extend canvas typography state, relative font sizes and glyph shaping.

## Remaining goals after dev.49

- [x] Keep per-file outcomes for the native dev.46 directories and the later File API and canvas changes.
- [x] Repeat all three inconclusive dev.46 timing jobs at 1,000 pairs each. Keep the loopback result open.
- [x] Rebuild dev.49 and run the entire pinned selection. Do not add the directory gains to the dev.40 results.
- [ ] Prioritize navigation and browsing contexts, custom element lifecycle, frame interactions and the remaining CSS visual differences. Continue comparing individual Chromium passes.

## Functional priority after 5bf5103

Keep the independent engine and the pinned 21,686 functional files. A strict functional lead needs at least 14,884 fully passing files. Retain all failures, timeouts and regressions. The separate two-suite goal still requires a visual lead.

- [x] Rebuild dev.49 and measure every group with the existing controls.
- [x] Support headless auxiliary browsing contexts, target keywords, name reuse and opener isolation.
- [x] Improve same-origin frame navigation and event delivery. Keep sandbox and origin protections in place.
- [x] Check functional losses and prioritize shared causes across directories, then measure the combined changes.

- [x] Bound deep custom element reactions and retest the recursive slot case.
- [x] Add validated WebAssembly compilation, numeric exports and module cloning with origin checks.

- [x] Retain WindowProxy identity across iframe navigations and defer offscreen lazy frame requests.
- [x] Recover the six canvas stroke regressions discovered by the complete dev.49 comparison.

- [x] Track joint frame session history and handle replacement during initial loads.
- [ ] Restore serialized state across document reloads and complete the remaining traversal cases.
- [x] Support Blob byte ranges, cache XHR response objects, and check upload preflights.
- [x] Add same-document and element-scoped view transitions, including callback order and actual frame capture.
- [ ] Implement named view-transition pseudo-element animations and navigation transitions.
- [x] Allow rendering at parser pauses once render blockers clear.
- [x] Carry image read permissions through canvas copies and patterns and support empty and JPEG canvas exports.
- [x] Separate image cache entries by CORS mode and defer lazy requests until near the viewport.
- [x] Decode short audio and video sources and drive media events, time ranges and playback from actual data.
- [x] Share module records and parse errors, validate dynamic imports and check module requests and redirects with CORS.
- [x] Check sandboxed session history across every affected frame and re-run navigation cases.
- [x] Parse HTML writes incrementally in child and detached documents.
- [x] Route broadcasts to same-origin peers and check worker script lifecycle and errors.
- [x] Support synchronous callbacks and live DOM references between active same-origin frames.
- [x] Parse JSON as UTF-16 data, preserve lone surrogate code units and retain the original primitive text for revivers.
- [x] Apply explicitly enabled alternate sheets and dispatch style and link load events at the right stage.
- [x] Expose keyframe rules, indexed reads and editing through the live CSSOM.
- [x] Register typed custom properties in script and at-rules, including screenshot capture.
- [x] Propagate Web Animations effect and iteration composition through interpolation.
- [x] Apply lazy loading to audio and video and propagate decoded dimensions to layout.
- [ ] Measure the next full native build with worker, frame, JSON, CSS and lazy media changes.
- [x] Implement scroll-state query matching from the live layout and scroll offsets.
- [ ] Deliver CSS animation and transition events on the document clock.
- [x] Consolidate the parser, image, media, module and document changes into a native comparison.
- [x] Apply sandbox restrictions to each committed document and preserve explicit allocator settings.
- [x] Recheck the large SVG table allocation and range mutations on a native build.
- [x] Recheck the entire dev.56 build after the window, agent cluster, cascade and iframe changes.
- [x] Measure the entire dev.60 build using the same controls and resource limits.

## Complete result for dev.49

[Dev.49](bench/wpt/0.3.0-dev.49/README.md) passed 13,756 functional files, with 1,128 more needed to lead Blood. The visual group needs another 802. Check the functional milestone independently with `python tests/wpt/progress.py --require-functional-lead --check-only`. Keep the two-suite and Chromium checks separate.

## Complete result for dev.56

[Dev.56](bench/wpt/0.3.0-dev.56/README.md) passed 14,056 of 21,686 functional files, leaving 828 to lead Blood. There are 5,375 files Chromium passed that this build missed. The 16,973 visual passes include 499 white matches. Another 796 visual passes are needed for a strict lead on that group.

## Complete result for dev.60

[Dev.60](bench/wpt/0.3.0-dev.60/README.md) passed 14,147 functional files and 17,039 visual pairs. To lead Blood it needs at least 737 additional functional passes and 730 additional visual passes. The next native comparison uses ac3fca4. Do not add individual diagnostics to these numbers.

## Complete result for dev.65

[Dev.65](bench/wpt/0.3.0-dev.65/README.md) passed 14,394/21,686 functional files. Blood is ahead by 489. A strict lead needs 490 additional passes. Chromium passes 5,072 files Crowser misses. The same build passed 17,052 visual pairs, including 504 white matches, and 1,680 crash checks. The next full build uses b016285.

## Animation event diagnostics

Recheck transition interpolation and composition deadlines under release optimization. Continue with document refresh and referrers. The dev.72 run does not include [scroll state](bench/wpt/diagnostics/0.3.0-dev.73/README.md) or lifecycle events.

## Frame navigation

Declarative refresh now passes all parsing variants. Check sandboxed documents with `allow-same-origin`, opener policy changes, and newly named form targets. Keep each test directory separate from the complete result.

## Popup policy and document access

Test group switches, iframe access and popup names in the next complete run. Extend system color selection to page metadata and improve the typed CSS property map.

## Page color schemes and typed CSS

Every metadata color-scheme file passed. Typed OM reached 243/340. Next fix duplicate response field handling, script-free refresh and popup lifetime. Then address declarative DOM updates.

## Functional result pending the visual run

The dev.72 native functional run completed with 14,585 passes. A strict Blood lead requires another 299. Verify all subsequent changes on one source revision and keep partial directory diagnostics out of the total.

## Complete dev.72 measurement

[Dev.72](bench/wpt/0.3.0-dev.72/README.md) passed 14,585 functional files, 17,056 visual pairs including 504 white matches and 1,680 crash checks. Strict leads need 299 more functional passes and 713 more visual passes. Chromium passed 4,921 functional files the Rust engine missed. Keep targeting the functional deficit first.

## Next native build

Include scroll state, CSS events, top-level and frame refresh, opener lifetime, color schemes, typed CSS and parser updates. Continue with observer visibility and storage. Recheck HTML parsing timeouts in the native run.

## Observer visibility

The dev.79 native comparison uses 99d1992, before observer visibility. Retest its four parsing deadlines. The next feature work covers storage usage and quota errors in documents and workers.

## Storage and layout

Recheck simultaneous quota allocation and inherited origins on the next native build. Work on the first and last baseline groups shared by Grid and Flexbox.

## Baseline alignment

Dev.82 gained 16 alignment files over dev.72. Continue with inherited document base URLs, script-created documents and HTML query encoding. Preserve UTF-8 component setters.

## Document URLs

Run HTML URL and URL API diagnostics, then check the changes against the full native inventory. Next resolve the initial foreground through the used color scheme and broaden style parsing.

## Foreground and CSS parsing

Use CanvasText for explicit initial foregrounds. Verify the native case together with the isolated URL deadlines. The functional milestone is reported separately from the simultaneous visual and functional goal.

## Version for joint verification

Use a single dev.85 source for the next 50,743-file evaluation and the portable preview. Verify the functional goal against the unchanged Blood control. Record the per-file comparison, platform jobs, archive manifests and release digests.

## Full dev.79 result

[Dev.79](bench/wpt/0.3.0-dev.79/README.md) reached 14,832 functional passes, 51 behind Blood. The strict functional target remains 14,884. Use the complete dev.85 run at 1454fd5 to test the next six revisions. Do not add local diagnostic gains to dev.79.

## Portable dev.85

- [x] Build and verify ten packages from 1454fd5. Exercise both Android Bionic targets and run the Windows x64 and Linux musl x64 packages locally.
- [x] Publish the [preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.85), verify the public tag and compare all eleven asset digests.

## Verified dev.85 milestone

- [x] Run every selected ID and check the published summaries. The functional gate passes at 15,035 of 21,686, ahead of Blood by 152. Chromium passes 18,710.
- [ ] Retain the functional lead while recovering the ten lost passes, including flex baseline layout, frame content and cue scheduling.
- [x] Close the dev.85 visual deficit. Dev.98 gained 922 visual matches over dev.85 and leads Blood by 242.
- [ ] Address the 4,508 functional and 7,271 visual Chromium passes still missing. Crash checks remain separate.

## Dev.85 speed comparison

- [x] Check the WPT binary digest and comparable output signatures, and run all 26 jobs with 100 and 1,000 pairs. The repeat gave 22 wins and two inconclusive outcomes in 24 comparable jobs.
- [ ] Improve fresh CLI startup for short HTML jobs. Check document equivalence before ranking the two PDF jobs.

## Visual conformance after dev.85

- [ ] Split inline boxes around in-flow block descendants and keep their fragments addressable for geometry and painting.
- [ ] Correct bidirectional placement of atomic boxes, vertical and sideways flow, and text wrapping.
- [ ] Investigate multicolumn fragmentation, positioned descendants, motion paths and other shared reference failures.
- [x] Recheck the same complete 50,743 IDs against Blood and Chromium. Maintain the functional lead and keep visual matches, blank matches and crash outcomes separate.

- [x] Dev.86 splits nested inline boxes and resolves bidirectional inline objects. The normal-flow diagnostic reached 723/795. Verify again in the combined native run.

- [x] Added principal flow propagation and sideways layout. Retest the remaining upright text case and inspect how intrinsic dimensions affect replaced elements.

- [x] Separate canvas buffer dimensions from layout and recheck the generated sideways text regression.
- [ ] Paint embedded documents, then extend motion path geometry and fragmentation.

- [x] Paint embedded documents and recheck the initial empty document regression. Next implement CSS motion paths.

- [x] Add offset paths and exercise visual and functional cases.
- [ ] Verify the five revisions together under the native profile, including the motion interpolation deadlines. Check multicolumn continuation and overflow geometry next.

- [x] Include positioned overflow when assigning fragments. Check fragment expansion, spanners and wrapping next. Keep both Blood thresholds and the matched Chromium pass set in view.

- [x] Expand fragmented containers around early breaks. Next cap expansion at CSS maximums and add column rows.

- [x] Add wrapped rows, shorthand resets, maximum height handling, intrinsic spanners, tab stops and line-break anywhere. Next connect SVG presentation attributes and CSS transforms to rasterization.

- [x] Connect SVG transforms to CSS and verify attribute preservation. Next improve automatic insets for grid, flex and block descendants.

- [x] Align hoisted absolute children in the original formatting context. Next wire selected image-set densities into painting and expand gradient rendering.

- [x] Paint image sets and gradient geometry. Next map DOM range boundaries onto the shaped glyph clusters and implement the highlight registry.

- [x] Add text interval geometry, custom highlight registries and point queries. Next paint highlight layers and selection and expose named computed styles.

- [x] Paint named highlights and selection. Validate the combined dev.98 source under the native configuration on all 50,743 IDs and check the 10 portable archives separately.
- [x] Require positive functional and visual leads over Blood, track all Chromium-only passes, and retain the prior release as a control.

- [x] Include transformed descendants in scroll extents and support negative scroll axes. Next animate smooth scrolls and implement completion and interruption across independent ports. Dev.99 follows the measured dev.98 source.

- [x] Animate scrolling and report completion or interruption. Next connect same-origin frame geometry and computed styles to the child viewport.

- [x] Verify dev.90 native functional, visual and crash totals together. Recovered all motion-path debug timeouts on the native build. The visual lead requires 249 additional files. Continue the separate dev.98 comparison with the same control IDs.

- [x] Add child frame computed styles and size queries using the frame’s viewport. Next implement resolved CSS inset values in positioned layout.

- [x] Resolve CSSOM inset values and shorthands. Next apply named anchor positioning fallbacks at the CSS fallback cascade level.

- [x] Add scoped fallback rules and remeasure sizes. Next correct alignment within position-area tracks and apply position-visibility to rendering and pointer hits.

- [x] Add physical area geometry, visibility and pointer suppression. Next connect the control renderer to captures and orient controls on vertical axes.

- [x] Share form-control rendering and verify appearance changes. Next resolve anchor offsets within the selected position area and retain successful placements across frames.

- [x] Publish the ten dev.98 packages for Windows, macOS, Linux GNU, Linux musl and Android CLI. Verified SHA-256, platform and source identity for all archives.

- [x] Recover the position-area-anchor scroll regression and preserve the last placement during layout updates. Recheck all files for the current main engine alongside the dev.98 preview.

- [x] [Dev.98](bench/wpt/0.3.0-dev.98/README.md) passes both Blood file-count gates on a single native binary. Leads of 240 functional and 242 visual files. A separate common nonwhite selection favors Crowser by 103.
- [ ] Close the 107-file deficit when discounting each browser’s own all-white matches. Check progress on dev.106. Target the 4,425 functional and 6,343 visual Chromium-only passes and two outstanding crash deadlines.

- [x] Improve nested DOM construction and cloning while retaining cycle prevention. Next address CSS hover and text editing in real browser clients.

- [x] Check controller text input and hover against both upstream clients. Next expose caret positions from rendered text, including shadow-root retargeting.

- [x] Recover all six selected caret-position cases. Next correct Selection event scheduling, bidi movement, table whitespace and invalid node errors.

- [x] Verify directional selection and control selection events. Next include overlapping boxes, SVG shapes and shadow tree scoping in elementsFromPoint.

- [x] Traverse the paint order for overlapping pointer targets. Next connect SVG hit testing and script geometry with the renderer’s transforms.

- [x] Dev.112. Use local SVG bounds and transformed glyph clusters for element and Range geometry and handle image maps in hit testing. Validate transformed text, stroke-only paths and rounded boxes.

- [x] Dev.106. Retain a lead on both main WPT totals and the two comparisons excluding white reference matches. Keep the full set of per-file failures and deadlines visible.
- [x] Dev.112. Compare the exact 466a5c8 native build on WPT, upstream clients and extraction. Verify all ten portable archive digests, source and architecture. The next preview and timing comparison will include the additional changes through dev.116.

- [x] Dev.113. Correct orthogonal block sizing, inline bidi isolates and overrides, RTL whitespace and plaintext paragraph direction. Validate all selected writing-mode tests and white-space visual comparisons independently from the full release run.

- [x] Dev.114. Implement Fetch body textStream, Headers ByteString conversion ordering and lossless Response.json serialization. Keep the debug deadlines separate from the full release results.

- [x] Dev.115. Implement text emphasis, ruby geometry and text decorations. Retain the full gains and losses for both test directories.
- [ ] Improve overlapping ruby bases, annotation margins and multi-level ruby, including visual cases that regressed as annotations began occupying line space.

- [x] Dev.116. Recover SVG hit-test coverage and pass all eight masking hit tests in the debug directory check.
- [x] Rebuild dev.116 natively and for the ten portable targets. Check all 50,743 WPT IDs, extracted data and controller cases. Compare both timing sample sizes on the same native executable.

## Controller follow-up

- [x] Dev.117. Preserve live promises for later CDP commands and handle selector timeouts on both browser and page transports. Keep the dev.116 measurement separate.

- [x] Dev.118. Report subresource and redirect activity through CDP, retain bounded response bodies, and verify against upstream automation cases.

- [x] Dev.119. Fix cookie context selection and expired-cookie restoration. Check scope, expiry and storage state through CDP and the upstream clients.

- [x] Dev.120. Support typed console arguments, exception events and client bindings across navigation. Protect accessor properties from preview reads.

- [x] Dev.121. Support independent old and new participant layers for view transitions. Record complete directory measurements and preserve errors.

- [x] Dev.122. Move OffscreenCanvas and ImageBitmap values across workers and verify actual pixels, sender detachment, failed transfers and alias preservation.

- [x] Dev.123. Preserve modern canvas colors and handle unresolved colors and empty vectors without a panic or an incorrect load failure.

- [x] Dev.124. Recompute tree-dependent keyframes without losing script control of CSS animations.

- [x] Dev.125. Keep natural grid image sizes, apply explicit stretch constraints and protect form control layout.

- [x] Dev.126. Check typed module requests on the wire, defer nested module execution and verify the full script and Fetch metadata directories.

- [x] Dev.127. Preserve per-target device and regional settings across navigation and check summer and winter times and invalid-zone rejection.

- [x] Dev.128. Apply offline mode to the page network stack and verify failure events and recovery with both automation clients.

- [x] Dev.129. Add in-memory clipboard and position controls with per-origin and per-context permissions. Check revocation and isolation.

- [x] Dev.130. Deliver socket frames without requiring another CDP command and preserve debugger session ownership on detach.

- [x] Dev.131. Keep live controller pages responsive under repeated channel traffic and preserve clock control.

- [x] Dev.132. Fix repeated color transition interruptions, preserve the single active effect and check intermediate samples.

- [x] Dev.133. Eliminate repeated attribute cloning in HTML formatting and check reconstruction when order differs.
- [x] Verify dev.133 on 50,743 WPT IDs, 360 client cases and 364 extraction inputs. Complete both timing runs and check the ten portable archives.
- [x] Publish dev.133 and verify the remote tag and all 11 uploaded assets.

- [x] Dev.134. Account for recursive JSON and array processing in the runtime limit, restrict computed pseudo-element syntax and enforce link ownership. Test continued page use after a RangeError.
- [x] Verify dev.135 against the full WPT selection, recursion suite and client cases, then compare with the dev.133 preview.

- [x] Reject dev.134 as a release candidate after the upstream depth suite reported a stack overflow. Add limits for nested dynamic code and regular expressions and test error recovery in dev.135.

- [x] Publish dev.135 for all ten portable targets. Verify the remote tag, the checksum manifest and each uploaded archive.

## Full release work log

- [x] Support early same-origin frame script access, callbacks, constructors and proxy references. Keep the upstream smoke result open pending the full optimized run.

- [x] Support URL fragment targets, focus, viewport history restoration and cross-window event listeners. Verify the four affected WPT groups and ordinary script clients.

- [x] Implement queued script URLs, document replacement and form navigation ordering. Retest the full optimized depth suite.

- [x] Add popup feature parsing, geometry, blank-window initialization, proxy identity and close events.

- [x] Run the outgoing frame lifecycle, preserve document identity on load and unload and test event cancellation and visibility.

- [x] Preserve HTTP and XHR field metadata, decoding, progress, status and event order. Verify in a loopback test and measure the header and timer cases.

- [x] Support window.stop, keep native stream records private, and add separate reports for repeated and fixed controls.

- [x] Preserve line membership, fragmented baselines and fieldset legend placement across layout and painting. Check scroll offsets against Chrome.

- [x] Use stable CSS order, preserve static positions across columns and independently fragment parallel flex lines. Compare the full optimized network directories and retain the per-file results.

- [x] Resolve visible intersections, stroke extents and gaps across grid and multicolumn breaks. Restrict compositing work for empty translucent boxes and rerun the visual groups.

- [x] Support native and controller-intercepted drags, live transfer items and file pickers. Test both the default restrictions and explicit local-file mode.

- [x] Give DevTools stable child-document and execution identifiers, accurate frame ownership, nested input coordinates and frame lifecycle notifications.

- [x] Expose live popup targets and preserve their contents and communication across opener navigation. Exercise both CDP and ordinary upstream clients.

- [x] Retest the corrected client controls. Implement accessibility queries, trace snapshots, PDF destinations and attachment and blob downloads.

- [x] Update embedded viewport geometry independently from capture, measure child observer targets and support controller responses to beforeunload.

- [x] Measure classic script calls and CSS matching on demand. Verify UTF-16 source retrieval, per-session counts and context cancellation on real upstream clients.

- [x] Handle opt-in document authentication, disallow challenge reuse and verify header removal on a cross-origin redirect.

- [x] Attach debugger sessions to dedicated worker realms and verify live handles, promise settlement, console messages and termination.

- [x] Move CDP subresource interception off the page's JavaScript globals, retain MIME checks and accept out-of-order answers.

- [x] Enforce document policies on common script, style and connection paths. Fix blank navigations after cancellation and disabled submitters.

- [x] Route controlled iframe and stylesheet requests through service workers with network fallback, client identity and unregister coverage.

- [x] Isolate debugger globals and node wrappers, restore event identity across worlds and verify renderer disposal and reload.

- [x] Keep a modal script suspended during navigation and evaluation in a second tab. Validate prompt results and both tabs’ retained state.

- [x] Archive [the complete third checkpoint](bench/wpt/0.3.0-rc.3/README.md) and [fresh browser reruns](bench/wpt/0.3.0-rc.3/RECHECK.md). Recheck local backgrounds, generated order and contained fieldsets.

- [x] Verify error arguments, print lifecycle, initial media seeks and pending tracks. Recover adjacent WebVTT cues and dispatch pause-on-exit during normal playback.

- [x] Profile cold starts and HTML serialization. Verify passive document output, form script insertion from isolated worlds and text wrapping under a restrictive policy.

- [x] Add a common three-browser CDP timing harness. Keep default and file-enabled automation results separate and enforce stylesheet origin checks.

- [x] Refresh grid sizing caches and verify self-relative placement on perpendicular axes. Keep controller-provided headers and JavaScript overrides scoped to the target.

- [x] Implement forced measurement for skipped contents while preserving paint and hit testing. Exercise intrinsic sizing, visibility changes and focus across 124 functional checks and 152 visual references.

- [x] Avoid extra thread setup for bounded passive reads and test one fetch per page, scripted fallback and deadline handling.

- [x] Draw box shadows, backdrop effects and CSS shape paths. Retest local fragment hit testing, reference filters and composited masks. Record both default and opt-in client runs.

- [x] Resolve anchor math and rule edits, handle placement in scrollers and measure highlights with the selected text run’s metrics. Compare the adjusted overflow behavior directly with Chrome.

- [x] Exercise no-CORS and CORS decisions with redirects. Verify dedicated and shared worker script failures and transferable image graphs.

- [x] Prepare native rc.7 with progressive response handling, preserved field case and integrity checks. Validate chunk timing and new connection retry behavior against a loopback server.

- [x] Recover input state, checkedness and form ownership. Connect constraint selectors and editable selectedcontent. Recheck the focused control and registry groups.

- [x] Preserve the preview smoke tests and notices for stable releases. Check the upload channel, metadata, architecture and hash inventory.

- [x] Handle shadow-adjusted events and live SVG, intersection and resize observations. Check repeated size object identity and depth-limited notification delivery.

- [x] Check referrer policies and module preload reuse on two origins. Validate repeated DevTools evaluations, including identity, single-pass getters and new lexical bindings.

- [x] Check navigation transitions on two loopback origins and compare scoped registry, clone, import and select behavior with matching WPT files.

- [x] Check extended canvas colors, focus rings, transfer semantics and non-ASCII line breaking against the same WPT IDs and selected direct Chrome probes.

- [x] Freeze 0.3.0 after checking the rendered text rules, live frame differences on two origins, client integrations, Rust tests and the release notices.

- [x] Exercise the separate upstream MCP transport test with its original TypeScript SDK clients. Record initial gate failures and keep the first full run separate from the release.

- [x] Compare the two Linux x64 release downloads with Blood. Retain both raw timing sets and the separate 5,000-pair follow-up for the inconclusive native Markdown case.

- [x] Run WPT and both controller policies independently on a published Linux x64 download. Record the missed SVG capture without changing the original result.

- [x] Build the 92 script app cases, reproduce the Angular class initialization failure and verify the fix on both routes.

- [x] Test input-driven array iteration, record shapes, class reentry and text geometry. Check 2,374 text/layout and 633 collection/DOM files before the first heavy-script build.

- [x] Check stable sorting and callback behavior against sparse arrays, comparator mutations and exceptions. Generate equivalent keyed React, Preact, Svelte and Vue workloads.

- [x] Record 240 framework measurements per engine, including row verification and per-round measurements. Profile repeated React and Preact updates and keep profiling samples separate from release timings.

- [x] Verify enumeration changes against deletion, masking, proxy traps, generator suspension and 641 executable language cases.

- [x] Record the [first optimized JavaScript results](bench/js/0.3.1-dev.1/README.md) and the [framework comparison](bench/js/0.3.1-dev.1/FRAMEWORKS.md) with all raw measurements. Continue work on eight heavy interactions and all twenty framework timings behind Blood.

- [x] Verify function argument behavior, native wrapper identity, slot propagation and closed-root paths. Compare the 264 selected Shadow DOM and DOM events files to the stable release.

- [x] Prepare 0.3.1-dev.2 with object, callback, property, collection, text and loading-document improvements. Verify updated frame ordering, same-width descriptor changes and exact paint on replacement.

- [x] Complete [WPT on the first checkpoint](bench/wpt/0.3.1-dev.1/README.md), retain the [unmodified outcome and repeats](bench/wpt/0.3.1-dev.1/REGRESSIONS.md) and verify [live connections](bench/dev/0.3.1-dev.1-cdp-latency.md).

- [x] Validate all three script groups by binary, driver, revision, status and test identity. Retain the [expanded baseline](bench/js/0.3.0/TEST262.md).

- [x] Verify all 56 script-movement WPT files and five frame and parser loopback suites on the scheduler changes. Preserve the partial-response limitation in the engine notes.

- [x] Run [dev.2 interaction](bench/js/0.3.1-dev.2/README.md), [framework](bench/js/0.3.1-dev.2/FRAMEWORKS.md) and [language](bench/js/0.3.1-dev.2/TEST262.md) checks. Keep the Svelte regression visible.

- [x] Check all 13 viewport state changes, CSSOM mutation order, prototype identity, numeric ordering, line placement and DOM journal rollover for the third native build.

- [x] Publish [the second native WPT check](bench/wpt/0.3.1-dev.2/RECHECK.md), [Fetch repeat](bench/wpt/0.3.1-dev.2/REGRESSIONS.md), [separate XHR repeats](bench/wpt/0.3.1-dev.2/xhr-repeats.csv) and [DevTools sample](bench/dev/0.3.1-dev.2-cdp-latency.md).

- [x] Verify the [dev.3 interactions](bench/js/0.3.1-dev.3/README.md) and [changed-input paired runs](bench/js/0.3.1-dev.3/PAIRED.md). Keep the Svelte move regression as well as the two confirmed wins over Blood.

- [x] Record [all 360 dev.3 client outcomes](bench/dev/0.3.1-dev.3-protocol.json) with both access settings, matching case names and prior control outcomes.

- [x] Prepare 0.3.1-dev.4 after checking script setup isolation, array species, before/after styles, fractional text geometry, root margins, fixed layers and line height. Recheck all visual categories on the native build.

- [x] Check [dev.3 WPT](bench/wpt/0.3.1-dev.3/README.md), [all five repeats](bench/wpt/0.3.1-dev.3/REGRESSIONS.md) and [live DevTools](bench/dev/0.3.1-dev.3-cdp-latency.md), fast-forward main through the measured Rust source and keep Chromium parity open.

- [x] Check [dev.4 JavaScript](bench/js/0.3.1-dev.4/README.md), [paired builds](bench/js/0.3.1-dev.4/PAIRED.md) and [selected Test262](bench/js/0.3.1-dev.4/TEST262.md). Profile the remaining React, Preact, Vue and Svelte costs.

- [x] Preserve line, node and object identity across supported updates. Reproduce and repair both outstanding dev.3 repeat failures in isolation. Confirm after the next native build.

- [x] Compare [dev.4 controller behavior](bench/dev/0.3.1-dev.4-protocol.json) with the pinned controls, including default and opt-in file access.

- [x] Check the new stack transfers, joint iterators, line alignment, viewport backgrounds, trimming, and HTML encoding prescan in the 491-test pre-build run. Remeasure on native dev.5.

- [x] Record [dev.4 results](bench/wpt/0.3.1-dev.4/README.md), [repeat outcomes](bench/wpt/0.3.1-dev.4/REGRESSIONS.md), [paired Chrome and Blood controls](bench/wpt/0.3.1-dev.4/RECHECK.md) and [live DevTools](bench/dev/0.3.1-dev.4-cdp-latency.md).

- [x] Report [dev.5 interactive results](bench/js/0.3.1-dev.5/README.md), [Test262](bench/js/0.3.1-dev.5/TEST262.md), [controller outcomes](bench/dev/0.3.1-dev.5-protocol.json) and the [paired Preact restore regression](bench/js/0.3.1-dev.5/PAIRED.md).

- [x] Record [dev.5 WPT](bench/wpt/0.3.1-dev.5/README.md), [rechecks](bench/wpt/0.3.1-dev.5/RECHECK.md), [all lost files](bench/wpt/0.3.1-dev.5/REGRESSIONS.md) and [DevTools latency](bench/dev/0.3.1-dev.5-cdp-latency.md). Verify the form fixes separately on the next native binary.

- [x] Test handler order, argument ownership, document and fieldset collections, static query identity, text frame loads and autofocus. Reproduce all five persistent dev.5 losses and check the subsequent fixes in isolation.

### Remaining work after the first six hours

- [x] Recheck the next native binary against all 50,743 IDs. Count both per-file gaps and totals, including the previous form and frame failures.
- [x] Measure repeated DOM replacement with the same binary and fixture hashes, and check style reuse on detached and reattached elements.
- [x] Recheck all nine interactions, 20 keyed application operations, 92 application outputs, the complete selected JavaScript test inventory and the live browser clients. Prioritize the Preact restore regression and outstanding gaps to both controls.
- [x] Preserve portable builds, minimize accumulated local build files, and fast-forward main only after verification. Keep the Chromium parity check open while any Chrome passes are missing.

- [x] Publish [100 pairs](bench/dev/0.3.1-dev.5.md), [1,000 pairs](bench/dev/0.3.1-dev.5-repeat.md) and the quiet [long-page baseline](bench/js/0.3.1-dev.5/REPLACEMENT.md) at a verified WPT binary hash.

- [x] Verify the compact style store through repeated detach, reinsertion and journal rollover. Check 6/6 empty-URL history files, the complete 505-test build, formatting and Clippy before the native timing pass.

- [x] Record dev.6 [paired interactions](bench/js/0.3.1-dev.6/PAIRED-INTERACTIONS.md), [frameworks](bench/js/0.3.1-dev.6/PAIRED.md), [replacement memory](bench/js/0.3.1-dev.6/REPLACEMENT.md) and all controller checks. Keep optimizing the five slower Blood interactions and all four frameworks.

- [x] Verify the revised call path and property descriptors, 18 additional line-box passes, and the named navigation and refresh behavior. Run separate async checks without changing historical Test262 counts.

- [x] Record [dev.6 WPT](bench/wpt/0.3.1-dev.6/RECHECK.md), [all losses](bench/wpt/0.3.1-dev.6/REGRESSIONS.md) and [controller timing](bench/dev/0.3.1-dev.6-cdp-latency.md). Check the refresh fix again on the successor before promoting main.

- [x] Complete the first independent IndexedDB diagnostic without changing the primary 50,743 IDs. Track misses by ID, including control-only passes.

### Second half of the JavaScript rendering sprint

- [x] Recheck dev.7 in the full WPT, script, live browser and framework suites. Repeat each newly lost file. Promote the verified state after the refresh regression clears.
- [x] Verify IndexedDB origin isolation, error propagation, upgrade rollback, active transactions, ordered requests, clone types and cursor movement. Compare all 829 supplementary IDs on native Linux builds with the two controls. Keep these counts separate.
- [x] Profile row construction and template layout separately. Reduce setup costs for keyed updates, styles, event dispatch, selectors and captures without skipping geometry, text shaping or user handlers.
- [x] Recheck timing with balanced browser order, paired build comparisons, full WPT and control-only counts. Verify scope, storage use and fast-forward history.

- [x] Record [dev.7 timings and outputs](bench/js/0.3.1-dev.7/README.md), [direct build comparison](bench/js/0.3.1-dev.7/PAIRED.md) and [the async supplement](bench/js/0.3.1-dev.7/ASYNC.md). Keep the Vue move regression visible.

- [x] Test ephemeral IndexedDB and file and geometry cloning across origins and workers. Check sparse layout storage on replaced and reattached rows before benchmarking.

- [x] Verify [dev.7 WPT totals](bench/wpt/0.3.1-dev.7/RECHECK.md), [losses](bench/wpt/0.3.1-dev.7/REGRESSIONS.md) and the [controller](bench/dev/0.3.1-dev.7-cdp-latency.md), then promote the source and application reports through fcf707a.

- [x] Publish the [control coverage report](bench/wpt/0.3.1-dev.7/COVERAGE.md) with separate strict gates for Blood, Chrome and the union.

- [x] Measure the interpreter’s common operations, check both positive and negative comparisons, preserve nested event paths and recover the shifted inline text regression before the next native timing pass.

- [x] Measure the [dev.8 interaction](bench/js/0.3.1-dev.8/README.md), [keyed application](bench/js/0.3.1-dev.8/FRAMEWORKS.md) and [long-lived page](bench/js/0.3.1-dev.8/REPLACEMENT.md) outcomes with the new layout maps and IndexedDB.

- [x] Implement targeted text reflow, per-record IndexedDB snapshots and cross-frame cloning. Expose the white corner-shape matches in the published audit and test visible contours against the original references.

- [x] Record dev.8 [WPT](bench/wpt/0.3.1-dev.8/README.md), [remaining gaps](bench/wpt/0.3.1-dev.8/COVERAGE.md), [IndexedDB](bench/wpt/0.3.1-dev.8/indexed-db/README.md) and [corner pixels](bench/wpt/0.3.1-dev.8/CORNERS.md). Check the independent painter on the next build that contains it.

- [x] Retain the [dev.9 regression](bench/js/0.3.1-dev.9/PAIRED-INTERACTIONS.md). Verify the repaired lowering with a guarded numeric comparator and rerun native sorted-output measurements on dev.10.

- [x] Publish [dev.9 WPT and timings](bench/wpt/0.3.1-dev.9/README.md) and all ten [lost-file checks](bench/wpt/0.3.1-dev.9/REGRESSIONS.md). Confirm main advanced only through dev.8 while testing the sorter repair.

- [x] Check DOM geometry, direct calls and script exception reporting, and compare the restricted HTML parser against the normal tree builder. Verify the whitespace-sensitive absolute layout case against Chrome and the original WPT IDs.

### Final five hours

- [x] Verify dev.10's repaired numeric comparison and text reflow against both dev.8 and dev.9. Record all native timings and the remaining per-file Blood and Chrome gaps, including the IndexedDB supplement.
- [x] Compare dev.11's direct JavaScript calls, fragment parsing, CSS positioning and geometry on the unchanged applications, script selections and WPT lists. Retain all failed IDs even when a replay passes.
- [x] Measure standard DOM collection iteration and weak symbol references. Preserve author-defined accessors, dynamic mutations and normal proxy behavior. Check the remaining visual corner and database misses with the same deadlines.
- [x] Prioritize the slowest interactions on the final native build. Repeat the controller, command-line, framework, browser and coverage reports. Verify the final fast-forward on GitHub. Remove temporary profiling and build files while retaining source, raw results and the portable release.

- [x] Publish [dev.10 interaction and framework measurements](bench/js/0.3.1-dev.10/README.md) and [controller comparisons](bench/dev/CONTROLLER.md), including a direct rerun against the last version before the sorting regression.

- [x] Check WeakRef lifetime, iterator observers, clipped radii, curve joins and inert request state after frame removal. Keep the diagnostic profiler separate from all measured releases.

- [x] Run the 113-case corner audit, restore exact stationary shape interpolation, test attribute behavior against Chrome and verify local assignments and adjacent VM instructions. Check dev.12 again on the native build.

- [x] Publish dev.10 [matched WPT comparison](bench/wpt/0.3.1-dev.10/RECHECK.md), [same-file gaps](bench/wpt/0.3.1-dev.10/COVERAGE.md), [visible corner audit](bench/wpt/0.3.1-dev.10/CORNERS.md), [IndexedDB](bench/wpt/0.3.1-dev.10/indexed-db/README.md) and [DevTools timings](bench/dev/0.3.1-dev.10-cdp-latency.md). Verify main through dev.10.

- [x] Publish [dev.11 script and rendering timings](bench/js/0.3.1-dev.11/README.md), [paired results](bench/js/0.3.1-dev.11/PAIRED-INTERACTIONS.md) and [protocol outcomes](bench/dev/0.3.1-dev.11-protocol.json). Record both upstream smoke failures before a quiet repeat.

- [x] Verify dev.13 text record reuse, event and setter semantics, XML namespaces and per-sibling mutation records. Preserve both the original language sample and the separate async sample in the next comparisons.

- [x] Record [dev.11 WPT results](bench/wpt/0.3.1-dev.11/RECHECK.md), [replays](bench/wpt/0.3.1-dev.11/REGRESSIONS.md), [coverage](bench/wpt/0.3.1-dev.11/COVERAGE.md), [IndexedDB](bench/wpt/0.3.1-dev.11/indexed-db/README.md) and [controller timing](bench/dev/0.3.1-dev.11-cdp-latency.md). Keep a separate quiet smoke result and hold the two form sizing cases for correction.

- [x] Publish [dev.12 interactions](bench/js/0.3.1-dev.12/README.md), [language checks](bench/js/0.3.1-dev.12/TEST262.md), [paired results](bench/js/0.3.1-dev.12/PAIRED-INTERACTIONS.md) and [controller checks](bench/dev/0.3.1-dev.12-protocol.json).

- [x] Add separate CSS imports, script scheduling and the CSSOM object graph. Compare imports and navigation event order on the original WPT URL groups. Add supplemental numeric JavaScript checks and retain earlier timeouts.

- [x] Preserve imported CSS dependencies and JS-visible rule identities. Check 11 import files, 12 history event-order files, empty hash, retained child style changes, independent origins and live page declarations. Keep the release and primary experiment versions separate.

### Remaining comparisons and storage

- [x] Complete the matched dev.12 and dev.13 comparisons, keeping the original attempts and all repeats. Verify the dev.12 corner diagnostic against both versions that drew visible output.
- [x] Compare the typed-array and assignment paths in the optimized dev.14 browser. Verify the restored styling, navigation and import cases in the full run.
- [x] Measure the cost of repeated commands and one batched script with the same inputs. Use the observations and framework profiles for the final performance changes.
- [x] Check the current engine on all controller, interaction and framework operations. Run independent 100-pair and 1,000-pair command-line and HTTP comparisons. Report the remaining individual Blood and Chrome passes.
- [x] Publish the final results and fast-forward the verified source on main. Remove only generated caches and obsolete diagnostic binaries and remeasure available storage.

- [x] Validate the final dev.14 source under both the root suite and 68 DOM, style, layout and web library tests. Keep style invalidation for actual upgrades and compare their geometry to Chrome.

- [x] Publish [dev.12 WPT](bench/wpt/0.3.1-dev.12/RECHECK.md), [retries](bench/wpt/0.3.1-dev.12/REGRESSIONS.md), [visible corner results](bench/wpt/0.3.1-dev.12/CORNERS.md), [IndexedDB repeats](bench/wpt/0.3.1-dev.12/indexed-db/REPEAT.md) and [DevTools timing](bench/dev/0.3.1-dev.12-cdp-latency.md). Compare main with the measured source.

- [x] Publish [dev.13 heavy interactions](bench/js/0.3.1-dev.13/README.md), [paired changes](bench/js/0.3.1-dev.13/PAIRED.md), [controller compatibility](bench/dev/0.3.1-dev.13-protocol.json) and the [batching experiment](bench/js/0.3.1-dev.13/ROUND-TRIPS.md).

- [x] Exercise contextual scripts, overlapping navigation, inline style updates, form event constructors and browser default styles against Chrome and the original focused WPT groups. Keep the native deadline check open.

- [x] Validate the dev.15 source in the project and four component suites, profile event dispatch, keep custom events observable to registered listeners and check automatic inline handler registration against Chrome.

- [x] Verify dev.14 against the original numeric variants, all 829 IndexedDB files and the 360 controller checks with and without local files. Launch the portable CLI build for the final sprint source.

- [x] Publish [dev.13 WPT](bench/wpt/0.3.1-dev.13/RECHECK.md), [same-file coverage](bench/wpt/0.3.1-dev.13/COVERAGE.md), [retries](bench/wpt/0.3.1-dev.13/REGRESSIONS.md) and [DevTools timing](bench/dev/0.3.1-dev.13-cdp-latency.md).

- [x] Publish [dev.14 JavaScript comparisons](bench/js/0.3.1-dev.14/README.md), [direct framework changes](bench/js/0.3.1-dev.14/PAIRED.md), [additional numeric cases](bench/js/0.3.1-dev.14/NUMERIC.md) and [controller results](bench/dev/0.3.1-dev.14-protocol.json).

- [x] Reproduce large JSON truncation on the Windows and Linux dev.15 archives. Preserve the original failure, correct the JSON bridge and add full list validation to packaging.

- [x] Check [portable JavaScript output](bench/js/0.3.1-dev.16/PORTABLE.md) across Windows and Linux x64, including large results and pixel equality. Capture [framework CPU samples](bench/js/0.3.1-dev.14/CPU.md).

- [x] Publish [dev.14 native WPT](bench/wpt/0.3.1-dev.14/RECHECK.md), [same-file results](bench/wpt/0.3.1-dev.14/COVERAGE.md), [loss repeats](bench/wpt/0.3.1-dev.14/REGRESSIONS.md), [IndexedDB](bench/wpt/0.3.1-dev.14/indexed-db/README.md) and [controller timings](bench/dev/0.3.1-dev.14-cdp-latency.md).

- [x] Verify all portable archives and both Android runtimes for the dev.16 preview. Retain 0.3.0 as the stable download.

- [x] Compare [dev.16 with 0.3.0](bench/js/0.3.1-dev.16/PAIRED-0.3.0.md), [dev.14](bench/js/0.3.1-dev.16/PAIRED-INTERACTIONS.md), [Blood and Chrome](bench/js/0.3.1-dev.16/REPEAT.md) on the same interaction inputs, and validate [all framework operations](bench/js/0.3.1-dev.16/FRAMEWORKS.md).

- [x] Check [32 CSS files on dev.17](bench/wpt/0.3.1-dev.17-focused/README.md), separate from the dev.16 portable preview. Retain both interpolation timeouts.

- [x] Publish [dev.16 repeated WPT controls](bench/wpt/0.3.1-dev.16/RECHECK.md), [all remaining IDs](bench/wpt/0.3.1-dev.16/missing.csv.gz), [coverage since 0.3.0](bench/wpt/0.3.1-dev.16/SPRINT.md), [DevTools measurements](bench/dev/0.3.1-dev.16-cdp-latency.md) and [JavaScript history](bench/js/SPRINT.md).

- [x] Verify [100 pairs](bench/dev/0.3.1-dev.16.md), [1,000 pairs](bench/dev/0.3.1-dev.16-repeat.md) and the [combined comparison](bench/README.md) with matching build hashes.

- [x] Verify the 0.3.1 Linux musl and Windows x64 archives on the [repeated page fixtures](bench/js/0.3.1/PORTABLE.md). Keep the CSS and full WPT selections separate.

- [x] Collect [baseline memory](bench/js/0.3.1/MEMORY.md), [three-way timings](bench/js/0.3.1/REPEAT.md) and the [92-app comparison](bench/js/0.3.1/README.md). Keep observed DOM wrapper state through task and collection boundaries.

- [x] Publish [package WPT results](bench/wpt/0.3.1/MUSL.md) and [subtest counts](bench/wpt/0.3.1/SUBTESTS-MUSL.md). Audit the full pinned manifest against the primary selection.

- [x] Repeat the CPU-specific 0.3.1 [comparison](bench/wpt/0.3.1/RECHECK.md), retain [the gaps](bench/wpt/0.3.1/COVERAGE.md) and verify both WebDriver product handshakes.

## Full wpt.fyi inventory and independent browser comparison

- [x] Pin Chrome stable [run 5112853464612864](bench/wpt/dashboard/README.md) and match every published URL to the exact source revision.
- [x] Audit the individual Chrome subtest names against the published summary and pair them with local outcomes by URL, name and occurrence.
- [x] Run Crowser and Blood 0.1.12 on identical testharness, Test262, reftest and crashtest input. Preserve missing results, skipped tests and timeouts.
- [x] Exercise print reference tests, WebDriver protocol tests and accessibility mappings with appropriate executors. Document any unavailable coverage.
- [x] Measure [resident memory](bench/js/0.3.2-dev.1/MEMORY.md) and [paired timings](bench/js/0.3.2-dev.1/PAIRED-INTERACTIONS.md) under repeated DOM replacement and framework work.
- [x] Check JSON aggregation after the observed slowdown. Repeat the 20 framework timings and the six memory workloads on the next optimized engine.
- [ ] Verify complete coverage and strict parity against both references before claiming a lead.

- [x] Check 234 resource-management built-in cases and compare the same 419 WebDriver subtests on two local builds.
- [x] Keep local data separate from the published run and produce independently verifiable reports.
- [x] Check local print, crash and accessibility outcomes alongside the named Test262 and testharness results. Count each URL once per engine.

### Local full-suite checkpoints

- [x] Verify the complete Blood 0.1.12 Test262, reftest, crashtest, print, WebDriver and platform accessibility inventories against the Chrome URL set. Keep the launcher-only measurement out of comparisons.
- [x] Validate 3,780 URLs across four groups on dev.4 and match all 1,325 BiDi script subtests by identity in development builds.
- [x] Complete the remaining Blood testharness URLs with the original runner and preselected worker count.
- [x] Run all seven local groups on one optimized Crowser build. Verify normalized records against the raw reports, preserve every miss and compare names against Chrome.
- [x] Recheck runtime and memory on the updated engine against the same executable digests and fixture inputs. Record clean wins, regressions and inconclusive timings separately.

- [x] Measure the detached attribute pool in a diagnostic run, recheck mutations and verify upstream duration inputs including exact subsecond values.

- [x] Verify all 727 WebDriver files on the optimized dev.7 engine and repeat the four-group comparison with Chrome and Blood.

- [x] Verify the keyed Promise operations and Promise.try against all 104 URLs in the pinned prefixes.

- [x] Exercise data access, sharing, species construction and transfer semantics on immutable buffers in development builds.

- [x] Check all 70 Uint8Array pages and repeat the immutable buffer diagnostic after the resize fix.

- [x] Verify dev.7 and both controls on all Test262 URLs. Recheck each development prefix with fixed selection, binary and runner hashes.

- [x] Exercise WebAssembly memory growth, shared aliases, atomic writes, SIMD, memory64 and text decoding across a shared view.

- [x] Compare the complete reftest group and verify that a lead over Blood survives removal of every all-white pass from both inventories.

- [x] Verify all seven selected memory files after direct Wasm linking and bounded memory growth.

- [x] Reproduce the region and script preferences from pinned Unicode archives and test canonicalization, subdivision overrides, text direction and week information.

- [x] Add local labels, validate generated data twice, compare the complete DisplayNames selection and recheck immutable buffers with an optimized binary.

- [x] Run all four compression formats across split views and empty chunks. Verify trailing data and damaged streams fail, and transferred text inputs produce no output.

- [x] Match number formatting results to all three corresponding Test262 prefixes, and identify the remaining navigation gap using complete URL records.

- [x] Complete the full dev.7 raw run, measure the optimized dev.18 feature groups and connect the Navigation API to history traversal and frame prototypes.

- [x] Compare all seven groups again on one newer optimized executable with the same URL and subtest identities.
- [x] Check both complete URL totals and exact named-subtest totals against Blood and Chrome. Report the common reported subset and missing records separately.
- [x] Keep the private registration draft and benchmark reports local.

- [x] Check the optimized dev.18 build with both historical and current local controls. Record process-tree memory separately from root RSS and exercise scheduling in windows and workers.

- [x] Record scheduling, lock and Cookie Store pilot results independently of the full comparison. Verify cookie protections with synthetic local values.

- [x] Check old and new fallback encodings, insecure resource upgrades, redirects, frames and WebSocket handling. Preserve the local-only scope.

- [x] Add native Trusted Types brands, policy registration, DOM assignment checks and worker and dynamic compilation checks. Verify the authored-script path.

- [x] Investigate the dev.18 framework cost with process-local CPU profiles. Identify current date and time gaps and update the stored comparison index with the latest pilot and memory reports.

- [x] Verify exact range endpoint sources and plain Temporal wall times. Test both supported JavaScript date extremes and time-zone aliases.
- [ ] Complete the next optimized pass using the requested native build settings. Check its report and the two strict failure conditions directly against the underlying records.
- [ ] Validate framework results and whole-process memory again after the VM changes.

- [x] Test interpreter dispatch, shape transitions and reentrant property reads on dev.26. Include thrown accessors, receivers, frame changes, prototypal reads and frozen assignments.

- [x] Check editor mode isolation, partial selection toggling, caret formatting, lists and computed color and font queries. Measure all three insertText pages separately from the eventual complete inventory.

- [x] Measure the editing command selection on exact subtest identities. Verify the sticky matcher, Latin-1 path and Unicode bounds through browser checks and the upstream regex suite.

- [x] Exercise duplicate labels, changes in reporting, timeouts and blank image diagnostics with dedicated tests. Verify the difference report against an unchanged full inventory.
- [x] Quantify URL and subtest gains and losses on both complete Crowser executions, including the fixed four-way intersection.

### Additional 16-hour local performance and compatibility work

- [x] Use the December 30 performance window from 02:10 to 18:10 UTC. Keep the earlier full-suite and timing checkpoint separate from the follow-up results.
- [x] Keep framework bundles, seeds, order balancing, validated output, viewport and all five release settings fixed. Use the same current Blood and Chrome controls. Include all 20 operations and all six process-tree memory workloads.
- [x] Profile whole-frame execution and count dynamic operations in the independent VM with local diagnostic builds. Target the highest measured costs, including allocation, dispatch, calls, property access and layout.
- [x] Test each new path for side effects, reentrancy, fallbacks, collection and exceptions. Keep the original VM available on a failed optimization guard.
- [x] Improve rendering and functionality in areas with the largest verified Chrome gaps. Use the full pinned inventory for release-level comparisons and leave failed or unreported results in the denominator.
- [x] Keep registration and any release material private drafts and avoid publication or upload.

- [x] Profile the four production bundles with independent VM counters. Test discarded expression lowering against getter reentry, primitive coercion, short circuits and exceptions.

- [x] Measure retained JS memory across large navigation and disposal while another tab stays open. Verify explicit collection preserves a reachable cycle and drops a released one.

- [x] Collect dev.28 native controls, paired application timings and memory from the browser process trees. Keep the 20-operation timing goal open until every comparison passes.

- [x] Exercise function argument runs and type comparisons through both compiled bytecode and small synchronous callback evaluation.

- [x] Verify the dev.31 opcode counts using separate builds and run dev.32 field transfer tests against accessors, proxies, array length, primitive receivers and strict assignment.

- [x] Support animated image frame selection, keep the source bitmap stable for canvas operations and verify screenshot equality with repeated images.

- [x] Add bounded JPEG XL display and verify picture selection, raw and container decoding, canvas colors and truncation. Run an independent scan of incomplete Adam7 image inputs.

- [x] Exercise partial interlaced streams, gamma, P3 color conversion and alpha across animated and static images. Verify frame disposal and correct the 16-bit animation path.

- [x] Verify callback release on real navigation with a second live tab and check modal reentry, dialog replies, worker disposal and CDP handle lifetimes.

- [x] Reduce function-environment allocations, isolate repeated direct eval declarations and test literal defaults across calls, closures, constructors and recursion.

- [x] Resolve the remaining catch-scope test and replay the WebDriver files affected by the earlier property reflection failure.

- [x] Measure the inline memory cost of repeated DOM replacements and separate optional fields without dropping nodes or invalidating references.

### Checked dev.28 results and follow-up

- [x] Exceed Blood on the complete inventory for both complete URLs and named Chrome subtests. Check the comparison on names actually reported by all three.
- [x] Exceed Blood on complete functional pages and verify visual results with blank matches removed from both sides.
- [ ] Close the gap on Test262, crash and WebDriver groups and validate access through the desktop accessibility service.
- [ ] Compare a newer native build on every group. Keep all omissions in the record. Both strict comparison checks remain open.
- [x] Recheck the 20 framework operations and six full process memory workloads on the compact DOM build.

- [x] Expose browser accessibility snapshots through a real isolated Linux desktop service and test role, table, relationship, text and live state behavior with upstream executors.

- [x] Test held modifiers, key repeat, cancellation, pointer origins and synchronized action sources through both driver protocols.

- [x] Test local register execution for changing property shapes, throwing callbacks, scope resolution, large operands and interrupted scripts. Measure the native build separately.

- [x] Verify nested edits and mixed background updates through range geometry, wrapping, scroll width, reversed text ownership, reference pixels and all four framework workloads.

- [x] Add native Classic element and shadow references and recheck script conversion, focus, input and dialog handling on the upstream driver cases.

- [x] Support live SVG numeric and list properties and compare all 107 SVG type URLs to the pinned reference inventory.

- [x] Implement native SVG time control and sampled animation for live values, geometry and screenshots. Compare upstream types and animation pilots and five static scene renders.

- [x] Recheck the optimized VM and nested layout together with two alternating Crowser comparisons, current external controls, full browser-tree PSS and unaltered application tests.

- [x] Reduce storage at JavaScript property sites and exercise changing layouts, missing names, inherited setters, proxy receivers and field offsets.

- [x] Exercise direct JS frame entry and return for wide and narrow calls, shadowed receivers, generators, async functions, construction and exceptions.

- [x] Store detached subtrees in reusable pages while preserving all handles, then recheck mutation behavior, lists, identity and restoration after a later wrapper sweep.

- [x] Preserve same-origin DOM exceptions and use independent document identities for equality, containment and range mutations.

- [x] Support compact WebAssembly function tables under explicit code, type and expanded-local limits. Exercise both invalid binaries and working modules through script.

- [x] Exercise loop, module, block, asynchronous and abrupt resource disposal and check all 431 upstream resource and stack files against the earlier builds.

- [x] Verify accessible image bounds against a live AT-SPI client and expose form, disclosure, status and MathML semantics.

- [x] Exercise native AT-SPI editing, multi-selection, Unicode, state events, invalid positions and excluded fields on a private desktop.

- [x] Compare the property-cache, JS call and DOM storage changes on optimized builds, measure individual regions of process memory, and retain all regressions and inconclusive intervals in the evidence.

- [x] Implement CPU tensor graphs with shape validation, independent storage, half precision, reductions and broadcast arithmetic. Keep diagnostic timeouts separate from verified computation results.

- [x] Validate CPU matrix and image operations on real numeric data, grouped filters, integer extrema and the upstream descriptor tests.

- [x] Repeat the DOM memory comparison under matching executable storage and keep primary disk results and alternate measurements separate.

- [x] Exercise indexed and recurrent operators with exact numeric examples. Preserve the CPU memory budgets and report upstream cases that exceed them.

- [x] Optimize pure field constructors and test the guarded path directly, including mutation of an ancestor descriptor after warm-up.

- [x] Reduce temporary registers in object literals while preserving observable evaluation order, suspension and exceptions.

- [x] Expand the interpreter loop, verify numeric conversions and getter order, and reproduce and repair same-origin callbacks after an array iterator change.

- [x] Prepare a reproducible optional Linux profile-guided build and check the independent catalog workload on a standard executable.

- [x] Connect script scroll and view timelines to layout and rendering, and compare typed progress and rendered geometry against upstream tests.

- [x] Implement standalone effects, retargeting and normalized keyframes. Check computed styles and upstream animation files, retaining the remaining failures.

- [x] Check default, minimum, maximum and margin constraints on the document root against local Chrome and Blood and remeasure root scrolling progress.

- [x] Check pending tensor reads, exact 64-bit extrema, byte storage, scalar operations and validation using unmodified upstream files.

- [x] Implement deferred module imports, preserve graph and namespace identity, and run both focused language selections including asynchronous cycles and failures.

- [x] Verify dev.60 timing distributions and process-tree memory against current controls. Record the paired React gain, larger anonymous memory readings and all open goals.

- [x] Check late rejection handlers, canceled events, document readiness and muted errors, and preserve all failures in the browser comparison.

- [x] Reduce per-node storage and exercise slot reuse, Unicode, large strings, read cache eviction and reattachment with live script handles.

- [x] Check byte imports, immutable backing storage, separate module types and the timing of anonymous default class names against the upstream language tests.

- [x] Implement JavaScript ShadowRealm, exercise its module, error and callable semantics across same-origin documents, and run every file in the language selection.

- [x] Check simpler font selection against full image bytes and measured glyph rectangles on mixed content while retaining the original shaping engine.

- [x] Render CSS font properties with OpenType shaping and compare measured advances and the full CSS Fonts reference selection against the controls.

- [x] Check arithmetic, numeric boundaries and indexed reads and writes with inherited accessors, typed arrays, conversion hooks and proxies.

- [x] Pack captured variables while preserving initialization and deletion semantics. Add repeatable process-memory measurements and test promotion into wide scopes.

- [x] Support encoded media buffers and PCM audio conversion across window and worker realms. Check data lifetimes, cyclic message graphs, invalid transfers and storage restrictions.

- [x] Exercise stack reuse, literal defaults, callbacks, exception unwinding and larger captured scopes, including a 4,096-slot initialization and deletion check.

- [x] Keep downloaded font settings with the resolved face and verify overrides across two families, duplicate tags, invalid descriptors and all 388 CSS Fonts reference files.

- [x] Handle raw video frame storage, copy layouts, color conversion, canvas snapshots, display orientation, closing, cloning and message transfer. Compare actual pixel arrays with Chrome.

- [x] Respect declared character ranges in font selection, fallback and metric calculations. Check normal and mixed runs and verify all CSS Fonts image references.

- [x] Verify the instrumented and optimized catalog checks, compare the held-out workloads against the ordinary build and both controls and report all regressions.

- [x] Verify an all-white sensitivity check with a real color glyph, test custom palette precedence and fallback, and separate outlines for differing variable-font coordinates.

- [x] Exercise Temporal locale text and invalid options against a separate implementation and prove that releasing bound format methods breaks owner retention.

- [x] Bound formatter storage per context, verify option getters and held methods after eviction, and compare JavaScript heap and whole-process samples on two sizes.

- [x] Count interpreter operations during framework updates, combine eligible transfers, and check observable order, wide operands and geometry on React, Vue, Preact and Svelte.

- [x] Measure adjacent CJK punctuation across language, fallback face and style changes with original glyphs and the complete punctuation reference group.

- [x] Measure repeated static list memory and verify weak references, method receivers, private state, identity and geometry after rebuilding unobserved connected wrappers.

- [x] Compare real SVG, HTML and MathML activation, the receiving document and the network request across link changes, named windows and redirects.

- [x] Repeat the entire pinned inventory on a single native build, verify exact matching and report errors, timeouts and misses. Validate the offline report, framework timing and process-tree memory separately.

- [x] Address PR #1 across both screenshot pipelines. Compare decoded glyphs, blocked web fonts, target compilation and language-specific samples against available font coverage.

- [x] Reduce per-scope allocation and check mutable bindings, dynamic lookups and retained memory at five closure widths.

- [x] Recheck punctuation after line breaks and resizing. Verify numeric output, source lifetime, automation and timing in an independent offline audio graph.

- [x] Check mapped and missing samples across every Unicode 17 script with letters, including the scripts outside the CLDR inventory. Verify missing shapes again with additional fonts.

- [x] Recheck dev.89 against stable and dev.79 with matched application fixtures, 48 paired interactions, all four framework bundles, six memory workloads and real multilingual captures.

- [x] Render every Unicode letter through MCP, compare the blank list with Unicode properties and confirm that the viewer and change report preserve each result’s scope.

- [x] Observe heap reclamation with two live tabs, interrupted waits, a pending promise and verified production applications after a pause.

- [x] Recheck optimized idle memory, variable font bounds, live scripted font removal and independently verified comparisons on the five repeated WPT groups.

- [ ] Close the remaining individual URL gaps against Blood and Chrome on a single build. The dev.89 five-group results do not replace the full inventory on dev.79.
- [ ] Beat both controls on all 20 framework operations and reduce active process-tree memory across all applications. Keep idle reclamation separate.
- [ ] Run the dev.91 font paths on macOS hardware and repeat the full inventory and optimized benchmarks after the latest changes.

### 0.3.2 stable release

- [x] Freeze the release source, run project checks and repeat all seven groups from the pinned Chrome inventory.
- [x] Prepare the full counts of URLs and named subtests, missed names, per-group breakdown and downloadable evidence. Keep previous snapshots separate.
- [x] Build, inspect and publish the ten platform archives and combined SHA256SUMS. Verify the published tag, asset digests and latest release.

### 0.3.3 stable release

- [x] Freeze the runtime at `d931ad2`, repeat all seven WPT groups and verify the results against the pinned Chrome inventory.
- [x] Prepare the [URL comparison](bench/wpt/0.3.3/README.md), [named results](bench/wpt/0.3.3/SUBTESTS.md) and offline explorer separately from the 0.3.2 snapshot.
- [x] Build, inspect and publish the ten platform archives and combined SHA256SUMS. Verify the published tag, asset digests and latest release.

### Six-hour performance and release window, 2 January 2027

- [x] Repair the missing v0.3.3 downloads using the ten original build artifacts. Check provenance, digests, runtime results and published downloads.
- [x] Pin Blood 0.1.14 by archive and binary checksum. Build and profile the unchanged 0.3.3 engine on the same machine.
- [x] Improve real application rendering, targeting all 20 operations. Preserve production bundles, inputs, checks, browser boundaries, scheduling and visible results. Keep all misses and losses in the report.
- [x] Run paired rendering benchmarks, heavy interactions and process-tree memory checks with current controls. Recheck all WPT groups under matching conditions.
- [x] Publish the stable update, full benchmark evidence, checksums and portable packages. Fast-forward main and verify both the publication and source.
- [x] Repeat the 45 lost URL passes, check the remaining misses on a fresh 0.3.3 build and retain the original scores.
- [x] Measure 32 consecutive framework actions in eight matched rounds with both Crowser builds and both controls.
- [x] Record 24 additional Crowser and Blood pairs on all four frameworks with new inputs, preserving the first trial and the original five-operation comparison.

The [five-operation framework goal](bench/js/0.3.4/current/README.md#all-five-operations) remains open on all four frameworks. Blood led the complete sequence on each. In the [24-pair follow-up](bench/js/0.3.4/CYCLES-BLOOD.md), restoring the full list was slower on all four. That makes restoration a useful next target. Keep the input sequence and validation consistent across builds.
