# Port coverage

Baseline source [7930f96](https://github.com/context-dot-dev/blood-browser/tree/7930f96fe879378198cea02b83ea434246986418) and [released Blood Browser 0.1.1](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). Crowser implements the application and reading logic in Rust. It uses external Rust engine components instead of translating the original VM, rendering engine and networking stack line by line. The application contains no fallback to the Blood executable.

## Independent engine development

The [engine guide](ENGINE.md) maps implemented features to source files and identifies which features shipped in each preview. The [WPT progress report](bench/wpt/PROGRESS.md) compares the complete selected files against Blood and Chromium. Its missing-pass counts exclude extra passes on different tests.

### 0.3.4

This release improves JavaScript calls, property lookup, live collection reads and repeated block measurements. It also fixes iterator access across same-origin documents and navigation after an idle connection closes. The [engine notes](ENGINE.md) explain when the general paths still apply.

The [complete comparison](https://github.com/adybag14-cyber/Crowser/tree/main/bench/wpt/0.3.4) covers all 130,328 URLs and 2,286,038 named checks from the pinned Chrome 159 run. All local performance trials use [Blood Browser 0.1.14](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.14) and Chrome for Testing 151 where applicable. [Rendering results and memory](https://github.com/adybag14-cyber/Crowser/tree/main/bench/js/0.3.4) are specific to the tested inputs and hardware.

### 0.3.3

Crowser adds a Linux x86-64 baseline JIT, generational garbage collection, sibling style sharing and layout reuse. It was faster than 0.3.2 on [all 20 paired framework operations](README.md#javascript-rendering-and-memory). Blood 0.1.14 still led on 19 of 20 framework tasks.

Crowser passed [2,159,143 of 2,286,038 named checks](bench/wpt/0.3.3/SUBTESTS.md), up 94,569 from 0.3.2. WebDriver Classic and BiDi gained 4,202 passing checks. The [seven-group comparison](bench/wpt/0.3.3/README.md) used a fresh local run of Blood 0.1.12 and the published Chrome 159 results. Crowser passed 101,221 of 130,328 URLs and missed 6,250 that Blood passed and 19,551 that Chrome passed.

### 0.3.2

The [stable release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.2) adds installed-font fallback, script-created font handling in captures, variable glyph and color layers, animation support, navigation, JavaScript and offline audio improvements. See [engine details and limits](ENGINE.md). The [0.3.2 WPT comparison](bench/wpt/0.3.2/README.md) covers seven complete groups from a single published Chrome inventory. The [named results](bench/wpt/0.3.2/SUBTESTS.md) use all 2,286,038 Chrome names as the reference set.

The original port baseline remains Blood 0.1.1. Current [speed and process memory trials](bench/js/0.3.2/current/README.md) use Blood 0.1.12 and local Chrome 151. The WPT comparison also uses Blood 0.1.12, with the published Chrome 159 results. Crowser remains an independent engine.

### 0.3.1

The [0.3.1 release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.1) includes the JavaScript and rendering changes through dev.17. The [Windows and Linux x64 rendering checks](bench/js/0.3.1/PORTABLE.md) verified full list responses, layout and pixel output. The optimized Linux musl package passed 19 of 32 targeted CSS cases including both image interpolation tests that exceeded their deadlines on the dev.17 debug build.

IndexedDB remains ephemeral. Large framework updates are a performance gap. The [previous three-engine comparison](bench/js/0.3.1-dev.16/FRAMEWORKS.md) still favored both reference browsers across all 20 operations. See the [versioned benchmark history](bench/js/SPRINT.md) for the tested workloads and scope.

### 0.3.0

The [release at 4865f40](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0) passed 16,390 functional files, 19,160 visual files and all 1,682 crash checks. It led [fresh Blood runs](bench/wpt/0.3.0/RECHECK.md) by 1,524 functional and 1,392 visual passes. It missed 8,628 files Chrome passed. The [per-file results](bench/wpt/0.3.0/explore.html) distinguish genuine overlap from offsetting gains. The [retained preflight](bench/wpt/preflight-fb2153d/README.md) has the same totals, with six functional outcomes changing in each direction.

All 49 upstream smoke checks passed. Crowser and Blood agreed on all 364 extraction inputs, meeting 359 stored expectations each. The [client matrix](bench/dev/CONTROLLER.md) passed 356 cases by default or 359 with local files. The server also passed the upstream service, script and MCP HTTP transport suites. The [measured CPU build](bench/dev/0.3.0-repeat.md), [portable downloads](bench/dev/0.3.0-portable.md) and [warm controller operations](bench/dev/0.3.0-cdp-latency.md) have separate results. The [five-burst check](bench/dev/0.3.0-burst.json) completed 5,000 loopback requests with 200 clients.

The [Linux musl x64 release run](bench/wpt/0.3.0/MUSL.md) missed one crash check that passed on the native CPU build. The large SVG filter case repeated under the 1 GiB address-space cap. A direct capture hit an allocation failure at that cap and succeeded at 2 GiB. The original result stands.

| Area | Implemented in this cycle | Important limits |
| --- | --- | --- |
| DOM and layout | Stateful input cloning, form ownership, selected content, focus retargeting and observer delivery | Mixed writing modes, fragmented boxes and scoped custom elements still differ |
| Painting | SVG effects, backdrop filtering, clip shapes, shadows, text highlights and half-float canvas surfaces | HDR tone mapping, animated effects, more complex nested SVG and glyph selection can render differently |
| Network and scripts | CORS and resource-policy checks, integrity metadata, worker errors, modulepreload and typed modules | Incomplete embedder policy, upload streaming, speculative loading and script scheduling |
| Automation | Independent settings per tab, isolated globals, drag and drop, worker targets and coverage | Limited debugging domains, persistent profiles and remote file access |
| Navigation | Same-origin transition snapshots with swap and reveal events | Partial history activation information and no back-forward page cache |

### [Dev.135 preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.135)

The [dev.135 comparison](bench/wpt/0.3.0-dev.135/README.md) used the same 50,743 files as dev.133. It passed 15,459 functional files, 18,598 visual references and 1,682 crash checks. The lead over Blood was 576 functional and 830 visual files. On the 26,909 files where no browser passed with an all-white image, Crowser leads by 690. Counting only each engine’s nonwhite passes, Crowser leads by 531. Chromium still passes 4,125 functional files and 5,811 visual references that the independent Rust engine misses.

Dev.135 adds checks for nested data and dynamic code, restricts computed view-transition selectors to named pseudo-elements and checks link activation against the current document. The full selection gained six functional files and lost seven compared with dev.133. All visual and crash outcomes stayed the same. Both builds repeated the [13 changes in isolation](bench/wpt/diagnostics/0.3.0-dev.135/README.md). Five of the seven lost files passed on the retry. The other two were media-track files that failed on both binaries when isolated.

The [automation matrix](bench/dev/CONTROLLER.md) reached 305 of 360, compared with Blood at 345. Playwright passed 126 of 163 cases, Puppeteer passed 139 of 157 and direct CDP passed all 40. The native Linux x64 binary and portable musl x64 package each agreed with Blood on all 364 extraction inputs. Each browser matched 359 stored expectations. The native and musl Linux x64 executables both passed 45/49 upstream smoke checks. All five depth modes completed without a timeout or stack overflow. The screenshot succeeded. Four checks still reported TypeError during cross-frame calls in CLI evaluation, HTTP, WebDriver and CDP.

### [Dev.133 preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.133)

The [native Linux x64 run at 6a9031c](bench/wpt/0.3.0-dev.133/README.md) passed 15,460 functional files and 18,598 visual references. Crowser led Blood by 577 and 830 respectively. All 1,682 crash checks finished within budget for both browsers. Counting nonwhite matches only, the visual lead was 531. Excluding every ID where any browser passed with an all-white image left a lead of 690. The comparison uses the pinned selection of 50,743 files. Crowser still misses 4,125 functional and 5,811 visual passes from the Chromium control.

Compared with dev.116, the largest gains included 105 net visual references in view transitions and 51 functional files and 39 visual references in canvas. The run also lost three functional and two visual files. [Results by ID](bench/wpt/0.3.0-dev.133/README.md#data) include all five, including the popup deadline.

The [automation matrix](bench/dev/CONTROLLER.md) reached 306/360, gaining 40 cases with no losses. Blood passed 345. Direct CDP reached 40/40 for Crowser and 32/40 for Blood. The virtual text clipboard and location settings operate inside the browser without accessing operating system services. Frame control, uploads, some popups and navigation cancellation are incomplete.

The native executable and portable Linux musl x64 archive each agreed with Blood on 364/364 extraction inputs. All three matched 359 stored expectations. The musl package passed the MCP and saved-script suites. Both native and musl executables passed 44/49 smoke checks. Five deep recursion cases timed out in CLI evaluation, screenshots, HTTP, WebDriver and CDP. These are separate from the WPT crash checks. The Windows x64 archive passed the local wire and client tests. The [portable workflow](https://github.com/adybag14-cyber/Crowser/actions/runs/52206926175) passed all ten builds and both Android runtime checks.

### [Dev.116 preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.116)

The [native Linux x64 build at a4e483a](bench/wpt/0.3.0-dev.116/README.md) passed 15,350 functional tests and 18,443 visual references. Its leads over Blood were 467 and 675 files. With nonwhite passes only, the visual lead was 376. Removing all IDs with a white pass in any browser yielded a lead of 535. Two of 1,682 crash files reached the deadline, one involving interrupted CSS transitions and one involving HTML parsing. The file-level Chromium goal remains open.

In the [client matrix](bench/dev/CONTROLLER.md) the same executable passed 266 of 360 cases. Blood passed 345. The largest practical gaps include frame and popup behavior, request reporting, client-side waits and device emulation. In the [speed repeat](bench/dev/0.3.0-dev.116-repeat.md) it won 22 of 24 comparable jobs. Blood won loopback HTML in a fresh process. The local HTML CLI result was inconclusive. Neither PDF job has matching documents.

Both the native build and the Linux musl x64 package matched all 364 Blood extraction results. Each matched 359 of the original expected results. The package passed the upstream MCP and saved-script checks and 44/49 smoke checks. The five deep recursion timeouts affected CLI evaluation, screenshots, HTTP, WebDriver and CDP. The [portable workflow](https://github.com/adybag14-cyber/Crowser/actions/runs/52182910587) passed all ten package jobs and both Android runtime checks.

### Prior checkpoints

The [dev.98 preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.98) is built from [271616b](https://github.com/adybag14-cyber/Crowser/commit/271616b3567493be330ff696061f1d0dfd363d48). All ten package jobs and both Android Bionic checks passed. The Linux musl x64 package also passed the upstream MCP and saved-script checks. Both the native Linux x64 binary and this package agreed with Blood on all 364 extraction inputs. Each browser matched 359 of the original expected results. The package passed 44 of 49 JavaScript smoke checks. Five extreme recursion cases still timed out across CLI evaluation, screenshots, HTTP, WebDriver and CDP.

The [dev.106 native WPT comparison](bench/wpt/0.3.0-dev.106/README.md) leads Blood by 368 functional and 343 visual files. The visual lead remains after both checks for white references. Two crash cases ran out of time on the independent engine.

The [dev.98 native WPT comparison](bench/wpt/0.3.0-dev.98/README.md) first cleared both Blood totals with the same executable. Some visual references match when both images are white. The report shows the impact of two filters and the exact files Chromium passed that Crowser missed.

The [dev.112 client comparison](bench/dev/CONTROLLER.md) passed 267 of 360 cases including all 40 direct CDP cases. Blood passed 345. The native binary matched Blood on all 364 extraction inputs, and each matched 359 original expectations. The [full native comparison](bench/wpt/0.3.0-dev.112/README.md) passed 15,289 functional files and 18,107 visual references. The [portable workflow for this revision](https://github.com/adybag14-cyber/Crowser/actions/runs/52176355727) passed all twelve jobs. The Linux musl x64 archive matched the native extraction results and passed 44/49 smoke checks. The same five deep recursion checks timed out.

## 0.2.2 changes

The page caches its lazy properties in a per-realm table. It leaves the active getter intact when returning a value. This fixes a repeated `new Image(...)` loop failing after the first pass. HTML editing states now inherit from the nearest valid ancestor. The standard page viewport comes directly from the engine. The capture and emulation paths retain their scale and explicit preference support. Linux builds share an allocator choice across glibc and musl. See the [mimalloc notice](licenses/mimalloc.txt).

The final [0.2.2 build](https://github.com/adybag14-cyber/Crowser/actions/runs/51937124072) passed all ten packaging jobs and both Android runtime jobs. The local Linux release passed 24 command and two font unit tests, the service suite and 364 exact extraction comparisons. The local Windows GNU build passed both automation drivers and the two-click shop example with the requested release settings. The packaged Windows x64 and Linux musl x64 binaries passed the Python and Node automation examples. The musl binary also passed Selenium, BiDi and the font pixel checks.

The [0.2.2 automation inventory](bench/protocol-results.json) is identical to the [0.2.1 inventory](bench/history/v0.2.1-protocols.json), with 222 of 360 passing. The following table applies to both. The [native repeat](bench/REPLICATION.md) and [memory measurements](bench/memory/README.md) document speed and the increase in worker RSS.

### Web Platform Tests

The [paired inventory](bench/wpt/README.md) covers 21,686 functional files, 27,375 visual reference tests and 1,682 crash checks. Crowser 0.2.2 passed 8,005, 9,984 and 1,676 respectively. This leaves large functional and rendering gaps against both Blood and Chromium. The 0.2.2 crash-test non-passes include four timeouts and two other process errors. The number of screenshots returned in time cannot establish comparative browser safety or stability.

## 0.2.1 additions

- **Web fonts and stylesheets.** [Font loading](src/fonts.rs) and [stylesheet imports](src/sheets.rs) apply to screenshot and print layout. They handle same-origin, embedded and permitted local sources, media queries and bounded import chains. WOFF and WOFF2 decoding uses wuff. Remote font files are scoped to a single capture. Cross-origin font loading, all CSS descriptors, advanced import conditions, script layout metrics and document.fonts events remain incomplete.
- **CSS and geometry.** The [bindings](vendor/catpaw-bindings-boa/src/typed.rs) load typed units, numeric expressions, maps, transforms, matrices, points and quads on demand. The property maps share the existing CSS style declarations. Complex parsing, typed colours, precision, invalid-input handling, 3D rendering and serialization differ from Chromium.
- **JavaScript.** Constructors for media elements, stream helpers, table and form controls and the structured clone algorithm are created only when needed. Globals and prototypes are per document. Lazy initialisation is observable through property descriptors and scripts that replace built-ins.
- **Checks.** Twenty command tests and two font parser tests pass. [Pixel checks](tests/fonts.py) use the WPT Ahem font plus WOFF and WOFF2 files. The native Linux binary matched all 364 Blood extraction outputs and passed the service, agent scripts and MCP protocol suites.
- **Packaged clients.** Windows x64 and Linux musl x64 passed HTTP worker, agent, MCP, Playwright and Puppeteer automation. Linux musl also passed BiDi, Selenium and font rendering checks. See [testing](TESTING.md) for setup.
- **Platform builds.** The [0.2.1 archives](https://github.com/adybag14-cyber/Crowser/actions/runs/51926802164) use [38ffadf](https://github.com/adybag14-cyber/Crowser/commit/38ffadf50e2482b1cfd59c4de9be58a53d462fc3). The Linux performance and conformance executable uses [3785830](https://github.com/adybag14-cyber/Crowser/commit/3785830a95d19d1bd2a96d17263673b02374db8e). Only the packaging workflow and Android test script changed between these commits. See [platform checks and download instructions](packaging/README.md).

### 0.2.1 and 0.2.2 automation matrix

| Check | Crowser | Blood 0.1.1 |
| --- | ---: | ---: |
| Puppeteer | 108 / 157 | 157 / 157 |
| Playwright | 89 / 163 | 156 / 163 |
| Direct CDP | 25 / 40 | 32 / 40 |
| Total | **222 / 360** | **345 / 360** |

The [case inventory](bench/protocol-results.json) pairs 0.2.2 with the original Blood run. Both passed 215 cases. The 0.2.1 run was concurrent with WPT. The previous one-case difference comes from the Playwright mobile emulation test named `a device`. It passed in isolation on both 0.2 releases. The published matrix keeps the failure from the full run. The unchanged-URL history case again exceeded the bounded client's memory allowance.

## 0.2.0 release checks

The [original portable builds](https://github.com/adybag14-cyber/Crowser/actions/runs/51919614316) use the Rust source at [628f68c](https://github.com/adybag14-cyber/Crowser/commit/628f68c3ec660c02a4d96867f5c1063e9676b1c0). See the [0.2.0 downloads](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.2.0).

- The native Linux build passed 16 Rust command tests, formatting, Clippy, HTTP service recovery, MCP framing, agent scripts, automation and the Selenium and BiDi examples. The dependency build still reports a rustls deprecation warning.
- The two programs again emitted identical bytes on all **364** upstream extraction inputs. Each matched **359** component expectations.
- The packaged Windows x64 build passed the Python automation and Node client checks. The static Linux x64 binary passed service recovery, the Python automation checks and Selenium with BiDi on Ubuntu 20.04.
- The [local engine patches](vendor/README.md) support 2D offscreen canvas in workers, lazy creation of JS interfaces, PEM trust anchors and same-origin frame snapshots. In 0.3.0, reads of an active same-origin frame and selector queries can refresh the mirrored light DOM after edits in a child realm. Cross-realm DOM access remains incomplete.
- The [WPT lab](tests/wpt/README.md) pairs functional, reference rendering and crash checks against a separate Chromium process. A pass on a crash test says nothing about the resulting pixels or the accuracy of its DOM.

## Earlier 0.1.0 release checks

Compared [Crowser 934c7ee](https://github.com/adybag14-cyber/Crowser/commit/934c7ee1a38129ffc10ed4304571d9f63a275ec9) with the official 0.1.1 Linux x64 release in the same Ubuntu WSL2 environment.

| Check | Crowser | Blood |
| --- | ---: | ---: |
| CLI output against upstream extraction expectations | 359 / 364 | 359 / 364 |
| Smoke suite including JS and recursion stress | 44 / 49 | 49 / 49 |
| Puppeteer cases | 108 / 157 | 157 / 157 |
| Playwright cases | 90 / 163 | 156 / 163 |
| Direct CDP cases | 25 / 40 | 32 / 40 |
| Combined client and CDP cases | **223 / 360** | **345 / 360** |

The two CLIs returned identical bytes on all 364 extraction fixtures with scripts disabled. Five expectations are for the lower-level extraction component and differed from both end-to-end programs. This test does not include general site fidelity, fuzzing or Markdown round trips.

All 44 ordinary smoke checks passed. The five remaining cases exercise very deep recursive JS across launch, paint, HTTP, WebDriver and CDP. Crowser ran out of time on those workloads. The earlier debug stack overflow stopped after increasing the page thread stack, but extreme recursion is still a known problem.

The [automation inventory for 0.1.0](bench/history/v0.1.0-protocols.json) includes passes and failures for both executables. There are 216 cases both passed. The original test scripts ran in connect mode, in groups using their sharding option. The browser-side code is unchanged during a run. To limit memory, the runner retries a group in smaller parts if its Node process grows too large. The Playwright case for going back within a document whose address stays unchanged exceeded the client memory allowance even in isolation and counts as a failure. The build and some other validation ran concurrently with compatibility checks. All compiler and compatibility work had stopped before the separate speed benchmark.

Crowser also passed these checks.

- All 12 Rust command tests, formatting and Clippy with warnings denied.
- Blood’s service integration test including CLI errors, authentication, policy, worker isolation, a 1,000-request burst across 200 clients, memory limits, timeouts, cancellation and worker recovery.
- Upstream saved-script tests, MCP request framing and cancellation, plus the two TypeScript SDK versions over stdio and HTTP.
- Local Selenium and BiDi tests for a shared page, typed input, XPath and CSS selection, JS, capture and printing.
- Crowser’s HTTP, agent, MCP, Playwright and Puppeteer examples on Windows x64 and Linux x64. These are deliberately smaller than the 360-case suite above. They include browser navigation, a click, JS evaluation, screenshots, history traversal and document interception.

## Implementation map

| Upstream area | Crowser implementation | Boundary |
| --- | --- | --- |
| `pkg/app/cli*`, `job`, `render*` | [CLI](src/cli.rs), [jobs](src/job.rs), [outputs](src/render.rs) | Eleven page commands, eval alias, raw output, envelopes, timings, selectors, ordered batches, files and exit codes. Help, diagnostics, option validation and timing keys differ. |
| `pkg/extract` | [Reader](src/read.rs), [markup](src/read/markup.rs), [data](src/read/data.rs), [tables](src/read/grid.rs) | Rendered text, Markdown, links, canonical and social metadata, microdata, JSON-LD, nested selectors, regex, span expansion, CSV. Heuristics for main content, whitespace, math and complex tables can differ. |
| `pkg/base`, `dom`, `html`, `css` | catpaw-dom, html5ever and Stylo through catpaw-style | HTML arena, tree traversal, CSS and XPath selectors, author sheets, media, computed visibility. Style reconstruction for extraction can differ from live script style and closed shadow trees. |
| `pkg/engine/js`, `engine/web` | [Page pipeline](src/page.rs), catpaw-engine, catpaw-web and the CatPaw Boa fork | Scripts, events, promises, timers, forms, navigation, storage and frame support. Passive documents use the same DOM parser without a JS realm. No claim of general WPT or Test262 equivalence. |
| `pkg/net*`, `tls12` | [Network policy and input](src/net.rs), catpaw-net, catpaw-fetch and rustls | HTTP(S), redirects, decoding, headers, cookies, proxies, local and data input. Private destination restrictions come from the transport. Cookie files and the internal jar have different formats. No TLS verification bypass. |
| `pkg/layout`, `fonts`, `raster`, `paint` | [Capture](src/capture.rs), catpaw-layout/text/paint, Taffy, Parley, tiny-skia and image | Full page, viewport, element or clip, scale, transparency, PNG and JPEG. Uses bundled DejaVu faces and installed fallback for missing glyphs. See [language checks](TESTING.md#installed-typefaces-and-language-coverage). Canvas and simple images work. Advanced effects, SVG, web fonts, transforms, animation controls, antialiasing and image formats differ. |
| `pkg/print` | [PDF writer](src/pdf.rs) | Margins, paper sizes, page ranges, landscape, header/footer and a Unicode search layer. Pages use raster paint with approximate text positions. Line splitting, page breaks, links and vector content differ. |
| `pkg/app/serve*`, `pool*`, `worker*` | [Server](src/server.rs), [process pool](src/worker.rs) | HTTP jobs in reusable child processes with admission, memory and time limits, queueing, session state, cancellation and recycling. RSS monitoring uses Linux procfs. No original shared-memory relay, prepared forks or adaptive worker scheduling. |
| `cdp*`, `control*` | [CDP](src/cdp.rs), [tabs and contexts](src/browser.rs) | WebSocket discovery, targets, document navigation, request-stage interception for documents, fetch and images, basic frame contexts, history, Runtime objects, DOM queries and edits, input, screenshots, action-driven screencasts, command traces and print. The protocol advertises a Chrome-compatible version for client negotiation. Crowser identifies itself in the default HTTP user agent. |
| `webdriver*`, `bidi*` | [Driver](src/driver.rs) | Classic sessions, locators, elements, actions, scripts, windows and printing. BiDi covers a subset including navigation, contexts, evaluation and capture. |
| `mcp*`, `tools*`, `script*`, `agent*` | [Page tools](src/tools.rs), [schemas](src/tools.json), [saved scripts](src/script.rs), [agent](src/agent.rs) | Stdio and HTTP, 24 tool names, references, pagination, local script/controller separation, slash commands, recording and optional model calls. Tested with SDK clients and a local simulated provider. |

## Important gaps

- **Engine behaviour.** There is no complete port of Blood’s WebGL, WebAssembly, WebCrypto, codec, font-shaping, accessibility or extension implementations. Headless playback has local WAV and H.264 frame checks. Device audio, streamed media and high-fidelity graphics remain incomplete. Framework-heavy applications, deep recursion and documents relying on precise loading order may behave differently.
- **Isolation.** HTTP jobs use child processes. CLI batches, CDP, WebDriver and MCP sessions use threads. Browser contexts, frames and isolated-world identifiers are not a security boundary. Isolated CDP contexts have separate JavaScript globals while sharing the document, host process and resource limits. A native failure can end an automation server. Use a separate process or disposable environment for untrusted workloads.
- **Networking and timing.** Resource blocking covers selected document and resource paths. It is not an origin firewall. Custom headers and block lists are not uniformly propagated to script-created requests. Wait modes use a bounded event loop with virtual time. Cache behaviour, HAR workflows, downloads, full request interception and TLS controls differ. Cross-origin or authenticated traffic should be tested on controlled fixtures.
- **Automation.** Advanced frame targeting, popups, multi-client sharing, persisted profiles, remote debugging pipes, trace/coverage, detailed network events, virtual devices, permissions and full BiDi subscriptions are incomplete. A few enable and emulation calls are accepted for connection compatibility without the full domain behind them. Unsupported methods can return protocol errors.
- **Agent.** Hosted provider support was not verified with live accounts. There is no original streaming UI, secret injection, full origin allowlist, paid search provider integration, attachment processing or automatic login workflow. Use only trusted models, endpoints and scripts. Saving files requires a supplied directory and new leaf filename.
- **Performance.** The binaries differ substantially in size, engine internals and build targets. Comparable output on the benchmark jobs does not establish equivalent browser behaviour on arbitrary sites. See [the report](bench/RESULTS.md) for exactly what was timed.

## Evidence

The [test guide](TESTING.md) lists commands and dependencies. The [work log](WORKLOG.md) records issues found during implementation. Results are scoped to the named fixtures, client versions and build. There is no blanket claim of feature parity.
