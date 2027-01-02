# Independent engine development

## Crowser 0.3.4

### JavaScript and DOM

Crowser runs the vendored Rust JavaScript engine. Blood and Chrome are external controls. The interpreter and the Linux x86-64 JIT share the same observable property, argument and exception rules.

- **Arguments.** A read-only local `arguments` binding in an eligible function can return the original argument count before allocating an object. A later use still constructs the right strict or mapped object. The original parameters remain available, including after reassignment. The optimizer leaves rest parameters, duplicate names, escaped bindings and dynamic scopes on the general path.
- **Compiled calls.** Adjacent argument transfers share a capacity and instruction budget check. The original entry for each instruction remains available after an interruption. Short branch encodings rebase the entry table, side exits and switch displacements before executable code is published. Unusual stack layouts, wide operands and effects still use the interpreter.
- **Property reads and writes.** Each dynamic access site can recognize more than one key and object layout. A missing name or a new field also depends on the prototype chain. Changes to watched prototypes invalidate those decisions. Getters, proxies and author conversions keep their normal effects.
- **Browser objects.** Read-only access to an existing DOM collection entry checks the current wrapper, prototype, length getter and index. If a check fails, the ordinary access runs before advancing the iterator. Direct host dispatch keeps its pending JavaScript frames available to reentrant callbacks.
- **Frames.** Cross-window iteration reads the iterator in the creating realm. Indexed Web IDL collections such as `NamedNodeMap` use the equivalent local array iterator over a checked wrapper. Every step reads live indices. A presence check does not execute an iterator getter.

### Memory and call frames

The young generation allows 12 MiB of allocation between sweeps. The threshold for a full collection is at least 24 MiB and scales with live data. These budgets do not limit the size of a page. Data held by live objects, DOM storage, native code and external buffers also contribute to process memory.

While a native host function is active, the VM keeps a counted reference to its current realm and includes pending JavaScript calls in the recursion and stack limits. An observable callback still reconstructs the normal frames before reentering JavaScript.

### Layout and navigation

The block geometry path handles horizontal, in-flow blocks with zero edges and known dimensions. Fixed heights can make a text layout unnecessary for a size or position query. Auto heights require independently measurable children. Relative containers with auto insets establish the correct offset origin. The ordinary paint tree is still required for inline fragments, scrolling, transforms, hit testing, complex styles and captures. A geometry read never advances the version of the paint tree.

Long-running JavaScript can delay processing the closure of an idle network connection. The HTTP and HTTPS pools now expire idle entries after three seconds. This change leaves request deadlines and retry rules intact. The [idle navigation test](bench/js/idle-navigation.mjs) checks that the local server receives exactly the expected requests.

[Release measurements](https://github.com/adybag14-cyber/Crowser/tree/main/bench/js/0.3.4) · [WPT outcomes](https://github.com/adybag14-cyber/Crowser/tree/main/bench/wpt/0.3.4)

## Development history

The [dev.98 preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.98) packages [271616b](https://github.com/adybag14-cyber/Crowser/commit/271616b3567493be330ff696061f1d0dfd363d48). The [native comparison](bench/wpt/0.3.0-dev.98/README.md) covers all 50,743 IDs. The [portable checks](packaging/README.md) cover ten targets. Development sections below record subsequent changes separately.

The [dev.85 preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.85) packages 1454fd5 for ten targets. [Build evidence](packaging/README.md) includes both Windows and Mac architectures, four Linux packages and both Android CLI checks. [Dev.40](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.40) packages 384899b and passed native checks on both Mac architectures. [Preview dev.33](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.33) packages cb76b14 and adds network iframe embedding checks. [Preview dev.26](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.26) packages b4357e7, including the redirect check missing from dev.17. [0.3.0-dev.8](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.8) packages 2b394c1 for ten destinations. [0.3.0-dev.3](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.3) is the portable preview of aa66453. [0.3.0-dev.2](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.2) is the earlier build at e031853. The [0.2.2 release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.2.2) remains the stable download. All engine results here exclude Chromium as a runtime dependency.

## Why extraction and WPT diverged

The initial port replaced Blood’s VM, DOM and drawing implementations with Rust libraries. The application code implemented the public commands, output formats and automation protocols on those components. Extraction with scripts disabled can match on every fixture while JavaScript, frame navigation, CSS layout or drawing still differ.

For 0.2.2, the paired inventory contains 11,013 functional files passed by Chromium and missed by Crowser. Blood passed 7,075 of those same files. This measures a real loss of behaviour in the port. The [original results](https://github.com/adybag14-cyber/Crowser/tree/a4e7c78d03e56a3ce290240f688cc944106096b5/bench/wpt) have all of the file IDs.

## Changes to the engine

| Area | Code and behaviour | Limits |
| --- | --- | --- |
| Encoding and forms | [Page input](src/net.rs), [links](vendor/catpaw-web/src/hyperlink.rs), [forms](vendor/catpaw-web/src/forms.rs). The decoder’s label reaches the page, legacy query encoding and GET and POST form serialization. URL-encoded submissions can navigate a named child. | More complex target resolution, cross-window navigation and the frame lifecycle remain incomplete. |
| Frames and workers | [Worker state](vendor/catpaw-web/src/workers.rs), [channels](vendor/catpaw-web/src/channels.rs), [scheduler](vendor/catpaw-engine/src/page.rs). Several connections to the same shared worker name and URL use separate ports in one worker realm. | Registration and sharing are scoped to an owning document. Same-origin child DOM and location reads still use snapshots. Cross-realm messages support a subset of structured cloning. |
| Service workers | [Client](vendor/catpaw-bindings-boa/src/extensions/service-client.js) and [worker](vendor/catpaw-bindings-boa/src/extensions/service-scope.js). The host checks origin, permitted scope, MIME type and response status before executing the script. Lifecycle events, messaging, client claiming, same-origin GET and HEAD interception and network fallback run in the document’s lifetime. | No persistent browser profile, general navigation interception, offline cache, full transfer semantics or background events. |
| Image and canvas | [Canvas DOM](vendor/catpaw-web/src/canvas.rs), [paint](vendor/catpaw-paint/src/canvas.rs), [bitmap transfers](vendor/catpaw-bindings-boa/src/offscreen.js). The rasterizer decodes images, clips and resizes source rectangles, tiles patterns, draws shadows and composites draw operations. | Colour management, blend operations, text metrics, filters, SVG and origin handling differ. Canvas pixel allocation is bounded. |
| XML and SVG | [Script parser](vendor/catpaw-web/src/scripting.rs) and [SVG renderer](vendor/catpaw-web/src/svg_raster.rs). XML-family documents preserve CDATA, case and namespaces. Static SVG images use resvg with external image resolution disabled. | XML parsing builds the tree before script execution. SVG animation, nested resource loading and full HTML/SVG integration are incomplete. |
| Fonts and layout | [Font loading](vendor/catpaw-web/src/fonts.rs), [geometry](vendor/catpaw-layout/src/query.rs), [backgrounds](vendor/catpaw-paint/src/backgrounds.rs). Private font collections supply shaping for live documents and workers. Decoded image sizes feed layout. Hit testing and client rectangles use transforms, while layout sizes stay untransformed. | Complex writing modes, pagination, advanced stacking contexts, radial gradients, perspective, full CSS inheritance and layout metrics need more work. |

## Additional features in 0.3.0-dev.2

- [Child documents](vendor/catpaw-web/src/frames.rs) are available synchronously in a new blank frame. The parent can write split markup, close it and access a document parsed in its own arena. The child executes in its own realm. A readable document from a completed navigation is copied as a tree with namespaces, raw text, doctypes and template contents. HTML object URLs resolve through the parent’s blob registry. The views still do not track all cross-realm mutations, and writes are buffered until close.
- [HTML attributes](vendor/catpaw-style/src/hints.rs) supply presentational hints at their own cascade priority, so stylesheet rules override them. The list covers common table, body, image and font attributes. Some legacy colour and dimension syntax remains unsupported.
- The [table algorithm](vendor/catpaw-layout/src/tree/table.rs) measures min-content and max-content sizes, assigns shared tracks and spans, then positions row groups, cells and captions. Changes to span attributes invalidate the geometry. Complex collapsed border conflicts, anonymous table fixup, fragmentation and vertical alignment of block contents are incomplete.
- The [style engine](vendor/catpaw-style/src/engine.rs) and [layout engine](vendor/catpaw-web/src/layout.rs) exchange measured content sizes with Stylo. Nested size container queries have a twelve-pass convergence limit. Grid layout caps the expanded track list at 10,000 tracks per axis. First-letter shaping uses ICU grapheme boundaries and preserves surrounding punctuation and the original text nodes.
- The [Canvas 2D backend](vendor/catpaw-paint/src/canvas.rs) applies text spacing during shaping, reports glyph bounds relative to the selected baseline, scales overlapping corner radii, samples conic and two-circle gradients and respects changes to gradient stops. Path2D parses SVG path data with svgtypes. Font-relative spacing for ch and ex still uses approximations.
- [ParentNode.moveBefore](vendor/catpaw-web/src/node.rs) updates live ranges, observer records and custom element reactions without tearing down the moved subtree. The engine preserves ordinary input focus. Animation, iframe, fullscreen and cross-document behaviour remains incomplete.
- [EventSource](vendor/catpaw-bindings-boa/src/extensions/event-source.js) consumes fetch bodies in windows and workers. It handles UTF-8 event fields, retries, cancellation and last-event IDs. Fetch buffers network responses before delivering the body. This limits streams that stay open indefinitely.

## Additional features in 0.3.0-dev.3

Changes for 0.3.0-dev.3 include the following capabilities.

- [Form constraints](vendor/catpaw-web/src/validation.rs) use the same Rust validation logic for the form and each control. The live ValidityState covers missing values, email and URL syntax, regular expressions, bounds, decimal steps and custom errors. Date, week, time and month controls have numeric conversions. User edit length checks, bad input reporting and full validation UI are still incomplete.
- [Focus and selector state](vendor/catpaw-style/src/engine.rs) update with the form, including checkbox changes, placeholder visibility, form reset and focus movement. Input modality for focus-visible is approximate.
- [Image geometry](vendor/catpaw-paint/src/geometry.rs) covers object fitting and positioning, basic CSS clip paths and rounded corners. The renderer applies individual transforms before the transform list. Rounded borders of different colours, CSS animations, SVG references and 3D perspective remain incomplete.
- [Generated text](vendor/catpaw-layout/src/generated.rs) supports counter reset, set, increment, nested counters, quotation depth and common list marker formats. Custom counter styles and complex marker placement are incomplete. Painting and inline layout now use the same document font metrics for CSS units. The [line breaker](vendor/parley/src/layout/line_break.rs) distinguishes hanging spaces from individually wrapped preserved spaces.

## Later automation work

After aa66453 the CDP controller uses a [shared browser actor](src/cdp_hub.rs) and per-client session state. Direct HTTP-created [targets](src/cdp_targets.rs) own a page and retain its DOM across WebSocket reconnects. The inspector reads property descriptors without invoking getters, reports thrown values and stack frames, honors object release and group release, and distinguishes collapsed DOM parents from expanded views. Browser clients can close a target during script execution through a cooperative interrupt. A Page.crash command tears down its target and reports the event while keeping the browser process alive.

A [direct protocol check](tests/cdp_remote.mjs) exercises object handles, getters, symbols, exceptions, DOM visibility, controller deadlines, input event phases and target reconnection. The full upstream protocol subset has 40 cases. The additional Puppeteer and Playwright client tests cover many APIs outside that subset. Neither the protocol subset nor the extraction corpus is evidence of WPT parity.

Current limits include serial execution on the browser controller thread, limited cross-client event forwarding and incomplete handling of popups, cross-origin frames, file picker UI and third-party client workflows. A cancel request interrupts bytecode at VM safe points. It cannot interrupt every native call.

## Event streams after the controller checkpoint

The [network client](vendor/catpaw-net/src/client.rs) and [page event loop](vendor/catpaw-web/src/net.rs) deliver uncompressed server-sent events while an HTTP connection is open. The ordinary Fetch request path checks redirects, credentials and the response origin. The browser only exposes body events to a readable response. Reconnects carry UTF-8 event IDs. Canceling the stream aborts its network operation. EventSource dispatches its network events in the receiving realm.

This is incremental delivery for text/event-stream requests. The transport still enforces time and body-size limits and keeps a bounded copy for response bookkeeping. Compressed responses use the buffered decoder. A failed first cross-origin request is treated as a terminal error, even when the network failure might be temporary. Frame-realm and credentials cases remain open.

## History navigation and dialogs on main

The later 0.3.0-dev.6 controller reads same-document history entries directly from the engine. A push using the same URL has its own entry. Traversal in the current document preserves JavaScript state and dispatches popstate. An enabled inspector can answer a confirm or prompt while that event is running. The direct WebSocket test checks the dialog result and URL history. The two upstream cases for same-URL back navigation and confirm/prompt handling passed in isolation on this code. The published 360-case total belongs to the earlier db9b616 executable.

Navigation to an earlier full document can still require reloading it. The modal callback applies to the active document during a controller command. An initial load and other frames can still use the static page policy.

## Reproduce targeted checks

Run from the repository root with the environment described in [TESTING.md](TESTING.md). The paint and font tests require Pillow. The font test reads three resources from the [pinned WPT lab](tests/wpt/README.md).

```sh
cargo test --locked
cargo build --locked --release
export CROWSER="$PWD/target/release/crowser"
python3 tests/encoding.py "$CROWSER"
python3 tests/service_workers.py "$CROWSER"
python3 tests/event_source.py "$CROWSER"
python3 tests/live_events.py "$CROWSER"
python3 tests/paint_assets.py "$CROWSER"
python3 tests/fonts.py "$CROWSER" "$TESTROOT/suite"
```

The comparison uses normal browser APIs and a fixed selection of WPT files. Chromium and Blood are separate comparison programs. Crowser never reads expected images, test answers or other browser results. Changing a test inventory or dropping failures cannot establish parity. Only count a full comparison after verifying every ID and both sides of each pair.

## 0.3.0-dev.7 engine changes

The Rust engine loads [web-streams-polyfill 4.5.1](licenses/web-streams-polyfill.txt) into Boa on first use in a realm. The [adapter](vendor/catpaw-bindings-boa/src/extensions/stream-bridge.js) connects script streams to Fetch and Blob. The Rust transport still applies origin checks and owns network cancellation. Script-readable bodies use byte streams with caller-supplied buffers, locking and cancellation. Script-supplied streams preserve object identity. Local structured cloning supports ArrayBuffer and stream transfers. Cross-realm transfers are described in the dev.18 section. The transport still buffers some responses and request uploads.

The [layout adapter](vendor/catpaw-stylo-taffy/src/wrapper.rs) maps physical sizes, edges and offsets into logical axes for Taffy. The layout tree maps results back before hit testing and paint. Vertical writing has partial support including rotated runs and upright text. Bidirectional text, mixed script orientation, intrinsic sizing in orthogonal flows and inline fragmentation need more work. [Box construction](vendor/catpaw-layout/src/construct.rs) groups improper table children and creates missing rows and cells following [CSS 2.2 section 17.2.1](https://www.w3.org/TR/CSS22/tables.html#anonymous-boxes). Replaced blocks use their intrinsic size, and positioned inline children can derive their static position from preceding line content.

The [progress check](tests/wpt/progress.py) uses complete paired file lists. `--require-blood-lead` requires more complete functional files and more complete reftests than the Blood control. `--require-parity` also checks for missing Chromium passes across all three suites. A result on an individual directory says nothing about the totals outside it.

## 0.3.0-dev.8 development

- The WebSocket implementation counts text and binary bytes at send time and decrements the count on transport acknowledgements. Legacy UI and mouse event initializers respect the dispatch guard.
- The DOM keeps a selection per readable frame document, filters detached ranges and implements text movement in UTF-16 units. The editing commands cover selection, insertion, deletion and simple formatting. Word and line movement still approximate visual boundaries. The embedded-document view remains a same-origin snapshot.
- Canvas 2D and offscreen canvas support isolated layer stacks, state restoration, readback restrictions and group compositing. Canvas and element filters share premultiplied pixel operations. Blurs are approximations. Full CSS filter syntax, external filter references, advanced blending and clipping are incomplete.
- The inline formatter reserves logical edges and shares fragment offsets with hit testing and painting. Text origins align to the output pixel grid. The SVG serializer preserves namespace bindings on subtrees and uses the laid-out viewport for capture.
- The parser suspends nested writes at blocking external scripts. Dynamic script elements expose their force-async flag. Ordered scripts can fetch concurrently and execute in insertion order.

See [the log](WORKLOG.md) for diagnostic trials and the exact revisions that have complete results.

## 0.3.0-dev.9 development

The [containment rules](https://www.w3.org/TR/css-contain-2/) and [intrinsic size overrides](https://www.w3.org/TR/css-sizing-4/) are represented in Stylo and used during box construction, measurement, painting and hit testing. Hidden subtrees skip layout while preserving their principal box. The automatic mode lays out offscreen content eagerly. Remembered intrinsic sizes and viewport-triggered state changes are incomplete. Typed style maps read computed dimensions separately from used pixel sizes.

The frame bridge resolves indexed and named browsing contexts in document order. Same-origin document views have separate ECMAScript intrinsics and a selection per document. Their DOM wrappers belong to the parent arena. The proxy checks access on every lookup. A document view remains a snapshot, so the parent and child cannot share arbitrary live JavaScript state. Module imports use distinct cache keys for JavaScript, JSON and CSS. The loader checks MIME types and exposes import.meta.resolve with the active import map.

Forms expose indexed and named controls, include external owners and submitters in tree order, fire formdata events and support selection ranges and replacement for text controls. The local [resvg patch](vendor/README.md) selects nearest sampling for a pixel-aligned, already rasterized SVG pattern. It preserves filtered sampling for fractional placement.

## 0.3.0-dev.10 development

Crowser keeps a bounded, document-local HTTP cache for same-origin, buffered Fetch and XMLHttpRequest responses. It implements [Fetch cache modes](https://fetch.spec.whatwg.org/#concept-request-cache-mode), conditional revalidation, freshness, Vary and invalidation based on [HTTP caching](https://www.rfc-editor.org/rfc/rfc9111.html). Ranges, shared caches, durable storage and cross-origin reuse are outside this implementation. The request path also computes [Fetch Metadata](https://www.w3.org/TR/fetch-metadata/) for supported secure destinations using [psl](https://docs.rs/psl/2.1.281/psl/fn.domain_str.html) for registrable domains.

The compositor supports raster and gradient masks, luminance and alpha coverage, mask intersections and other layer operators, legacy clip rectangles and separated background repeats. Local SVG mask references, SVG geometry clip boxes and CSS mask animations are incomplete. See [CSS Masking](https://www.w3.org/TR/css-masking-1/) for the compositing model.

## 0.3.0-dev.11 development

The [document timeline](vendor/catpaw-style/src/motion.rs) samples CSS keyframes and transitions using the page clock. Script-created effects pass normalized keyframes to Stylo. The [script interface](vendor/catpaw-bindings-boa/src/extensions/motion.js) exposes document and element animation lists, timing, seeking, pause, play, finish and cancel. Captures copy timeline state into their own style tree. The tests verify sampled widths and colours, including matching midpoint pixels in script and CSS animations.

The engine still lacks complete Web Animations support. Standalone effect construction, editing a running effect's keyframes, playback rates, automatic event delivery, pseudo-element handles, scroll timelines and disconnected targets are incomplete. CSS event and timing comparisons remain open.

## 0.3.0-dev.12 development

The DOM now supplies inherited language and Unicode first-strong direction to Stylo, script queries and form data. Changes to an element inside a relative selector can also affect the siblings and ancestors of that element. The invalidation code revisits an affected subtree even when a hidden descendant has no style yet. This conservative pass can add work on large trees with many relational selectors.

The [table bindings](vendor/catpaw-bindings-boa/src/extensions/tables.js) use [Rust-backed live collections](vendor/catpaw-web/src/collections.rs) for rows, body sections and cells. They follow the [HTML table model](https://html.spec.whatwg.org/multipage/tables.html) when selecting the insertion point and ordering headers and footers. Table layout groups adjacent anonymous whitespace nodes and retains fractional widths through nested blocks. Large span limits and collapsed borders remain incomplete.

Imported stylesheet bytes use the response charset, an initial encoding declaration and the referring encoding as fallbacks after any byte order mark. Background images resolve against the individual stylesheet URL. The [background painter](vendor/catpaw-paint/src/backgrounds.rs) applies [CSS object sizing](https://www.w3.org/TR/css-images-3/#default-sizing) before painting SVGs. It keeps intrinsic lengths separate from the aspect ratio, uses a distinct viewport per layer and limits very large raster surfaces. Extremely elongated or oversized tiles can lose detail. Animated SVG images and arbitrary external resources inside SVGs are outside this path.

## 0.3.0-dev.13 development

Taffy now exposes the placed float boxes in each block formatting context. [The line breaker](vendor/catpaw-layout/src/tree/shapes.rs) computes the horizontal interval available to each line against rounded boxes, circles, ellipses, polygons and insets. The [CSS Shapes model](https://www.w3.org/TR/css-shapes-1/#relation-to-box-model-and-float-behavior) separates float placement from line wrapping. Crowser clips the computed area to the float margins and retries a line whose measured height changes the intersection. Retry work is bounded for very tall shapes. Non-circular shape margins are approximate. Image alpha contours, path shapes and vertical wrapping are incomplete.

The capture tree now receives nested scroll positions. Sticky boxes use the scrollport and containing block, and scrollIntoView visits enclosing scrollers in order, including scroll margins, padding and the nearest-container option. Table descendants follow the same vertical alignment as cell text. Paint and pointer hit testing share the order of positioned descendants across static containers. CSS blend modes use the raster backend and support isolated groups. Complex stacking contexts, nested transforms and writing-mode combinations still need work.

The image loader and screenshot path use [one candidate selector](vendor/catpaw-web/src/responsive.rs) for srcset, sizes, source media conditions and supported picture formats. Stylo evaluates the source length. The DOM distinguishes selected density, layout size and bitmap size. A later request invalidates an earlier decode. Deferred loading, environment changes, cross-origin images and automatic source sizing remain incomplete. Canvas sizing now uses the HTML integer parser for both layout and the backing store. The 2D context converts its options once and returns the existing context on later calls. The bitmap remains sRGB with 8-bit components.

The [Origin interface](https://html.spec.whatwg.org/multipage/browsers.html#the-origin-interface) uses native URL parsing and the public suffix list for tuple/site comparison, and identity for opaque origins. Extraction handles the current global, URLs, supported hyperlinks and existing Origin objects. It is separate from transport permissions. Remote windows, cross-realm objects and message events are incomplete. Ordinary DOM removal cancels CSS transitions. Atomic moves preserve them.

## 0.3.0-dev.14 development

DOM-created CDATA sections keep their node identity through cloning, adoption, normalization, traversal and XML serialization. For XML input containing CDATA delimiters, xmlparser provides token boundaries and xml5ever builds the document, including empty sections. Live ranges move into merged text at the previous UTF-16 offset. Splitting detached text keeps its range on the original node. Attribute-node ranges and calls into other frame realms remain incomplete.

Options and selectedOptions use live HTML collections. Selecting, resetting, growing the collection and assigning by index update the underlying control. Option text collects nested content while skipping HTML images and HTML or SVG scripts. Select content styling and the popup picker remain limited. Shadow DOM selectors use part tokens, nested export mappings and the live element.part list. A single externally visible name forwarded from multiple different internal names is still limited by the selector implementation.

The text pipeline now passes the paragraph direction to Parley except for plaintext inference, handles last-line alignment and separates trailing spaces from advancing glyphs at the correct visual edge. It applies [text box trimming](https://www.w3.org/TR/css-inline-3/#text-box-trim) to the first and last formatted lines. It uses font ascent, descent, cap height or x-height and stops propagation at padding and borders. Non-root inline boxes, ideographic metrics and combinations with vertical writing remain incomplete.

## 0.3.0-dev.15 development

The [Web Storage implementation](vendor/catpaw-web/src/storage.rs) shares local areas by origin within a frame tree. Session areas are also keyed by top-level context and an opened context starts with a copy. Same-origin documents receive queued [storage events](https://html.spec.whatwg.org/multipage/webstorage.html#the-storageevent-interface) with their own local wrappers. Replacing identical values, removing missing keys and clearing an empty map send no events. A five MiB limit counts UTF-16 bytes for keys and values in each area. Sandboxed frames without same-origin permission cannot access the shared areas. Standalone file and blank inputs use ephemeral maps. Persistent multi-process browser profiles and event propagation across separate CLI sessions are outside this implementation.

[CSSOM rules](vendor/catpaw-web/src/cssom.rs) retain their identity across index changes. Style rules expose live declarations with parent links. Grouping rules expose nested lists, insertion and deletion. Media query lists use Stylo's parser, and script edits affect layout and capture, including shadow-root styles and adopted sheets. Each adoption has its own cascade position, even when a document reuses a sheet. Imported rule objects, editing of arbitrary at-rule descriptors, nesting-specific parsing and full CSS serialization remain incomplete.

## 0.3.0-dev.16 development

Replaced SVG images retain their source viewport and intrinsic metadata alongside the bounded decoded bitmap. CSS object fitting and positioning resolve a viewport per element before rasterization. The [image sizing tests](tests/paint_assets.py) inspect exact edges and clipping for images, embedded objects and embeds. Oversized rasters remain bounded. Embedded SVG images remain inert.

The [HTML tree builder](vendor/html5ever/src/tree_builder/rules.rs) pauses on SVG scripts in foreign content. HTML and SVG scripts use one scheduler. The execution path checks document ownership and resource type, honors nosniff for classic scripts and requires a JavaScript MIME type for external JavaScript modules. Clones of started scripts retain that flag. Scripts made by fragment parsing stay inert. Changes to script execution across document moves and streaming iframe boundaries are still incomplete.

## 0.3.0-dev.17 development

The [message serializer](vendor/catpaw-bindings-boa/src/extensions/message-codec.js) records object identities and references independently of the binary attachments. Worker and frame messages support circular graphs, aliasing, sparse arrays, Maps, Sets, Dates, RegExps, errors, typed views, ArrayBuffers, Blobs and Files. The receiver builds its own objects. The Rust binding validates transfers before copying and checks the list again after running getters. Excessively large messages can be rejected. Local MessagePort transfers move their entanglement and pending messages. This preview predates cross-realm port and stream transfers.

[Window proxy calls](vendor/catpaw-bindings-boa/src/peer.rs) can read and write serializable author globals and call functions in an idle same-origin document. Each call checks that both documents are active, and saved functions check the destination's document generation. The receiver sees copied arguments. Reentrant synchronous calls into an already executing document, shared mutable object identity, DOM wrappers and callback arguments across realms remain incomplete. A parent document view is still a snapshot. The peer bridge is separate from the browser's postMessage origin checks.

## 0.3.0-dev.18 development

[Message ports](vendor/catpaw-web/src/channels.rs) own a queue that travels with the endpoint between frames and workers. A transfer disables pending tasks on the old wrapper, keeps queued messages in order and leaves the new port stopped until a handler is installed or start is called. Peer and owner links are weak. Both the data graph and MessageEvent.ports point to the same receiving object. Dedicated, shared and service worker messages use this transport. SharedWorker connection ports themselves cannot be moved.

[Stream transfer](vendor/catpaw-bindings-boa/src/extensions/stream-transfer.js) uses one private port pair per direction. A read requests one write. Closure, errors, cancellation and backpressure travel with the stream. The public event exposes only the ports explicitly transferred by the caller. Transform streams rely on the current bundled implementation's endpoint fields. Invalidation after worker termination, service worker page control and cross-realm cancellation still need broader coverage.

## 0.3.0-dev.19 development

The [table grid](vendor/catpaw-layout/src/tree/table/collapse.rs) compares edges from cells, rows, columns, their groups and the table. It uses the [CSS table conflict rules](https://www.w3.org/TR/CSS22/tables.html#border-conflict-resolution) to choose a single declaration per segment. Each neighboring cell uses half of the winning width. A hidden border suppresses other candidates and a spanning cell interrupts internal lines. Table painting puts column backgrounds under rows and paints grid lines above block backgrounds and below inline foregrounds.

The grid handles horizontal tables with at most one million track intersections. Vertical and larger grids retain ordinary borders. Patterned and three-dimensional border strokes, transparency at joins, painting across transformed subtrees and complex captions remain incomplete.

## 0.3.0-dev.20 development

The [counter renderer](vendor/catpaw-layout/src/generated/counters.rs) formats list markers and generated text from CSS rules. It supports numeric, alphabetic, additive, symbolic, fixed and cyclic algorithms, custom affixes, ranges, padding, negative signs, fallback styles and extends. Named styles are resolved through Stylo. The [predefined algorithms](vendor/catpaw-layout/src/generated/counters/predefined.rs) and the [W3C additional styles](https://w3c.github.io/predefined-counter-styles/) cover Latin and non-Latin numbering. See [CSS Counter Styles](https://drafts.csswg.org/css-counter-styles-3/) for the model. Additional styles are parsed from bundled CSS on first use.

CSSCounterStyleRule updates a shared rule entry after validation. Sheet edits now invalidate generated layout even if a style name and all element properties stay unchanged. The counter implementation limits representation expansion and recursion, and currently counts padding by Unicode scalars. Image symbols, complete shadow scoping, some speech descriptors and extended East Asian ranges remain incomplete.

## 0.3.0-dev.21 development

Crowser passes the containing block's axes, the child's own writing direction and the [alignment and overflow settings](https://www.w3.org/TR/css-align-3/) to Taffy. Blocks and absolutely positioned boxes with non-stretch alignment can shrink to their content. The positioning paths use the free space after margins and insets and distinguish safe placement from explicit unsafe alignment. For block static positions the inline alignment rectangle covers the parent's content box. Grid and flex items use their own alignment algorithms. Scroll-container extensions and baseline alignment remain incomplete.

## 0.3.0-dev.22 development

[Same-origin window assignments](vendor/catpaw-bindings-boa/src/peer.rs) now support plain author objects and callbacks. The source keeps its own JS objects. Wrappers in another document identify the active source frame and document generation. Each property read, assignment or call rechecks access. An object sent back to its owner retains identity. Ordinary method calls preserve the owning object as their receiver.

The bridge limits each source to 8,192 live exports. Native objects and arrays still use serialization where supported, and only string and index property reads and writes are forwarded. Reentrant sync calls, complete reflective operations, DOM arguments and live child documents remain incomplete. A script move can give the correct event result even though a parent has only a snapshot of the destination tree.

## 0.3.0-dev.23 development

The CLI moves single-job inputs into the parser. Serializing a selected HTML subtree skips base URL discovery and style resolution. A bundle shares a reader and a selection for HTML, Markdown and plain text while keeping script output last. Static positions of inline boxes following a right-to-left run now use the logical end of the last occupied line.

## 0.3.0-dev.24 development

The [column layout code](vendor/catpaw-layout/src/tree/columns.rs) measures content at the used column width, identifies forced and avoided breaks, and balances content on either side of full-width spanners. It keeps line boxes, replaced elements and scrollable containers together where possible. Client rectangles, offsets, hit testing and painting share a fragment map. Stylo now exposes break rules, column dividers, fill and inherited line-count constraints. See [CSS Multi-column Layout](https://www.w3.org/TR/css-multicol-1/) and [CSS Fragmentation](https://www.w3.org/TR/css-break-3/).

Crowser limits the number of columns and fragments per flow to 1,024 and limits recursive spanner traversal to 128 levels. The painter caps work at 16,384 column fragments per image. Nested breaks in tables, grids and flex items, decorations that repeat at a break, margin handling, transformed content, print pagination and complex spanners remain incomplete.

## 0.3.0-dev.25 development

Long JavaScript strings can now append short pieces without repeatedly copying the entire prefix. The [string view](vendor/boa_string/src/vtable/slice.rs) stores an immutable boundary into a shared append-only list. Reading the content materializes a contiguous buffer once per view. Pieces never point back into a prefix list. Branches and groups exceeding 2,048 pieces or 256 Ki UTF-16 code units of tail start a fresh list. Small additions retain the direct path.

## 0.3.0-dev.26 development

Crowser's [media element state](vendor/catpaw-web/src/media_elements.rs) now keeps markup and script-created tracks on one list. Source replacement cancels a pending load and clears the existing cue list. The [cue implementation](vendor/catpaw-bindings-boa/src/extensions/tracks.js) supports WebVTT timestamps, cue settings, basic regions and inert markup, with add, remove, seek and change notifications. The media element can be positioned by script. This early version predates the decoders and playback clock added in dev.63. Active cues reflect supported script-driven seeks. Malformed input recovery, track selection and event timing are partial. See the [HTML text track model](https://html.spec.whatwg.org/multipage/media.html#text-tracks) and [WebVTT](https://www.w3.org/TR/webvtt1/).

The shared Fetch and XHR [cross-origin checks](vendor/catpaw-web/src/cors.rs) validate redirect responses before using their location or exposing a manual redirect. An allow-origin response must supply exactly one matching field. Credentials require explicit permission. See [Fetch HTTP processing](https://fetch.spec.whatwg.org/#http-fetch) and [the CORS check](https://fetch.spec.whatwg.org/#cors-check). This is a partial browser implementation. Keep untrusted content separate from sensitive files, cookies and private services.

## 0.3.0-dev.27 development

Stylesheet rules expose the same live typed property map operations as inline styles. CSS numeric arrays, unparsed values and transform lists expose indexed iterators and array-style callbacks. Typed RGB, HSL and HWB values support mutable channel objects and CSS serialization. The canvas also accepts normalized RGBA records. Full color space conversion and parsing of every [CSS Typed OM](https://drafts.css-houdini.org/css-typed-om-1/) color are still incomplete.

## 0.3.0-dev.28 development

Intersection observers walk the target's layout ancestors and intersect nested overflow clips. Scroll margins apply to scrollports, including a scrolling root, independently of root margins. Painting, hit testing and observer geometry allow overflow on an unclipped axis. Unrendered boxes have no intersection. For compatibility with the pinned Chromium tests, vertical margin percentages use height and horizontal percentages use width. This differs from the width basis for both axes in the [Intersection Observer draft](https://w3c.github.io/IntersectionObserver/). Occlusion, nonrectangular clips, delivery timing and cross-document observations remain incomplete.

## 0.3.0-dev.29 development

The layout tree computes [scroll snap positions](https://drafts.csswg.org/css-scroll-snap-1/) for the window and nested scrollports. Candidates use transformed geometry, scroll margins, scroll padding and writing direction. Relative moves respect direction and compulsory stops. Layout changes can preserve the same target by node identity. Large targets can be scrolled internally. Scroll and scrollend events share a pending queue. Script focus honors preventScroll and distinguishes partial visibility from fully offscreen elements.

The document scroll range now includes absolute boxes positioned against the initial containing block and excludes fixed boxes. Leading atomic inline boxes use their containing block's wrap mode for both intrinsic sizing and line breaking. Remaining gaps include smooth animation, negative scroll ranges, multi-column and single-axis capture, newer snap events and overlapping oversized areas.

## 0.3.0-dev.30 development

[Scroll anchoring](https://drafts.csswg.org/css-scroll-anchoring-1/) preserves a visible element or text run when content earlier in a scrolled document moves. The engine uses node identity across reflow, descends into partially visible blocks, prioritizes focus and skips fixed, sticky and excluded subtrees. It clamps offsets after content shrinks and gives snap targets precedence. Changes to an anchor's position, margins, sizing and transform can suppress compensation. Negative scroll ranges, editing, history restoration, nested frame behavior and some fragment layouts remain incomplete.

## 0.3.0-dev.31 development

The layout tree now retains resolved grid tracks and line names for [CSS Grid style queries](https://www.w3.org/TR/css-grid-1/#resolved-track-list). CSSOM reads reflect the layout after changes to container size, the implicit grid and independent subtree reuse. The authored declaration stays intact. Subgrid and masonry sizing remain incomplete.

## 0.3.0-dev.32 development

Named [CSS anchors](https://drafts.csswg.org/css-anchor-position-1/) can supply insets, dimensions or margins to positioned boxes. The layout pass checks named scopes, tree order and shadow-root boundaries, resolves side keywords and percentages, and applies direct fallbacks or auto sizing. Position areas can try another area or a flip when the initial choice overflows. Reflow uses the measured anchor border box. Nested anchor calculations, named try rules, implicit popover relationships, anchor visibility, orthogonal layout and fragmentation remain partial.

## 0.3.0-dev.33 development

A nested navigation now evaluates the final response's [CSP frame-ancestors policy](https://w3c.github.io/webappsec-csp/#frame-ancestors-navigation-response) and [X-Frame-Options](https://html.spec.whatwg.org/#the-x-frame-options-header) before creating a child realm. Multiple enforcing policies apply together. Report-only policies do not grant or deny embedding. A blocked navigation discards the response and loads an empty, opaque document. The initial child location refers to about:blank until the new view is ready. The [two-origin regression test](tests/frame_policy.py) covers explicit hosts and ports, nested embedding, redirects, duplicate policies, header precedence and allowed scripts.

This is a partial embedding policy implementation. It does not cover CSP as a whole, policy violation reports, all service worker paths, or every source expression. Keep previews isolated and use trusted pages only.

## 0.3.0-dev.34 development

A single-node DOM insertion borrows its input until insertion finishes. Fragments retain the list of nodes being moved. Appending at the end no longer scans earlier siblings, since a valid live range cannot extend past that point. Insertions before a sibling and removals still update live ranges. Frames and custom-element reactions now follow [shadow-including tree order](https://dom.spec.whatwg.org/#concept-shadow-including-tree-order) without allocating a child list at each step. Scoped custom-element registries are still missing.

## 0.3.0-dev.35 development

The style engine parses row and column rules, shared rule shorthands, break modes, overlap order, visibility and endpoint insets. Grid decorations use the placed track and span data. Flex rules group the physical items by line. The painter clips rules, supports solid, dashed, dotted and double strokes, and applies the configured crossing order. Lists, collapsed tracks, fragmented grids, grid lanes, complex flex alignment and the full [gap decorations model](https://drafts.csswg.org/css-gaps-1/) still need work.

## 0.3.0-dev.36 development

Grid, flex and column gaps accept comma-separated rule lists, positive integer repeats and one automatic repeat per list. The engine resolves colors, widths and styles per gap without expanding large repeat counts in memory. Collapsed grid tracks still contribute CSSOM line numbers and are skipped for decorations. It supports interpolation between matching list structures. More complex animation combinations, flex fragmentation, grid lanes and some junction insets remain incomplete.

## 0.3.0-dev.37 development

[Scoped custom-element registries](https://html.spec.whatwg.org/multipage/custom-elements.html#custom-elements-api) now own separate names, callbacks, pending definitions and constructor lookups. Elements and shadow roots can retain an explicit registry or defer upgrades with a null registry. Fragment parsing, creation, initialization and cloning carry that association. The page keeps in-use registries alive for its lifetime. Declarative shadow trees, cross-window registries, import and adoption semantics and some constructor reentry cases still need work.

## 0.3.0-dev.38 development

[Declarative shadow roots](https://html.spec.whatwg.org/multipage/parsing.html#parsing-main-inhead) attach during document parsing, and the explicit HTML parsing APIs can opt in. Ordinary innerHTML stays inert. Shadow roots support a same-mode initialization call, template attributes, opt-in cloning and explicit serialization. Manual slot assignment updates the ordered node list and queues slotchange. A registry can defer upgrades in declarative markup. Partial cases include slot event timing, adoption between windows, element internals, and script interaction during parser reentry. The HTML parsing APIs reject an explicit sanitizer option because sanitization is unavailable.

## 0.3.0-dev.39 development

The layout adapter treats a degenerate ratio as absent. Replaced elements can use a resource's natural ratio or an authored value. Borders, padding, size containment and definite dimensions participate in [ratio transfer and sizing constraints](https://drafts.csswg.org/css-sizing-4/). Blocks with an automatic minimum can grow to hold content. Orthogonal sizing, floats, intrinsic contributions in grids and flex items, and some containment combinations remain incomplete.

## 0.3.0-dev.40 development

The browser installs editing methods with stable prototype descriptors and creates the editing implementation in the calling document on first use. The evaluator now passes source as data to a realm-local function and uses the original JSON and promise operations for the result. Author scripts still see their own global replacements. The browser handles completion values, thenables, undefined and BigInt conversion without compiling a new wrapper around each command.

## 0.3.0-dev.41 development

Secure WebSockets can negotiate [extended CONNECT over HTTP/2](https://www.rfc-editor.org/rfc/rfc8441.html) with the server's SETTINGS permission. If that permission is unavailable during negotiation, the browser can open a separate HTTP/1.1 connection. It does not retry a rejected CONNECT. Both transports use the configured TLS roots, address and proxy policy, cookie jar, subprotocol validation and WebSocket frames. Responses deliver cookies on the page's network turn. Only explicitly supplied URL credentials are used for Basic authentication over TLS. Handshakes to the same host and port are serialized.

The client uses a dedicated HTTP/2 connection per WebSocket. It has a short negotiation window before falling back, and does not yet pool extended connections, support WebSocket extensions or use HTTP/3. This work postdates the dev.40 comparison.

## 0.3.0-dev.42 development

[CSS transforms](https://drafts.csswg.org/css-transforms-2/) use [reference boxes](https://www.w3.org/TR/css-transforms-1/#transform-box) and resolved origins. The engine projects a plane through a homogeneous matrix, clips its bounds at the camera and inverts the projection for pointer tests. Painting uses a direct affine path when possible and samples a temporary premultiplied layer for perspective. Backface visibility uses the accumulated orientation through unflattened ancestors.

Depth intersection and sorting, nested perspective, SVG reference boxes and some animated transforms remain incomplete. The rendering path still flattens groups to layers.

## 0.3.0-dev.43 development

The [dialog](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element) and [popover](https://html.spec.whatwg.org/multipage/popover.html) APIs maintain a document top layer, focus history and coalesced toggle tasks. Buttons and inputs can invoke popovers. Buttons support command targets, built-in actions and custom commands. Dialog submission returns the submitter value. Cancelable close requests, Escape, click dismissal, shadow retargeting, nested focus delegation and element removal use the same document state. Details elements schedule toggle events through that queue.

Backdrop boxes, interest invokers, animation of the overlay property, some reentrant event sequences, nested hints, focus and inertness across frames, and dismissal on the modal backdrop need more work. There is no native OS window or permission prompt involved.

## 0.3.0-dev.44 development

Crowser resolves [top layer and backdrop rules](https://drafts.csswg.org/css-position-4/) through Stylo, using the [HTML user agent defaults](https://html.spec.whatwg.org/multipage/rendering.html). Each visible backdrop has a viewport box below its originating element. Authored positions, sizes, colors, borders, inherited variables and opacity participate in layout and painting. Computed styles also resolve marker, placeholder, file-selector-button and details-content rules on demand. Drawing all those controls and transitioning overlay removals remain incomplete.

Positioned fit-content boxes use their measured size to distribute automatic margins. A parent's perspective applies to its flat-tree children, independently of the absolute containing block. Backface-hidden boxes without a transform in a 3D group no longer suppress independently visible children. There is still no general depth sorting.

## 0.3.0-dev.45 development

An HTML page has an inert template document. A template clone can adopt the target document's registry when inserted. The explicitly deferred registry case stays distinct. [ElementInternals](https://html.spec.whatwg.org/multipage/custom-elements.html#the-elementinternals-interface) supports custom states, CSS state matching, access to a component's shadow root, accessibility default properties and opt-in form controls. Forms include these controls in their collections, validation, reset and submission. String, File and FormData values participate, with a copy of the submitted entry list. Labels are a live node list. See also the [DOM cloning algorithm](https://dom.spec.whatwg.org/#concept-node-clone).

The accessibility attributes are script-facing defaults. There is no complete platform accessibility tree. Form state restoration, dynamically reassigned owners, callback ordering, scoped registries across documents and shadow focus still have known gaps.

## 0.3.0-dev.46 development

The HTML tokenizer reads lowercase ASCII tag names and ordinary quoted attributes from one buffer. It waits to consume input until the complete tag has been recognized. The existing state machine handles partial tags, control characters, character references, duplicate names and unusual syntax. The paths share token emission and HTML tree construction. Tests compare serialized trees, parse errors and script stops for a whole input, single-character chunks and every two-way split.

## 0.3.0-dev.47 development

[File API](https://w3c.github.io/FileAPI/) reads keep a generation number so events from an aborted operation cannot overwrite a later read. Progress runs during loading and empty inputs skip it. Array buffer results retain their identity. Text reads use the explicit label, then the MIME charset, and default to UTF-8, with BOM handling. Blob streams support text decoding. Workers can use FileReaderSync. Blob slices use clamped offsets and detached views contribute no bytes. Request clones and opened XHR objects retain a reference to the resolved blob even when the URL is revoked. New requests must still resolve the name and use GET.

Cross-document revocation, worker partitions, MIME parameter parsing, byte ranges and teardown during a read need further work. The pinned Chromium build differs on the charset fallback and a read started by an abort listener. The tests for those cases follow the File API requirements.

## 0.3.0-dev.48 development

[Canvas pixel operations](https://html.spec.whatwg.org/multipage/canvas.html#pixel-manipulation) enforce signed coordinate ranges, leave out-of-bounds samples transparent, normalize negative dirty rectangles and clip before copying. The drawing code treats an empty stroke rectangle as a no-op, includes points on path edges and ignores nonfinite corner radii. Path curves are still approximated by segments for hit tests. High dynamic range and floating-point image data are incomplete.

## 0.3.0-dev.49 development

Canvas contexts now preserve kerning, stretch, capitalization and text-rendering preferences across save and restore. The shaper receives the width and OpenType feature settings. CSS parsing rejects invalid shorthands before changing state. Percentages and em sizes use the canvas element's computed font size or a 10px fallback. Results depend on installed fonts. Full CSS font grammar, synthetic caps and geometric precision are incomplete.

## 0.3.0-dev.50 development

[Window targeting](https://html.spec.whatwg.org/multipage/nav-history-apis.html#window-open-steps) resolves _self, _parent, _top, _blank and named windows within the frame tree. The [target selection rules](https://html.spec.whatwg.org/multipage/document-sequences.html#the-rules-for-choosing-a-navigable) also apply to links. Window names persist across documents in a context. Closing a popup retires its name. The opener link can be omitted or disowned. The noreferrer feature suppresses the initial popup referrer.

Private, script-enabled headless sessions can create virtual windows without a gesture, matching the automation control's popup configuration. They count against the frame budget and do not open OS windows. Use `--block popup` to prevent new auxiliary contexts. Hosted sessions without private network access still require activation. Sandboxed descendants and jobs using host-blocking rules cannot create popups. Full cross-document scripting, feature tokenization, opener policy and popup isolation remain incomplete. Use only trusted inputs in an isolated environment.

## 0.3.0-dev.51 development

Related windows now expose Location objects backed by the frame tree. The document and its window share a location per document generation. Same-document hash changes keep the object, while a saved reference from a retired document cannot navigate its replacement. Foreign property reads, writes and descriptor inspection check the active principal. The parent or opener can navigate an allowed target without reading its URL.

Document views are still snapshots, and full browser history traversal, initial blank navigation races and the complete cross-origin property model need further work.

## 0.3.0-dev.52 development

The [WebAssembly JavaScript API](https://webassembly.github.io/spec/js-api/) uses [Wasmi](https://docs.rs/wasmi/latest/wasmi/) to validate and interpret binary modules. The browser supports compilation from buffers and responses, reflection on module declarations and custom sections, instantiation and calls to numeric function exports. Module cloning sends bytes and compiles in the receiving realm. Cross-origin module delivery triggers messageerror. No process handles, OS imports or file APIs are linked into a module.

This first implementation caps module input at 16 MiB, linear memory at 32 MiB per instance, tables at 65,536 elements and execution at ten million fuel units per call or start. It also applies Wasmi's strict module limits. Host imports, non-function exports, streaming compilation before a full response arrives, SIMD and JS reference values are not implemented. Use an isolated environment for trusted content.

## 0.3.0-dev.53 development

The [origin-keyed agent cluster flag](https://html.spec.whatwg.org/multipage/browsers.html#origin-keyed-agent-clusters) now uses the top and frame responses. The frame tree remembers secure opt-in decisions for each tuple origin. Opaque origins are isolated. For eligible HTTP(S) pages with site-keyed agents, the [legacy domain setter](https://html.spec.whatwg.org/multipage/browsers.html#dom-document-domain) checks host syntax, suffix boundaries and the public suffix list. The DOM check requires both documents to opt into the same effective domain and scheme. Storage, networking, author callbacks, message origins and Wasm transfer still check their own principals.

Readable embedding elements are local document views. Full opener grouping, cross-origin isolation, page policy inheritance and active frame synchronization remain incomplete. The engine is for trusted content in isolation.

## 0.3.0-dev.54 development

Stylo matches [scoped rules](https://drafts.csswg.org/css-cascade-6/#scope-atrule) with selector roots, limits and proximity, including the style owner's parent as an implicit root in the light tree. Changing that parent changes the cached sheet identity. CSSScopeRule exposes the parsed start and end selector lists. The engine also enables custom-property style queries, font-tech conditions and starting-style parsing. Shadow-root scoping, relative selectors, animated style recalculation and container invalidation are still partial.

## 0.3.0-dev.55 development

Frame loads support HTML, XML and text data URLs with opaque origins. The iframe sandbox and enforced CSP sandbox directives propagate script and origin restrictions into child frames. Script elements and inline handlers obey the script restriction. Report-only policies do not impose it. This is partial sandbox support and does not provide a complete security boundary.

Native reentry from custom element reactions stops at depth 64 with a diagnostic. Ordinary connections after the failing chain continue. Stylo ranks each assigned slot by its original depth so its packed cascade level can saturate without reversing the priority of the outer slots.

## 0.3.0-dev.56 development

A loaded iframe retains its WindowProxy across source changes. Only the last queued request starts a load. Lazy iframes use the same projected bounds and scroll clipping as intersection observation with a 1,250px margin. Hidden and distant frames wait without delaying their parent's load event. Eager loading, explicit navigation and visibility changes can resume them. Same-origin SVG documents are exposed according to their MIME type. A one-dimensional canvas stroke is a closed path and respects line joins.

Frame history traversal, cross-frame script scheduling and loading during overlapping navigations are still incomplete. Earlier versions of the code did not model all those differences.

## 0.3.0-dev.57 development

Back and Forward use the shared session history of the top-level context and its frames. A step in a live document restores its state and dispatches popstate. Navigating between child documents reloads their URLs. Dropping a frame removes its steps. Replacing a pending initial load preserves history length. Forms, links and window.open resolve the current context before its named children.

Cross-document replay still lacks a back-forward cache, full serialized state restoration and POST resubmission. Overlapping navigations and pre-load replacement are incomplete.

## 0.3.0-dev.58 development

[Fetch](https://fetch.spec.whatwg.org/) and [XHR](https://xhr.spec.whatwg.org/) resolve a single byte range on a Blob URL. Invalid and multiple ranges fail. XHR caches parsed JSON, ArrayBuffer and Blob values for a single request, decodes JSON as UTF-8 and retains a request opened inside an abort handler. An asynchronous upload with a body snapshots listeners at send time. Checked preflight grants are page-local, limited to 128 entries and keyed by origin, target URL, credentials, method and unsafe header names. Expiry observes both virtual and elapsed time. Sandboxed documents use opaque request origins.

The JS engine fills a string builder directly when repeating a string, keeping the loop budget without allocating a descriptor per repetition. Response streaming and cross-page preflight sharing remain incomplete.

## 0.3.0-dev.59 development

[View transitions](https://drafts.csswg.org/css-view-transitions-1/) support asynchronous updates, promise settlement, skipping, replacement and duplicate capture checks. The [scoped API](https://drafts.csswg.org/css-view-transitions-2/) includes mutable types, root selector matching and waitUntil. A document capture holds frame callbacks while the update runs. The viewport renderer crossfades the old pixels into the live layout within the affected bounds. Captures have a combined 64 MiB budget per document.

This first implementation uses a rectangular clip and a 250 ms linear fade. It does not reconstruct each named pseudo-element as a separately animated layer. Full-page, transparent and custom clip exports use the live page. Cross-document transitions and author control over timing remain open.

## 0.3.0-dev.60 development

Sandbox flags belong to the committed document. A replacement document can clear a restriction from the pending blank document, while changing the element alone leaves the current document's policy intact.

On GNU/Linux with a small address-space limit, the CLI reduces the number of [glibc allocation arenas](https://sourceware.org/glibc/manual/latest/html_node/Malloc-Tunable-Parameters.html) before creating browser threads. This reserves more of the existing limit for stacks and heap allocations. Unlimited processes, other platforms and explicit arena settings keep their previous behavior. Rust still uses mimalloc on Linux.

## 0.3.0-dev.61 development

Parser-blocking network scripts can yield to timers and frame callbacks in the body. The engine checks [internal resource links](https://html.spec.whatwg.org/multipage/links.html#link-type-expect) against the current document, media and fragment. A head link can hold rendering until its named target is parsed. A shadow tree can supply the link, while the fragment must resolve in the document tree.

This models waits on external classic scripts. It does not yet handle every stylesheet, async script, module or cross-frame scheduling dependency.

## 0.3.0-dev.62 development

Network images go through the existing Fetch redirect and CORS checks. The image decoder can consume pixels from an opaque response while the script-facing Fetch body stays empty. The image cache keeps the original permission with the pixels and distinguishes credentials modes. [Canvas readback](https://html.spec.whatwg.org/multipage/canvas.html#security-with-canvas-elements) checks the bitmap's origin-clean flag. Drawing another canvas or assigning a pattern propagates that flag. Resizing clears the bitmap. Empty exports and JPEG encoding are supported.

Lazy image selection observes the viewport and checks already available images first. This does not implement all image sources, caching directives or SVG and media readback cases.

## 0.3.0-dev.63 development

[Media elements](vendor/catpaw-web/src/media_elements.rs) select and fetch sources, track readiness, emit [media events](https://html.spec.whatwg.org/multipage/media.html#mediaevents), seek, loop and update played and buffered ranges. [The decoder](vendor/catpaw-web/src/media_decode.rs) counts actual audio samples with [Symphonia](https://docs.rs/symphonia/0.5.5/symphonia/), and reads H.264 in MP4 with [mp4](https://docs.rs/mp4/0.14.0/mp4/) and [rust_h264](https://docs.rs/rust_h264/0.6.1/rust_h264/). Video pixels reach canvas and viewport capture. The media timeline uses the page clock. Audio is decoded without device output.

This headless implementation handles finite files up to 16 MiB, with additional bounds on sample counts, decoded dimensions and time. Video seeks are limited to short runs from a sync sample and the renderer uses 8-bit output. Live streaming, a complete caption compositor, device audio, Media Source Extensions and the full range of browser codecs remain open. The [loopback test](tests/media_playback.py) verifies WAV playback and failure handling, plus an AVC canvas frame when given the WPT directory.

## 0.3.0-dev.64 development

[Module maps](https://html.spec.whatwg.org/multipage/webappapis.html#module-map) distinguish the requested module type in scripts, modules and the realm. Dynamic imports validate attributes before queuing evaluation. In-flight Blob imports retain their selected bytes when a URL is revoked. A parsed module and its parse error keep their identity. Network and MIME failures allow a retry. Module fetches use the browser's CORS redirect checks. Unsupported worker imports reject early.

The module loader does not yet implement all import map scope and conflict rules, deferred evaluation and concurrent error ordering.

## 0.3.0-dev.65 development

[Session history](https://html.spec.whatwg.org/multipage/browsing-the-web.html) rejects a traversal from a restricted frame if any affected target is disallowed. The shared cursor remains unchanged. HTML [document input streams](https://html.spec.whatwg.org/multipage/dynamic-markup-insertion.html) now parse incremental writes in child and detached documents. A complete character reference appears immediately even when a write ends just after its semicolon. Child script execution still requires the embedder to commit the rewritten document, and access to cross-realm objects is partial.

## 0.3.0-dev.66 development

[BroadcastChannel](https://html.spec.whatwg.org/multipage/web-messaging.html#broadcasting-to-other-browsing-contexts) shares messages across eligible frames and workers with the same origin and top-level origin in one frame tree. Each destination decodes a separate graph. Closed listeners are skipped. Separate browser sessions are isolated. A Blob worker captures its script at construction. Worker shutdown allows final messages from the running task and drops later tasks. Module workers reject importScripts, and classic imports apply MIME restrictions and hide cross-origin exceptions.

Workers still share the page thread. This does not provide parallel JavaScript execution or a persistent worker service across unrelated tabs.

## 0.3.0-dev.67 development

Same-origin scripts can pass callback functions, arrays and live DOM references between two active frames. A [scoped mutable borrow](https://docs.rs/scoped-tls-hkt/0.1.5/scoped_tls_hkt/) allows a synchronous callback into the exact suspended context. A reference is invalidated after its document generation changes. Cross-frame callback depth is capped at 32. The browser still has separate contexts and partial cross-realm APIs. Longer cycles involving a third busy frame can be rejected.

## 0.3.0-dev.68 development

[JSON.parse](https://tc39.es/ecma262/multipage/structured-data.html#sec-json.parse) uses a direct UTF-16 reader. It preserves individual surrogate code units, negative zero, duplicate keys, data properties named __proto__ and the text of primitive values for a reviver. Parsing does not invoke the JS compiler. The reader limits nesting to 512 levels. JSON.rawJSON and stringification retain their separate implementations.

## 0.3.0-dev.69 development

Local linked sheets are visible to the next parser script and dispatch their events asynchronously. Removing the disabled attribute [explicitly enables a link](https://html.spec.whatwg.org/multipage/semantics.html#the-link-element). Moving that element retains its state. A clone has its own state. A detached stylesheet can still be inspected but no longer has an owner node. Named stylesheet set selection and imported sheets are incomplete.

## 0.3.0-dev.70 development

Script can inspect and edit [keyframe rules](https://drafts.csswg.org/css-animations-1/#interface-csskeyframesrule) and their declaration blocks. Indexed access and findRule share the same objects until deletion. CSS.registerProperty uses [the per-document registry](https://drafts.css-houdini.org/css-properties-values-api-1/#the-registerproperty-function) in Stylo. The separate screenshot renderer receives the same registrations. CSSPropertyRule exposes the declarative descriptors. Additive effects and accumulated iterations still need work.

## 0.3.0-dev.71 development

Keyframe effects support additive and accumulating composition at creation. The [Web Animations Level 2 iteration composite option](https://drafts.csswg.org/web-animations-2/#iteration-composite-operation) accumulates the last frame for completed iterations before interpolating the next segment. Properties without suitable arithmetic retain their replacement values. Changing these options after creation is still unsupported.

## 0.3.0-dev.72 development

Lazy audio and video elements wait until document load and a nearby visible box before requesting media. Explicit playback and eager loading can resume a request. Decoded video dimensions take part in layout and viewport captures. Video poster rescheduling, WebM and mid-stream changes of size remain incomplete.

## 0.3.0-dev.73 development

The layout pass exposes [scroll-state container queries](https://drafts.csswg.org/css-conditional-5/#scroll-state-container) for scrollability, the last relative scroll direction, sticky offsets and snap targets. Styles are resolved against a snapshot of the prior layout pass with the same convergence limit as size queries. Logical directions use the container's writing mode. The static renderer also measures the scrollport. This is partial support for scroll-state and its timing semantics.

## 0.3.0-dev.74 development

CSS animation and transition listeners receive start, end, cancellation, iteration and transition run events. The event loop samples native effects and schedules timeline boundaries when listeners are present. Event objects expose elapsed time in seconds, the pseudo-element and the animation or property name. Ordering of simultaneous effects and changes between samples remain approximate.

## 0.3.0-dev.75 development

The HTTP Refresh header and HTML meta element share [declarative refresh parsing](https://html.spec.whatwg.org/multipage/semantics.html#shared-declarative-refresh-steps). The first accepted directive schedules an HTTP(S) navigation after load using the existing navigation limits. Disallowed scripts in sandboxed documents block automatic refresh. Same-origin readers of frame documents can obtain the previous URL filtered by the default referrer policy. This does not cover all response and element policy overrides.

## 0.3.0-dev.76 development

[Opener policy](https://html.spec.whatwg.org/multipage/browsers.html#cross-origin-opener-policies) is checked when an HTTP(S) document commits in a top-level window. A group switch clears the name, cuts opener references and prevents cross-group DOM access, targeting, messaging and remote closure. Named GET form submissions can open a new popup. A child document with `allow-same-origin` remains subject to the committed origin and response restrictions. Redirect policy changes, report-only collection, named POST popups and complete embedder-policy isolation are still outstanding.

## 0.3.0-dev.77 development

The style engine parses a document’s color-scheme metadata with the CSS property parser, invalidates computed colors after changes and leaves the media preference intact. The root uses CanvasText. Typed maps preserve opaque lists and distinguish specified keywords from computed timing functions. Additional SVG, typography and layout properties participate in parsing and the cascade. Some of these properties still lack painting, layout or hit testing effects.

## 0.3.0-dev.78 development

Top-level document policies receive the original repeated HTTP fields. The command path also processes declarative refresh on pages without scripts when scripting is enabled. Removing an iframe leaves its loaded popups alive, and a popup can observe its opener closing. Pending initial fetches still depend on the initiating frame.

## 0.3.0-dev.79 development

The HTML tokenizer distinguishes processing instructions from ordinary comments. The tree builder can apply [named template updates](https://html.spec.whatwg.org/multipage/scripting.html#find-markers) to a matching marker or nested range as content arrives. Unmatched templates retain inert content. Streaming setters, cross-document mutations during replacement and some namespace transitions remain incomplete. The [popup target algorithm](https://html.spec.whatwg.org/multipage/document-sequences.html#the-rules-for-choosing-a-navigable) limits forced noopener for cross-origin frames to strict same-origin policies.

## 0.3.0-dev.80 development

[Intersection visibility](https://w3c.github.io/IntersectionObserver/#visibility) accounts for ancestor effects, transforms, opacity, later paint layers and embedding frames. Visibility changes can trigger entries without a change in ratio. The delay applies per target and a timer requests a frame when a change has been throttled. The estimate uses rectangular paint bounds. Complex stacking, masks, fragmented elements, animated transforms and precise SVG ink extents are incomplete.

## 0.3.0-dev.81 development

[StorageManager](https://storage.spec.whatwg.org/#storagemanager) reports the local storage area's actual UTF-16 usage and its 5 MiB limit. Workers can inspect the same origin's usage. The ephemeral profile denies persistent storage requests. Session storage has a separate allowance. Quota failures expose the [Web IDL exception type](https://webidl.spec.whatwg.org/#quotaexceedederror) with optional limits. IndexedDB adds an ephemeral 64 MiB budget to the estimate once data is committed. Persistent storage buckets remain unsupported.

## 0.3.0-dev.82 development

The layout pass refines [baseline-sharing groups](https://drafts.csswg.org/css-align-3/#baseline-sharing-group) using line metrics, resolved track edges, logical margins and writing modes. It can align last baselines, synthesize missing baselines and grow single-line auto-sized containers. Multiple flex lines, intrinsic sizing, percentage-dependent tracks and baselines exported by complex tables and columns remain partial.

## 0.3.0-dev.83 development

Blank and srcdoc documents retain their creator’s [fallback base URL](https://html.spec.whatwg.org/multipage/urls-and-fetching.html#fallback-base-url). A synthetic document starts at about:blank. Relative resource attributes and legacy navigation methods use the document’s encoding when parsing queries. Assigning [hyperlink search](https://html.spec.whatwg.org/multipage/links.html#dom-hyperlink-search) uses UTF-8. Nested navigation initiators, base mutation timing and imported cross-realm document state are incomplete.

## 0.3.0-dev.84 development

The initial text color resolves through the [used color scheme](https://drafts.csswg.org/css-color-adjust/#color-scheme-processing). The CSS cascade now accepts additional print, page, typography, text decoration, motion path, SVG and UI declarations. Several properties have syntax and computed style support only. Motion path painting, font palette selection, automatic field sizing and text clipping remain incomplete.

## 0.3.0-dev.85 development

A DOM parser created in a same-origin child window tracks the constructor document for URL resolution. [Ancestor origin lists](https://html.spec.whatwg.org/multipage/dom.html#ancestor-origins) expose a read-only sequence and change to an empty list when the document is detached. Iframe navigations capture their referrer policy before the first request, including for inherited initial documents. This remains a partial implementation of navigation and cross-realm DOM behavior.

## 0.3.0-dev.86 development

In-flow blocks split enclosing inline boxes into separate lines without changing DOM parentage. The layout tree tracks all resulting fragments for client rects and outer border placement. Atomic inline boxes participate in bidirectional ordering as object replacement characters. Float interaction and decorations across complex splits remain partial.

## 0.3.0-dev.87 development

The first rendered HTML body supplies the [principal writing mode](https://drafts.csswg.org/css-writing-modes-4/#principal-flow) for layout when containment permits. Computed root styles retain the author’s values. Sideways writing modes project text, inline objects and text rectangles into the page. Vertical glyph selection, complex bidi ordering and some mixed-flow tables are incomplete.

## 0.3.0-dev.88 development

[HTML dimension hints](https://html.spec.whatwg.org/multipage/rendering.html#attributes-for-embedded-content-and-images) supply a preferred aspect ratio while the canvas buffer retains its own dimensions. Intrinsic sizes honor transferred minimum and maximum constraints. Percentage resolution through indefinite containers remains incomplete.

## 0.3.0-dev.89 development

The screenshot path composites committed frame surfaces with alpha and a shared pixel budget. Recognized HTML object and embed resources use frame navigation, response type and embedding policy checks. Parent script access remains subject to origin checks. This does not yet cover arbitrary plugin formats, all fallback-representation transitions or live mirroring of every parent-side change.

## 0.3.0-dev.90 development

[Motion path geometry](https://www.w3.org/TR/motion-1/#offset-transform) now drives the same matrix for layout queries, hit testing and rendering. Rays use the reference box and anchor. Circles, ellipses, polygons, rectangular paths and SVG path strings use arc length, tangents and closed-path wrapping. Referenced SVG elements, rounded corners on inset paths and CSS shape() commands remain incomplete.

## 0.3.0-dev.91 development

Column layout accounts for visible overflow below the normal flow, including descendants of positioned boxes. Absolute and fixed children positioned directly against the container use its full dimensions. Nested column, replaced and overflow clipping boundaries limit traversal.

## 0.3.0-dev.92 development

Early column breaks expand intervening horizontal auto-sized containers. Their lines and child positions follow the same break offsets as paint and geometry. Fragmented layouts skip reuse of previously translated coordinates. Vertical flow, multiple rows and spanners still need independent handling.

## 0.3.0-dev.93 development

The columns shorthand accepts a height after a slash and resets column-wrap. Layout allocates rows with row gaps, balances a final partial row, limits expansion at CSS maxima and measures replaced spanners intrinsically. Early break expansion still covers only single horizontal rows. The line breaker now tracks line-break anywhere, keeps preserved tabs blank, and resolves numeric or length tab stops during intrinsic measurement and when wrapping. The 0.5ch threshold uses the shaped run’s font.

## 0.3.0-dev.94 development

SVG transform, origin and basic paint attributes enter the cascade as presentation hints. Inline graphics share the CSS transform matrix code and use shape, stroke or viewport bounds. Computed paint and transforms are serialized only for rasterization. Public XML serialization retains author attributes. Deep group bounds, nested coordinate systems, vector hit testing and 3D projection within an SVG remain incomplete.

## 0.3.0-dev.95 development

Absolute and fixed descendants positioned against a more distant containing block use their original grid or flex container to compute static offsets. Explicit insets still win independently on each axis. Block alignment uses the hypothetical block-start line. Centered shrink-to-fit sizing requires more work.

## 0.3.0-dev.96 development

Image sets use the CSS engine’s selected candidate. Natural raster and SVG dimensions account for the selected density. Color interpolation includes missing stop resolution, transition hints and bounded sampling in the specified color space. Repeating and conic images use the actual stop period. Ellipses use both radii and CSS side or corner extents.

## 0.3.0-dev.97 development

Ranges map UTF-16 endpoints onto visual glyph clusters and group selected fragments by line and direction. Highlight and HighlightRegistry retain live and static ranges, registration order and priority. Point queries use the same text geometry and gate shadow roots. Highlight painting and named pseudo styles follow separately. Generated text and some transformations of source text still lack an exact offset map.

## 0.3.0-dev.98 development

The renderer resolves named CSS highlight rules for each active registry name, then paints selected text backgrounds and glyph colors in priority order with the ordinary selection on top. Ordinary selection and named highlight colors are available from computed style. Highlight inheritance, CSSOM selector serialization, text decorations and container-relative metrics remain partial.

## 0.3.0-dev.99 development

Transformed border boxes and visible overflow contribute to scrollable extents. Scroll queries visit branches with transforms, apply nested matrices in scrollport coordinates and skip unreachable content. RTL, vertical and reversed flex axes can scroll toward negative offsets. Scroll anchoring and snap clamping respect those directions.

## 0.3.0-dev.100 development

Smooth requests honor explicit behavior or the scrollport’s computed scroll-behavior. Animation frames interpolate toward the snapped destination, and a new request on the same port interrupts its predecessor. Each promise returns the interruption bit and waits for every affected port. Motion duration is a bounded function of distance. Layout changes during an animation and event delivery timing need more coverage.

## 0.3.0-dev.101 development

Same-origin child windows expose document-bound Text and Comment constructors and getComputedStyle. Synchronous queries use an inert copy with the frame's current content dimensions and local styles. This path does not run scripts, fetch linked sheets or mirror all remote realm semantics. Constructor and computed style lookup retain the frame document access checks.

## 0.3.0-dev.102 development

Computed styles return resolved inset lengths for positioned boxes. Percentage bases use container or scrollport dimensions. Automatic values use layout positions and margins before transforms or scrolling. Logical and physical shorthands share that resolution, including in same-origin frame documents.

## 0.3.0-dev.103 development

Positioned boxes evaluate named @position-try rules, area alternatives and flip tactics in the scoped CSS cascade. Each candidate can specify a new anchor, dimensions, margins or offsets before its fit is checked. If none fit, restore the original style. Remembering a successful fallback across later resize events is still pending.

## 0.3.0-dev.104 development

Position-area establishes a smaller containing rectangle for percentage sizing and inset resolution. Alignment places a popup against its anchor or an explicit edge. Position visibility can suppress drawing and pointer hits while preserving geometry. Nested transforms, clip paths and scrolling still have gaps.

## 0.3.0-dev.105 development

Scripted and static capture use the same form-control drawing code, including gauges, options, file labels and color swatches. Intrinsic control sizes and gauge direction follow the writing mode. Custom appearance and author background or border rules affect the native control face. Vertical text shaping within controls and some baselines remain incomplete.

## 0.3.0-dev.106 development

Positioned elements remember a fitting alternative across successive layout trees. The choice is checked against the originating element, layout parent, base declarations and chosen fallback. Frame processing records the last choice after script callbacks. Intermediate style reads do not commit a placement. Explicit anchor offsets within a position-area now use that track’s bounds.

## 0.3.0-dev.107 development

Tree-root lookup uses the current light tree. Inserting a leaf avoids walking its new ancestors when no host relationship is possible. A cross-tree move updates the roots of its ordinary descendants and keeps template and shadow trees separate. Clones are linked top down with an explicit work list. Moving a large subtree across roots still visits each moved node.

## 0.3.0-dev.108 development

Script and keyboard edits share UTF-16 offsets and direction. Arrow keys, range replacement, triple-click selection and insertText use the same editing state. Pointer movement updates the hit element and ancestor hover state before dispatch. Press and release expose active state to selectors. Complex graphemes, pointer capture, vertical caret navigation and editing of rich content remain partial.

## 0.3.0-dev.109 development

Document exposes caretPositionFromPoint and the legacy caretRangeFromPoint. Text selections, caret hits and control measurements share the shaped text, including loaded page fonts. Position queries honor explicit shadow roots and support same-origin frames, scaled SVG text and replaced content. General nested SVG text transforms and full support for complex text runs are incomplete.

## 0.3.0-dev.110 development

Selection changes compare logical endpoints and direction even when scripts replace the range object. Visual movement uses the shaped runs and primary caret at bidi boundaries. Selected text skips content excluded by user-select or content visibility. Scripted ranges still expose underlying DOM text. Line boundaries and rich editing behavior remain partial.

## 0.3.0-dev.111 development

Document and ShadowRoot hit queries share the clipped reverse paint traversal. Queries can continue through covered siblings, skip disabled pointer targets and retarget shadow-internal nodes for the caller. Same-origin child document queries map hits back to their source nodes. SVG group transforms, text and strokes still need fuller geometry.

## 0.3.0-dev.112 development

Inline SVG elements retain local bounds and a transform into the outer viewport. The layout queries use these for getBBox, client rectangles, text ranges and pointer targets. Text ranges map UTF-16 boundaries to shaped clusters, including surrogate pairs. The hit stack tests path fills and strokes, line segments and ellipse outlines. It also resolves mapped areas on images and skips clipped corners on rounded boxes. Curved text paths, nested transforms with complex clips, mixed text and tspan positioning and some SVG pointer-event modes remain approximate.

## 0.3.0-dev.113 development

Orthogonal block roots now [fit their content](https://www.w3.org/TR/css-writing-modes-3/#orthogonal-auto) in the perpendicular space. A fixed maximum on an otherwise indefinite containing block can reduce the viewport fallback. Inline directional spans supply paired controls to the Unicode bidi resolver, while an empty isolate creates no line. The line breaker measures trailing space before reordering. Plaintext paragraphs choose their direction again at a forced break. Complex mixed typography, alignment in vertical grids, percentage edges combined with percentage sizes and some nested scrollports remain partial.

## 0.3.0-dev.114 development

Request and Response textStream methods consume the live byte stream through a streaming UTF-8 decoder. A null body stays unused. A locked or previously consumed stream throws. The Headers constructor checks a record's ByteString keys before reading its values, while URLSearchParams retains Unicode keys. Response.json preserves the original JavaScript value for serialization, including lone UTF-16 surrogates. Progressive network response delivery, other realms and full HTTP header fidelity remain incomplete.

## 0.3.0-dev.115 development

[Emphasis marks](https://www.w3.org/TR/css-text-decor-3/#text-emphasis-style-property) use shaped clusters and the document's fonts. Ruby annotations share the base geometry, reserve room above or below a line, and move with relative positioning. Simple ruby pairs and rtc positioning work. Nested groups, multi-base spans, overhang, selection and vertical annotation shaping remain partial. [Decoration insets](https://drafts.csswg.org/css-text-decor-4/#text-decoration-inset-property) are shared across runs, including sliced fragments. Underlines, overlines and strike-throughs take their color, thickness and style from the decorating element. Ink skipping uses approximate outline bounds on horizontal runs. Some cases involving vertical alignment, percentage insets, font metrics and wave phase still fail.

## 0.3.0-dev.116 development

CSS and SVG hits now respect ancestor clip paths. The hit test resolves basic shapes against the relevant CSS or SVG geometry box. Same-document SVG clips can use shape silhouettes, local references, nested clipping and text glyphs shaped with the page fonts. The new regressions cover holes in letterforms, per-character coordinates and transformed groups. Full CSS shape functions, complex SVG text positioning, external clip paths, some paint effects and deeply nested clipping remain incomplete.

## 0.3.0-dev.116 preview

The [published preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.116) includes the engine work from dev.99 through dev.116. Its ten archives target x64 and ARM64. The [full WPT results](bench/wpt/0.3.0-dev.116/README.md), [client checks](bench/dev/CONTROLLER.md) and [speed measurements](bench/dev/0.3.0-dev.116-repeat.md) use one native Linux x64 build of the same source. The WPT leads over Blood are specific to the selected tests. Chromium still passes thousands of files missing here.

## 0.3.0-dev.117 development

The controller keeps pending evaluations on their owning thread and routes replies back to the originating client. Later commands can fulfill or reject a promise without replaying its expression. The controller cancels host callbacks on abandonment, enforces deadlines and discards results after a realm is replaced. Network interception retains its prior continuation path. Automatic background execution is still limited.

## 0.3.0-dev.118 development

Developer tools receive request, response, data, termination and failure events for HTTP exchanges from the page's real network client. Document redirects retain the loader ID. Byte captures are bounded in memory and only enabled for the CDP browser. CLI and ordinary HTTP jobs do not create an inspection log. HTTP/1 header lengths are estimated from normalized fields. Compressed HTTP/2 header lengths are unavailable. Publication occurs at controller checkpoints and does not provide a continuous stream of socket events. Request credentials are omitted from resource header events.

## 0.3.0-dev.119 development

CDP Storage operations use the requested browser context even when a tab in a different context is active. Network cookie reads filter by request URLs, with each live cookie returned once. Host-only entries preserve their effective host and derived path, and expiration and SameSite metadata survive restoration. Cookie changes synchronize the context's live tabs. Partitioned cookie storage remains incomplete.

## 0.3.0-dev.120 development

Connected console messages retain bounded lists of arguments in the source realm. Console previews read descriptors without calling ordinary getters, retain object handles for later inspection and release them by object group. Uncaught page exceptions have a separate event. Runtime bindings accept a single string, queue it in native state and are installed before page scripts on navigation. Independent isolated worlds, worker targets and frame-wide binding delivery remain incomplete.

## 0.3.0-dev.121 development

[View transitions](https://drafts.csswg.org/css-view-transitions-1/) now capture named subtrees and inline participants into isolated surfaces. Uncaptured content remains visible. A separate Stylo cascade resolves transition pseudos, classes, timing and author geometry. The compositor uses captured old pixels, live new pixels and per-group opacity and transforms, while honoring the document capture budget. Hit testing retargets visible pseudo-elements to the originating document element. Large scenes fall back to the viewport blend. Nested and scoped effects, 3D transforms, masks, offscreen overflow, live animation controls and cross-document transitions are partial.

## 0.3.0-dev.122 development

The [OffscreenCanvas](https://html.spec.whatwg.org/multipage/canvas.html#the-offscreencanvas-interface) transport validates brands, context ownership and the complete clone graph before detaching a sender. A transferred placeholder receives coalesced 2D updates over a private port. ImageBitmap transfers and copies preserve identity within the clone graph and reject closed or origin-unclean sources. Document cluster identity uses the browsing group and origin or schemeful site. Dedicated workers inherit their owner's cluster. Placeholder updates are partial for resizes and bitmap renderers. Cross-cluster, shared worker and WebGL coverage is incomplete.

## 0.3.0-dev.123 development

Canvas 2D retains modern CSS color values across save and restore, resolves relative colors and currentColor, uses the canvas color scheme for light-dark(), and interpolates modern gradient stops in Oklab. A missing dependency leaves the drawing style unchanged. A loaded zero-size SVG can decode without providing pixels. Direct drawing from an SVG image element and full color-managed wide-gamut output remain incomplete.

## 0.3.0-dev.124 development

Sibling insertions and removals refresh CSS keyframes in trees marked by sibling-count() or sibling-index(). Script play and pause controls retain precedence through recalculation and captures, following [CSS Animations 2](https://drafts.csswg.org/css-animations-2/#fans). Seeking alone keeps CSS playback controls active. Dynamic timelines and effect replacement remain incomplete.

## 0.3.0-dev.125 development

Following [CSS Grid item sizing](https://www.w3.org/TR/css-grid-1/#grid-item-sizing), a grid item with an intrinsic image ratio can retain its natural dimensions when alignment is normal. A single stretched axis can supply the other dimension. Two stretch constraints can override the ratio. Form controls with no natural ratio remain stretchable. Baseline alignment, orthogonal items and subgrid still have gaps.

## 0.3.0-dev.126 development

Typed imports use the [Fetch destination headers](https://fetch.spec.whatwg.org/#concept-fetch) and check [JSON media types](https://mimesniff.spec.whatwg.org/#json-mime-type). The module graph propagates the referring module URL, explicit referrer policies and credentials. Requests for image and media decoders carry their resource destination. Script evaluation distinguishes static import syntax errors from unsupported dynamic options, and classic scripts check the legacy target and event pair. Preload discovery, module graph concurrency, referrer policies for other loads and event ordering have remaining gaps.

## 0.3.0-dev.127 development

CDP timezone emulation uses the same bundled IANA data for Date and Intl. The automation realm adds the localized zone name to Date strings. Current and subsequent documents inherit touch settings, user agent and language overrides. Time zone transition disambiguation for local date construction and all browser region preferences remain incomplete.

## 0.3.0-dev.128 development

The global CDP offline rule suppresses new HTTP and WebSocket connections for a target. Network state can also be changed separately for navigator.onLine and online and offline events. Removing the rule restores transport. Pattern-specific rules, connection throttling and cancellation of established sockets remain incomplete.

## 0.3.0-dev.129 development

Attached CDP clients can grant, set and reset geolocation and clipboard permissions. The application keeps text in memory within a browser context and limits it to 4 MiB. Coordinates come exclusively from the emulation command. The host clipboard and GPS are never accessed. Permission change events, binary clipboard data and the full Geolocation API remain incomplete.

## 0.3.0-dev.130 development

Browser and page controllers poll active sockets between commands. Network observers receive creation, selected handshake headers, status, text and binary frames, errors and closure. The inspector retains at most 128 entries or 4 MiB per page and skips payloads larger than 1 MiB. Observations represent application messages after fragmentation handling. Nested target sessions receive their own detach events. CLI and WPT socket idle handling is unchanged.

## 0.3.0-dev.131 development

CDP pages continue processing tasks, timers, frame callbacks and network traffic while waiting for commands. Their clocks advance with elapsed time between commands unless an explicit time origin was supplied. The controller yields between short turns for input and outstanding debugger evaluations. Noninteractive CLI and WPT jobs keep their existing clock and event loop limits.

## 0.3.0-dev.132 development

Repeated CSS transition changes replace the current live effect for each property. Interpolation at an exact endpoint keeps the currentColor expression without recursively adding ineffective mix layers. Interpolation at intermediate progress still evaluates the mix. Serialization and interpolation across wider color spaces remain partial.

## 0.3.0-dev.133 development

The HTML tree builder now compares common attribute sets without allocations. Its order-independent fallback sorts references and preserves duplicate multiplicity. Active formatting checks still traverse the current list and very deep documents can exceed the page deadline.

## 0.3.0-dev.133 preview

The [released packages](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.133) contain the dev.117–133 changes. All ten platform builds and both Android checks passed on [6a9031c](https://github.com/adybag14-cyber/Crowser/commit/6a9031c665643c378cfff9d2bda211fd287bdaa8). The native [WPT results](bench/wpt/0.3.0-dev.133/README.md), [controller results](bench/dev/CONTROLLER.md) and [timing repeat](bench/dev/0.3.0-dev.133-repeat.md) record the measurements for a single CPU-specific executable.

## 0.3.0-dev.134 development

JSON serialization and array flattening account for their active traversal depth as well as the caller’s VM frames. The check uses the existing per-realm recursion budget and leaves unrelated siblings independent. CSSOM accepts concrete view-transition names and rejects wildcard and class selectors in getComputedStyle. Stylesheets retain wildcard matching. Links from an inactive document and disconnected area elements no longer trigger navigation.

## 0.3.0-dev.135 development

Before recursive parsing, dynamic eval and Function inputs with many possible delimiters get a token-based nesting check. Regular expression compilation counts unescaped groups outside character classes. These checks cap nesting at the lower of 512 and the configured VM recursion limit. The lexer pass is a precaution for dynamic code and does not provide general resource isolation. Excessively deep input and complex syntax remain reasons to use an isolated process.

## 0.3.0-dev.135 preview

[Dev.135](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.135) packages 6942aa0 and supersedes dev.133. The unmodified depth suite completed on the native and portable Linux musl x64 builds. Extremely nested input no longer exceeded the deadline in these checks, though four cross-frame callback cases still failed. The [WPT comparison](bench/wpt/0.3.0-dev.135/README.md) and [automation results](bench/dev/CONTROLLER.md) each record one fewer pass than dev.133 in their respective functional and client totals. The separate [reruns](bench/wpt/diagnostics/0.3.0-dev.135/README.md) preserve the full-run numbers.

## 0.3.0 release development

### Initial child windows

An unsandboxed blank iframe can initialize its own JavaScript realm on first access before the parent parser returns. The scheduler adopts that realm when the frame opens. Removal, navigation and document replacement invalidate the old references. The bridge checks the active origin and document generation for each operation. It handles ordinary function calls, constructor calls and live Proxy references. It preserves standard error classes without exposing the other realm’s exception object. Opaque origins and sandboxed frames retain their access restrictions. Child DOM snapshots and navigation during parsing still have limitations.

### Fragment navigation and frame events

[HTML fragment selection](https://html.spec.whatwg.org/multipage/browsing-the-web.html#scroll-to-the-fragment) uses exact names before decoded names, rechecks document ownership and keeps the target identity through removal. Navigation reveals closed details and hidden-until-found ancestors, scrolls through the page layout and moves focus. Each same-document history entry has a viewport position and restoration mode. Window listeners use the live same-origin callback bridge, including event subclasses and promise methods. Nested document scrolling and multi-document scroll restoration remain incomplete.

### Script URLs and scheduled submissions

A script URL runs in the active target document on its task queue. Non-string results leave the document in place. A string becomes local markup with the existing document URL. Frame targeting checks both documents, origin, sandbox flags and applicable inline script restrictions. This covers a subset of Content Security Policy. Replaced or detached documents discard queued work. A new planned form navigation supersedes the previous one for the same target. A submit callback may change the control type or cancel the request.

### Auxiliary windows and identity

`window.open` parses case-insensitive feature names, integer values, legacy aliases, noopener and noreferrer. The headless viewport represents the requested geometry within bounds. Script can initialize the same-origin blank popup before control returns to the scheduler. Window references that travel through a callback resolve to the original proxy. A discarded iframe keeps the identity of an already readable document. Closing marks the window closed before the final event task. The frame budget remains 32 and limits large bursts of simultaneous popups.

### Navigating documents

When replacing a document, the scheduler notifies its descendants before tearing down any of their realms. The headless policy continues after beforeunload without displaying a confirmation dialog. Pagehide precedes the visibility update and unload. Outgoing postMessage calls enter the destination queue with the ordinary origin checks. The engine does not restore discarded pages from a back-forward cache. Concurrent parent navigation during a child prompt and some remote history traversals remain incomplete.

### XMLHttpRequest and HTTP metadata

XHR resolves query strings in the document’s encoding, uses the original response charset when a MIME override omits one and reschedules active timers against the original send time. A synchronous request dispatches final load and loadend events. The HTTP client reports the server’s HTTP/1 status text and an empty HTTP/2 reason. The web interfaces preserve transferred lengths and content encoding alongside decoded bodies. HTTP/1 keeps the first spelling supplied by an XHR caller for combined fields. The wire integration check exercises these behaviors and mutates active timeouts against a loopback server.

### Stopping loads and reading stream bodies

The window can stop foreground network work and its pending frame navigation. The networking task delivers the stopped request’s completion later. Reopening an XHR supersedes any pending abort. This command does not rewind already parsed markup or cancel background beacons. The private stream adapter uses the ponyfill’s internal read steps and the native transport resolves private records without an inherited prototype. Public readers still return ordinary JavaScript iterator results.

### Baselines, legends and scroll offsets

Taffy supplies each flex item’s actual line. The renderer uses the start or end line and that line’s shared baseline, with independent direction and wrap reversal. Multicolumn baselines are measured in the final column flow. A fieldset’s first eligible legend is measured at fit-content width above its inner layout. Its excess height comes out of a definite content area. Scrolling leaves the legend in place, and CSSOM offsets omit the offset parent’s scroll translation. Full legend border masking, intrinsic minimum sizes and some overflow cases remain incomplete.

### Ordered layout and flex fragmentation

Flex and grid item placement follows stable CSS order. Promoted paint layers inherit the traversal order of their formatting context, including positioned descendants attached elsewhere for layout. DOM order remains intact. A hypothetical position at a column boundary stays in the preceding fragment. A definite horizontal multicolumn flow can fragment each parallel flex line separately. Adjacent lines no longer inherit displacement from a neighboring column. Nested formatting contexts use the general break collector. Automatic balancing and vertical fragmentation still need further work.

### Grid and multicolumn rules

The painter derives rule segments from occupied tracks, spans, writing mode and visible intersections. Column and row breaks use the final track offsets. The gap does not paint across a consumed column boundary. Ordinary dashed, dotted and double borders share the same stroke renderer. A leaf with no ink outside its decoration can use a smaller temporary layer for group opacity and blending. The viewport receives overflow from the first eligible body. A hidden first body prevents a later body from taking over.

### Drag data and file input

CDP pointer sequences start a drag only after movement beyond the press. Intercepted text items pass through the Input domain. A completed drop requires the target to accept dragover. Script-created DataTransfer objects expose a live item list and assignable FileList. DOM.setFileInputFiles uses existing file-input validation and dispatches input and change only after validating the whole selection. A path requires --allow-local-files. Clearing a selection and passing existing JavaScript File objects work without that switch. Selections are limited to regular files, 256 entries and 32 MB total.

### Frame-scoped controller handles

DOM and Runtime operations use the selected frame’s own document. Child handles retain a document lifetime and cannot resolve a different node after navigation. Input coordinates are relative to the containing viewport, and scroll commands reveal the owners up to the main frame. This is an inspector capability. The JS realm still checks whether another window’s data can be read. A blocked script URL leaves the initial blank frame attached.

### Auxiliary targets

The controller exposes the actual live auxiliary frame as a page target, using the opener’s browser context and reporting its own URL, window name and viewport. Early changes made through the initial blank document are copied before the scheduler adopts that page. Navigating the owner keeps the popup alive. Closing the entire owner target currently also retires its auxiliaries. Discovery across simultaneous connections and independent popup device emulation are incomplete.

### Printing, tracing and browser downloads

The CLI’s --outline option and CDP generateDocumentOutline build a bookmark tree from visible headings. Destinations use the selected page list and retain Unicode titles. The trace includes request timings, load notifications and opt-in JPEG snapshots, capped at 16 MiB of encoded images. Accessibility.queryAXTree pairs names and roles with real DOM handles. A controller must select a download destination. By default only generated filenames in an existing private temporary subdirectory are supported. General destinations or suggested names require --allow-local-files. New files never overwrite existing ones. The in-memory transfer limit is 8 MiB. An oversized file is canceled instead of being reported as a complete download.

### Embedded viewport updates

A size change updates the child’s viewport and stylesheet engine before the queued resize event. Capture and normal rendering do not consume that notification. Resize and intersection measurements can use the active document view retained in a parent, preserving the target’s wrapper identity. A standalone blank document has a unique script identity that its initial, unsandboxed descendants can inherit. It is never a storage key. A beforeunload dialog is offered to a closing controller session only with prior activation and an actual page request.

### Controller code coverage and cancellation

Script collection is off by default. In a tracked document, the bytecode compiler supplies function identities and UTF-16 spans. The VM records actual entries and the controller computes per-session deltas. The bounded journal covers classic scripts and named eval sources. It does not provide statement counts or full module coverage. CSS usage samples the active author sheets and checks matching selectors, including media groups, at controller turns. It can miss transient states and complex conditional rules. A pending document GET now responds to controller cancellation without resending the request.

### Controller HTTP authentication

The Fetch domain can pause a challenged top-level document before it is committed. A matching client can decline or provide a single Basic response. The controller does not retain the supplied credentials for another origin or later navigation. The initial implementation covers server challenges on HTTPS and loopback with standard verification enabled. Proxy negotiation, child-frame challenges and repeated sign-in prompts are outside this implementation.

### Dedicated worker inspection

With automatic attachment enabled, a page session observes dedicated workers created by the document and frames. Worker sessions receive execution contexts, query live objects and collect console messages in the worker realm. Worker termination retires handles and cancels pending evaluations. Nested workers may attach to an opted-in parent worker. Workers can run before their debugger attaches. Service and shared worker targets, worker debugger breakpoints and independent network controls remain unavailable. The discovery response and Browser.getVersion identify the engine as Crowser.

### Request interception at the transport boundary

CDP Fetch can pause asynchronous Fetch, XHR, linked CSS, asynchronous scripts, beacons and image loads. Request IDs refer to real pending continuations. Responses resume the original consumer with their status, headers and raw bytes. Valid non-CSS types remain blocked on standards-mode documents. Same-origin missing or malformed types may fall back to CSS when nosniff is absent. The controller can change outgoing data, continue a request through the page client, supply a response or fail it. URL changes for subresources stay within the original origin. Synchronous parser fetches, arbitrary cross-origin rewrites, response-stage interception and independent per-worker routing are incomplete.

### Document source policy and local navigation

The document enforces a subset of [Content Security Policy Level 3](https://www.w3.org/TR/CSP3/). HTTP policies and head metadata constrain scripts, inline handlers, style elements and attributes, string compilation, Fetch, XHR and WebSockets. Enforcing source lists intersect. Report-only response policies queue local violation events without blocking. Selected host and scheme expressions, inline nonces and hashes are supported. The inspector can explicitly override source policy for future loads in its own session. Sandbox and frame restrictions still apply. Full source expression matching, reporting endpoints, every destination, strict dynamic trust propagation, policy inheritance and the complete event interface remain open. Use trusted pages and isolated automation.

Navigation to about:blank replaces the top realm without an HTTP request. The document inherits the requested fragment, clears prior markup and follows the normal session history commit path.

### Service-worker resource delivery

A claimed registration can answer same-origin in-scope iframe GETs and linked CSS, including cross-origin stylesheet requests from a controlled page. Navigations carry a reserved resulting client identifier. Subresources keep the requesting client. Unhandled requests fall back to the page transport. Responses are processed through frame policy and stylesheet loading as appropriate. Registration persistence, full client enumeration, service redirects and cross-document restart are incomplete.

### Debugger worlds and renderer disposal

Named inspector worlds have their own Boa globals and wrappers over the selected frame’s DOM. An attribute mutation is visible to other worlds. JavaScript properties on the node wrapper and changes to built-in prototypes stay local to the world. Input listeners run with their registering wrappers. The controller’s Page.crash and internal debug URL discard the page realm, invalidate pending evaluations and retain a reloadable target. They operate on Crowser’s in-process renderer and leave the controller running. Full world-specific preload timing, bindings and multi-session lifecycle are incomplete.

### Dialogs and independent tabs

The in-process scheduler can temporarily lend an independent tab to a second command loop on the same thread while a dialog holds the first renderer. Navigation, inspection and input on an attached sibling can proceed while the first page’s script remains suspended. This is restricted to independent tabs on the same flattened connection. Nested dialogs, paused routing and multiple concurrent controllers remain limited.

### Scrolled background geometry and generated item order

Local backgrounds follow the [scrollable background area](https://drafts.csswg.org/css-backgrounds-3/#the-background-attachment). Their positioning geometry uses the scrollable extent, including reverse axes. Their paint is clipped at the scrollport. Generated flex and grid boxes take their computed order. A fieldset’s legend may overflow a size-contained box. Maximal block sizes constrain the combined fieldset and legend once.

### Script errors, printing and timed text

Classic script errors carry their script address and VM source position when available. Cross-origin classic script errors without CORS are muted. Window and worker reportError dispatch an error event with the supplied value. The print API dispatches beforeprint and afterprint once the document has loaded, suppressing nested calls and requests during unloading. It does not open an operating system print dialog.

Text tracks scheduled before playback can hold the media readiness transition. WebVTT recovers timing lines from malformed blocks, accepts adjacent timing lines and handles separator whitespace. During [normal playback](https://html.spec.whatwg.org/multipage/media.html#time-marches-on), cues crossed between two samples receive ordered enter and exit events and may pause playback. Seeking skips missed cues. Decoder support and rendering captions over video remain incomplete.

### Passive document serialization

Whole-document HTML reads can serialize a bounded subset of balanced, passive HTML in one pass. Start tags and attributes are parsed and normalized and missing HTML, head and body containers are generated. Unsupported markup, content needing tree repair, page script, actions, selectors or waits use the standard tree builder. The fallback reuses fetched and decoded bytes. Both paths use the normal HTTP policy, cookie state, response envelopes and job deadline. Differential tests compare accepted documents with the full parser. Generated text documents now use the browser’s wrapping hint independently of author style permission.

### Stylesheet access and controller timing

An allowed file document can apply a local CSS resource within its canonical parent folder. The controller still requires explicit local-file permission. File responses expose content type and last modification time. A stylesheet that crossed origins without CORS permission can be displayed but its rules cannot be read or modified. Origin checks include HTTP redirect history. The first non-alternate named set establishes a preferred title, and empty stylesheet titles return null. Full stylesheet-set selection and CORS handling for every redirect are incomplete.

The debugger keeps one serialization callback per realm. It passes command options and the script URL as data and releases the root with the realm. No pending request shares the last evaluated promise. The [CDP timing driver](bench/cdp_latency.mjs) exercises three separate browser processes with a single client.

### Grid sizing and controller isolation

Grid sizing refreshes every dependent contribution before rerunning a track axis. Self-relative alignment projects the child’s writing mode onto each axis. Alphabetic and central line metrics use the [CSS baseline synthesis rules](https://drafts.csswg.org/css-align-3/#baseline-rules) for the cases implemented. The controller stores extra HTTP headers, script execution and display options with their target. Closing a tab removes its settings. The wire suite exercises two tabs in the same browsing context.

### Content visibility and remembered sizes

The layout engine can omit offscreen auto content with a one-viewport pre-render margin. Scroll targets, focus and top-layer descendants can make content relevant. A synchronous geometry query can temporarily lay out a skipped branch. The measured tree is kept separate from painting, hit testing and observers. Hidden descendants cannot receive focus through the usual focus method. A visibility change can deliver a ContentVisibilityAutoStateChangeEvent. During rendering the engine samples [last remembered sizes](https://drafts.csswg.org/css-sizing-4/#last-remembered) in logical axes, using them when content is skipped. Descendant animation suppression, selection relevance, nested scrollports and observer timing are incomplete.

### Single CLI reads

For eligible CLI HTML and metadata reads, the caller can return passive results without creating a separate JS thread. Rich pages reuse the already fetched response on a page stack. File reads, multiple inputs, custom proxies and short deadlines retain the original worker path. Active content still runs in the normal browser. A transport timeout covers the redirect chain.

### Composited masks, shadows and filters

The painter samples already composited pixels within the backdrop root. It mirrors blur edges and composites filtered pixels behind the element’s own content. CSS shape() paths and their winding rule are shared by hit testing and painted clips. Outset and inset box shadows use distinct border and padding silhouettes and a bounded coverage blur. CSS image() accepts a solid fallback color. A local fragment is kept relative to the document even with a separate base URL. For vector resources the paint path uses bounded SVG definitions, disables recursive image retrieval, checks the URL after redirects and applies filters to the existing surface. Animated roots, projections, sliced inline masks and nested filter regions still have differences.

### Anchor positioning and highlights

The layout engine resolves CSS math trees against laid-out anchors and handles their fallbacks before computing used lengths. Position areas include external anchor extents. Sizing uses the effective containing block and the relevant scrollable padding area. The CSSOM exposes CSSPositionTryRule and its editable descriptor block. Cross-tree anchor scoping, some vertical fit-content sizing, animation interpolation and fragmented containing blocks remain partial.

Text runs preserve the DOM owner of a collapsed space across span boundaries. Ranges in one highlight are united before alpha compositing. Highlight decorations use the decorating style and actual glyph metrics including underline thickness and offsets. Selection colors, joined ligatures and overlapping highlights with inherited colors still have differences.

### Cross-origin resources and workers

The HTTP Fetch path checks Cross-Origin-Resource-Policy on no-CORS responses before consuming bytes or following redirects. It compares origins and registrable domains and enforces the HTTPS boundary for same-site policies. Cross-origin classic scripts with a crossorigin setting use the CORS loader. This step does not provide full embedder isolation or complete COEP enforcement. Worker exception metadata uses a bounded weak-reference table, so caught failures do not set a location on the next unrelated exception. ImageData can share a cloned array view with other references in the transferred graph.

### Fetch response handling

HTTP/1 request fields preserve the first authored spelling after combining duplicates. Header iteration and matching remain case-insensitive. Successful GET responses without compression, an explicit length, freshness metadata or a required digest can feed readable streams as their bodies arrive. A framing error can reject the reader after headers. Event streams keep their existing progressive path. For 421, buffered Fetch and XHR requests permit one attempt on a fresh connection using the same transport policy and the remaining deadline. Response, script and linked stylesheet integrity checks select the strongest supported SHA-2 algorithm and reject a mismatch before exposing the resource. Streaming uploads and all forms of preloading and metadata delivery remain incomplete.

### Form controls and selected labels

Control values, validation and selectedness follow live form ownership. Checked radios are grouped by actual owner, root and name. Input cloning preserves live value, checkedness, dirty flags and indeterminate state. State transitions between text, reflected and file controls preserve the distinctions between attributes and edited values. Radio and select owner changes and input constraint state are used for queries and restyling.

Custom selects refresh selectedcontent in post-connection order or after a move or removal at a microtask checkpoint. Selected labels exclude active embedded subtrees before custom element construction. Multiple selection, cross-registry cloning, picker appearance, deeply nested owners and parser adoption remain partial.

### Event dispatch and observer delivery

Each Event wrapper has an own non-configurable isTrusted getter shared by its realm. Focus events retarget both endpoints across shadow boundaries. Browser-dispatched motion events use prefixed listener fallback. Composition and legacy event interfaces support script construction or createEvent where applicable. Creating motion and orientation events does not expose hardware sensors. Physical controllers and gamepad sampling are unavailable.

Observers track SVG descendants through the owning viewport. Geometry is rebuilt after changes to graphic attributes. Intersection calculations include rectangular clipping, projected SVG strokes and simple vector clip bounds. Resize measurements separate physical and logical CSS sizes from zoomed device pixels. Intersection thresholds follow the measured Chrome behavior. Some scroll margins, animated clip transitions, nested-frame visibility and fragmented resize entries still differ.

### Module requests and repeated controller calls

A module preload starts a CORS request under its link policy. A matching module can join the pending load or read the completed response, without evaluating the script on preload. The preloader limits retained records and response bytes. Inline scripts use their base URL without taking an external module’s identity. UTF-8 text modules export strings. Worker startup network and initial parse failures signal the worker object separately from runtime exceptions.

Repeated short inspector expressions can reuse compiled bytecode within their own realm. Declarations and template literals use fresh compilation. Each call evaluates against current state and creates fresh results. JSON output for by-value objects is encoded in a single pass. Outstanding protocol commands check socket input without a second blocking wait.

### Cross-document transitions and scoped element creation

Opted-in same-origin documents exchange a bounded snapshot at navigation. Pages receive pageswap and pagereveal with activation data. A skip, an origin change along the redirect chain or a missing opt-in cancels the visual transition. CSSViewTransitionRule exposes navigation and types. This covers ordinary navigation, with limitations for history restoration, prerender and Navigation API interception.

The HTML and XML parsers honor explicit null custom element registries. Descendants, subsequent moves and cloning preserve associations. Import selects a destination registry. Template reflection and same-origin access use the relevant realm. Initial about:blank frame timing and upgrade reactions in scoped registries remain incomplete.

### Color conversion, image data and text line breaking

ImageData preserves the color space, typed view and pixel format through copying, worker messages and bitmap transfers. Canvas supports sRGB, Display P3 and their linear forms. Half-float CPU surfaces preserve extended values for pixel edits, unscaled copies, solid paths, common gradients and simple compositing. More complex filters, transformed image sampling and layers can still resolve to the 8-bit surface. Display and file export use sRGB. This does not implement HDR output or extended tone mapping. Drawing a focus indicator respects the focused fallback descendant and preserves the current path and drawing state.

CSS line-break selects ICU strictness using the paragraph language. The shaping cache distinguishes inherited Japanese and Chinese tailoring. Inline changes within a single paragraph may still use its parent’s rule. Controller scalar completions bypass the JavaScript result mapper after evaluation, preserving object inspection, exception handling and the microtask checkpoint.

### Rendered text, element state and frame documents

The rendered-text getter reads computed display, visibility, text transformation and whitespace from a single layout. It separates explicit newlines from block boundaries. Replacing outer text joins adjacent text only at the insertion boundaries. Some generated text, bidi isolation and language-specific case mapping remain incomplete.

Absent a language attribute, a single Content-Language value can supply a default. HTML translation mode inherits through parent elements, including foreign content. MathML elements have realm-local prototypes and share the style, dataset and focus implementations. This does not include full mathematical typesetting. Synthetic click recursion is suppressed per activated element.

After checking the active frame and origin, reads of a child document and queries by ID or selector incorporate light DOM changes from that child's journal. Mapped nodes keep their identity while attached. Imported scripts stay inert. This is a one-way view. Changes through a retained reference alone can remain stale until the next query. Editing the parent's copy does not generally edit the child realm. Shadow trees, nested template edits and navigation during script execution have separate limitations.

### MCP over HTTP in 0.3.0

The server prints the complete MCP endpoint. Streamable HTTP validates media types, protocol metadata and encoded tool names. Legacy session requests with progress tokens receive a chunked event stream. Each response has its own disconnect flag, which the wait operation polls. A closed peer cannot send a delayed result to the next session. Operations that cannot yield are still limited by their normal browser execution budget.

### JavaScript application workloads and class initializers

The comparative application runner uses the same browser commands, selectors and expected text on all three engines. An Angular bundle exposed reentry into a class constructor object through a field initializer. The engine keeps the field definitions alive separately while calling JavaScript so class properties can be modified during construction. Nested construction, private fields and exception propagation have regression coverage.

### Shaping and JavaScript hot paths

Text runs can survive a computed style change when the characters, DOM brushes, shaping properties, break policy and directions agree. The new style still forces fresh geometry. Native arrays can deliver values to internal iterator consumers without allocating a result object until one escapes. The current realm’s original next function must match. Sparse inputs still invoke getters. DOM proxies can read indexed keys without a string round trip while retaining the normal descriptor and origin checks.

JSON object templates are local to a single parse and bounded by record count and width. Numeric or duplicate keys retain normal property definition semantics. Property inline caches check live identity, guard against prototype edits and revalidate accessors that run code before a cache entry is stored.

### Array sorting and callbacks

Dense arrays can be read as ordinary own values. The engine checks storage again after comparator calls before using a bulk writeback. A sparse array, accessor or proxy follows property semantics. Stable merging reorders indices in one reusable workspace. The final permutation moves each JavaScript value without repeatedly cloning the entire list. Array callbacks keep the usual argument order and receiver.

### Framework performance baseline

The framework harness compares the production releases in the pinned dependency tree using CDP and a fixed local origin. It verifies 1,000 keyed items through updating, moving, filtering and restoring rows. [Stable results](bench/js/0.3.0/FRAMEWORKS.md) record the complete first pass. Profiling uses a different binary with frame pointers and a separate path, so profiling overhead never enters the ranked table.

### Property enumeration

The iterator record holds private state over the current receiver. Suspending a generator keeps that state alive. Enumeration reads the current descriptor before yielding a key, including inherited keys behind proxies. Enumerable indices are ordered by the property map. The ordinary shape path skips a terminal prototype only if it has no enumerable string or indexed properties. Breaking out of the loop does not call a page-defined iterator return method.

### Call arguments, wrapper identity and dispatch

A function with simple local parameters loads their values straight into the target registers. Computed property access still captures its base before a key can reassign it. Native arguments stay independent of the VM stack during callbacks, and nested calls restore the previous active native function.

Each platform wrapper uses a Rust weak GC handle. Upgrading a handle keeps its target through the current job. Pinned objects continue to have strong handles. The JS WeakRef built-in and the realm bridge keep their original protocols.

Dispatch takes a snapshot of slot boundaries, closed ranges and the adjusted endpoints before callbacks. Slotted nodes stay visible to outside listeners, while a closed tree’s internals remain private. The invocation target’s original tree controls the legacy event slot even if an earlier listener moves the node.

### Script callbacks and text replacement

The VM lowers small synchronous callbacks only if every instruction is on a restricted list and all branches go forward. It checks the ordinary stack and time budgets, and declines tracing or coverage. A nonnumeric arithmetic operand, accessor or property cache miss hands control back to the VM before any page-visible change. Fixed-name record literals evaluate values in source order and use a template only for distinct nonindexed string keys. Methods, accessors, spreads, computed keys and prototype changes keep their original behavior.

The property cache verifies every ordinary prototype up to the owner, checking both the weak shape identity and in-place changes before reading the current slot. Same-width descriptor changes invalidate unique shapes. Live lists still consult the current DOM. User-defined length getters take priority over native reads.

A single text run can move to a replacement element only if the contents, text styles, break rules and brush ownership match. Glyph and decoration brushes are rebound to current nodes. Geometry is recalculated. Duplicate labels, annotations, initial letters and multiple text owners take the original path. A screenshot test checks the replacement against a fresh document.

### Suspended frame parsing

The scheduler returns to the parent during a blocking download. A resumed script keeps the fetched or inline source, URL, insertion point and original owner. It executes only after checking that the owner is still current. An early document view uses the same sandbox and origin decision as a completed frame. The view retains document identity and reads the active child’s readiness. Initial documents, detached views and written documents keep independent state.

Network waits advance virtual clocks by actual elapsed time. Frame turns let a parent respond to a child without waiting for all of that child’s pending requests. [The loopback regression](tests/parser_frames.py) gates the CSS response on a message from the parent, including a timer that fires during the blocked parse. Whole HTTP document responses are still buffered before HTML tokenization. These script checks do not establish arbitrary incremental HTML streaming.

### Numeric comparison, lines, style and viewport capture

For an array sort with a small, verified arithmetic callback, the VM can project all the required ordinary own numeric data fields once. A getter, proxy, missing entry, unexpected type or unsupported control flow cancels the projection before any JS-visible change. Extra storage is bounded. Original comparison order, stable ties, holes, typed-array rules, interrupted execution and mutation-aware writeback still apply.

A known content width skips intrinsic width measurement. Line positions require matching line width, indentation, alignment and matching shaped runs. Float interference, edge reservations, annotations, trimming and moved column fragments invalidate the line data. Line reuse does not imply box reuse. Eligible live viewport captures use the current layout. Separate resource loading, size overrides, clipping, transparency and print requests retain the capture pipeline. [Pixel comparisons](bench/js/viewport-check.mjs) exercise both paths.

CSSOM and Stylo keep separate bounded declaration caches. The former verifies the live attribute before every edit and releases its borrow before notifications. The latter uses the document’s own shared lock and URL context and clears on a quirks-mode change. The DOM journal still holds at most 4,096 changes and keeps half of those entries when it rolls over.

### Browser setup code, generated text and canvas backgrounds

Crowser registers the exact static bootstrap and DevTools formatter sources. The compilation template uses a detached empty global scope and is never executed. Each use copies the scope graph and relocates binding IDs, allocates new code blocks and clears property, record and loop state. Runtime values, prototypes, closures, module maps and script environments remain per realm. Other source, tagged templates, global lexical bindings and different optimization modes take the ordinary parser path.

Generated glyphs retain their pseudo-element style through Parley, independently of the owner used for hit testing. Table parts participate in anonymous table layout. The block's explicit line height contributes to lines containing atomic boxes, even without text. Fractional line offsets reach painting before the final device-pixel rounding. Root margins affect document placement without shifting viewport-positioned boxes. A propagated background can paint over the whole output using the root box for positioning. A fixed background uses viewport coordinates while retaining its element clip.

### Reusing text, CSS boxes and JavaScript assignments

A plain block with a single text child can keep its neighbors when that text is replaced. Validate the whole DOM change list and the computed styles first. Remove old inline ownerships together before assigning the new ones, so moving text between parents cannot drop a live range. Recreate the changed contexts, clear geometry on all ancestor paths, fingerprint and run the regular layout and placement steps. For style changes, compare the generated longhands. Only background color and physical size limits qualify. Container queries, generated content, transformed branches and fragmented trees use fresh construction.

The interpreter retains a weak shape transition for an ordinary receiver only when every prototype up to null permits a missing name to be added. Revalidate both the shape and in-place revisions on each addition. Accessors, proxies, super writes and non-extensible receivers keep the ordinary algorithm. The iterator helpers distinguish unstarted cancellation, execution, suspension and completion. On cancellation before the first yield, mark the helper completed before calling the underlying return method. After a yield the same callback observes a running helper.

### Consuming stack operands, joint iteration and encoding selection

The two bytecode transfers consume only temporary registers the compiler is done with. A receiver and method move to adjacent stack entries before any arguments run. Locals and cached bindings still use copying reads. Iterator.zip and Iterator.zipKeyed acquire their inputs eagerly. Rows pull open sources from left to right. Strict exhaustion checks observe done without reading the remaining values. On early return or error, close the open inputs in reverse acquisition order, preserving an earlier exception.

The document byte scanner considers only the first 1,024 bytes, skips comments and unrelated quoted attributes, and requires the content-type pragma for a content attribute. It keeps the first occurrence of an attribute, skips an invalid declaration, and preserves BOM and transport precedence. The same crate handles top-level and frame documents. Full encoding inheritance remains open.

### Event handling, collections and focus

The listener list holds a single shared slot per active handler. Changing a callback or attribute updates the slot in place, null deactivates it and a subsequent assignment can register at the end. The first getter or callback parses an inline body in its element, document and applicable form scopes. Invalid source preserves the listener position. Content attributes in documents without browsing contexts do not run. The host-created document.all alone carries the legacy HTMLDDA marker. Named lookups return a fresh live collection on multiple matches. The selector cache keeps only node IDs for short static selectors without escapes or pseudo-classes, within one document mutation version, quirks mode and root. Reads always create new static lists.

The autofocus queue records connection order and tests for eligibility just before frame callbacks. A child must have an accessible parent with no conflicting focus. An embedding element removed through a child view is removed on the next parent turn only after checking both active document generations, the frame identity and origin access again. Cross-window focus ordering and synchronized peer documents are still partial. When a pending navigation replaces the first child document, network polling can yield without reporting the obsolete load. Native submissions choose the encoding before formdata. Multipart names and text are encoded separately from file bytes, and literal text responses use the same escaping inside frames as at the top level.

### Style slots on pages with frequent DOM replacement

A small generational index maps a live DOM ID to a packed style record. Removal swaps in the last record and updates that one mapping. When the change journal no longer reaches the previous calculation, discard records that left the document before refreshing the survivors. A subsequent reinsertion rebuilds the slot from the current attributes and state. DOM wrappers continue to refer to their original nodes. The replacement study samples process memory across the same 48 lists, including the separate DOM and JavaScript allocations.

### Method calls, property transitions, and shifted text

The named-call operations save a live receiver before reading a getter and read a simple local argument afterwards. Computed, private, optional and super access retain their normal paths. The shared property table now supplies the live key order and descriptor bits after an earlier slot is removed or changes width. Legacy caller reflection is limited to eligible non-strict functions in the same realm, with no access across host call boundaries. Directly invoking the prototype's original restricted getter still throws. The browser compiles the array implementation and Promise continuation without enabling unrelated experimental features.

Raised and lowered text runs extend a line only beyond existing space, preserving the original selection and inline offsets. Subsequent lines inherit the total change. In-place text and size edits defer subtree fingerprinting until a future structural rebuild needs it. A pending document notification gets an embedding turn before due refresh timers. The original navigation, refresh, frame and upload probes stay independent of the WPT runner.

### IndexedDB and replacement layout

The in-memory catalog holds committed structured data per top-level origin and document origin. Related frames and workers share the same catalog when permitted. Standalone HTML uses a private catalog. Opaque worker and sandbox origins cannot open it. Catalog entries do not select a filesystem path and are discarded with the browsing context. Connection requests wait in arrival order. Transactions reserve a place on creation. Readers can progress together, including alongside a writer changing other object stores. Writers publish serially to preserve all committed changes. Each transaction reads its initial snapshot. A commit replaces the schema and sorted key directory within a 64 MiB partition budget. Unchanged values share immutable packets and decode on demand. Storage does not survive browser shutdown.

Realm-local wrappers handle store and index metadata, key ranges, unique and multi-entry indexes, ordered reads and cursor continuation. Key comparisons use a Rust ordering for numbers, dates, UTF-16 strings, bytes and nested arrays. A cursor reuses its ordered view until a write changes the transaction image. Request events use the normal capture, target and bubble phases with a transaction and connection as ancestors. Thrown listeners and canceled errors take separate default actions. Transaction activity spans the microtask checkpoint. Geometry and file-list values cross the structured message boundary as data with their types preserved.

Layout indexes box ownership and inline style by small pages of generational DOM keys. A detached list no longer determines the capacity of every subsequent box index. The owner table releases empty pages after text replacement. When rebuilding common lists, reserve at most 4,096 boxes based on the previous live tree and continue growing normally if needed.

### Conditional branches, event paths and parent baselines

Only conditions whose values cannot escape compile to a series of short-circuit branches with a shared exit. Other expressions retain the selected operand. Direct argument reads apply to pairs of simple parameters, including missing arguments. Captured variables can go straight onto the stack after the existing environment, deletion and initialization checks. An immutable shared shape has a thread-local non-reused number. A cached data field reads the current value by its slot. A zero stamp, dynamic scope, accessor, inherited property, changed shape or sparse element uses the general checks.

Each dispatch takes the page’s spare route and target vectors before invoking script. Nested events build their own routes. The page keeps only small buffers after dispatch. The first capturing listener enables the full capture walk for subsequent events. Inline text aligns to its immediate parent’s font metrics before the line grows to accommodate shifts. Measurement and paint use the same adjustments, independently of the final line height.

### Localized text reflow, database reads and corner geometry

The last uninterrupted line measurement retains its parent constraints. Replacing a plain text leaf reshapes and measures it under those constraints. Reuse requires identical layout output, including overflow, both baselines and collapse information, and no separate intrinsic size measurements. Any difference clears the affected paths and invokes normal layout. Connected subtrees dispatch metadata hooks only for actual meta elements. Mutation observers and custom attribute reactions still see data and class updates.

The database dispatcher drains author promise reactions after a request listener. The initiating transaction stays active through all listeners while transactions created during a callback can deactivate. A method obtained from a child frame can operate on a genuine local store or index. The operation identity comes from the original private table. User callbacks and prototype lookups still require the original active same-origin document. Internal message queues have their own array prototype so inherited page setters cannot observe packet assembly.

The painter evaluates [CSS Borders 4 contours](https://drafts.csswg.org/css-borders-4/#corner-shape-rendering) in a common local coordinate system, rotating the result into each physical corner. Insets adjust the curve normals. Clipping intersects the segments with each target edge. The border ring, background mask, box shadow and geometry-box clip share this calculation. Curves use bounded sampling. Nonuniform colored borders, overlapping concave radii, hit testing and exact antialiasing can still differ from Chrome.

### Geometry, immediate calls and text layout

Rect lists retain lazily created entries until the list is released. The same item and indexed read share an object. The geometry copy operations use stored numbers and preserve non-finite values without consulting expando getters. The affine inverse uses the cross products of the linear columns. Projective matrices and extreme determinants retain pivoted elimination. Browser constructor initializers opt in to materialization by descriptor inspection. Script-defined accessors retain their original behavior.

A small direct JavaScript call can use the same checked program as a callback. The interpreter keeps the argument stack intact on a miss and retains the deadline and frame-limit checks. Register pairs expand into two argument steps, while branch offsets still refer to the original instruction boundaries. The guarded program accepts a limited set of branches, arithmetic and plain-field reads. Calls into user code, conversions, proxies and accessors require ordinary evaluation.

For simple HTML fragments, a bounded recognizer verifies grouping elements, matching end tags and quoted basic attributes before creating the first node. Entities, custom elements, namespaces, malformed input and special parsing contexts go through html5ever. Shaped contexts now share a single backing vector with exact collision checks. A plain block tree with no independently laid out descendants can compare its root directly. Absolute boxes keep explicit stretch constraints on both axes, including when surrounding text moves the box into an inline formatting context.

### List iteration, register transfers and detached objects

Array iteration can fetch a cached list entry together with the current length when the native collection still has its own original IDL getter and the item already has a wrapper. A change to live membership, the prototype or a descriptor returns control to normal JavaScript lookup. Borrowed methods on user proxies run their traps. Key iteration continues to use length alone.

The synchronous interpreter can handle adjacent register moves and common returns without dispatching through the opcode table each time. Each step checks the next opcode and the current deadline. Trace and budgeted execution keep their own instruction boundaries. For a discarded assignment to an initialized mutable local, a simple expression can place its result there if only the final operation writes the destination. A throwing property read or numeric conversion leaves the binding unchanged. A weak reference to a local symbol holds a weak pointer to its original allocation. Successful reads retain it through the current job. Intrinsic symbols keep their identity and registry entries remain ineligible.

An attribute has an owner document and a live value separate from the tree arena. The inherited Node methods for comparison, cloning and namespace resolution use that state. Cloning snapshots the current value and importing also changes the owner document. When a frame passes a database request to another same-origin frame, the two views can share one native readiness bit. After removal, reading the bit calls no code in the discarded realm. Other reads retain the normal frame and generation checks.

Borders and shadows resolve radii against the border box once. A narrower inset clips an oversized curve. Adjacent curves that intersect are trimmed to their common point before filling. An animation sampling an endpoint or two identical corner shapes preserves the original coefficient. This avoids changing rasterizers when the logarithmic inverse would turn one into 0.99999994.

### Plain text replacement, DOM mutation order and VM setters

Replacement of plain text can take the previous text and operation buffers together when both computed styles still agree, the text matches exactly, and all paint owners can be rebound. Ambiguous text, pseudo-elements, emphasis, ruby, transformed text and complex whitespace retain the general path. The layout log distinguishes complete record reuse from reuse of measured glyphs. The secondary index uses integer hashes to find candidates, followed by content and owner checks.

The DOM moves the old child out before inserting fresh text, keeps the original node and emits a single replacement record. Normalization now queues the old character data before removing each nonempty adjacent text. Observer callbacks within a checkpoint use creation order. An existing replacement node leaves its original position with its old neighbors intact, even for self-replacement. XML exposes namespace declarations from the tokenizer before the tree builder consumes them. CDATA and namespace resolution continue to use the same tree builder.

Each Web IDL dictionary member is looked up independently. Plain data fields and confirmed absences can skip descriptor dispatch, while accessors and proxies still use the receiver and the observable property order. Host cleanup checks weak handles for collection without temporarily rooting each survivor. Cached inherited setters validate all intermediate prototypes and retrieve the current setter from its owner on each write. The call executes after releasing every borrow.

### Imported stylesheets, fragment events and indexed values

The loader follows leading import rules using the page’s stylesheet network path, including its policy checks, service worker path and local file restrictions. It resolves children against the final response URL, detects cycles along the current branch and visits descendants before their owner. Resource limits currently bound a load to 128 requests, 16 MiB of imported response bodies and 16 levels. Separate sheet entries preserve cascade ordering, conditions and scope roots. The parser can advance pending stylesheet deliveries during a blocking wait. Other page tasks remain queued normally.

CSSImportRule exposes the child and its media list. The CSSOM parser records the prelude and the asynchronous load supplies the child rules. Non-origin-clean responses can contribute to layout without exposing their rule text. Separate occurrences of an imported URL have independent sheet objects. An edit to a loaded child declaration affects the next cascade, and removing an import detaches its child. Page rules expose a live selector and declaration block. Deep changes to an import graph through CSSOM insertion, anonymous layer grouping and media changes in nested scopes still need broader comparison.

A fragment navigation can dispatch popstate synchronously, with a later hashchange for a changed fragment. Reassigning an equivalent serialized hash does nothing. Absolutely positioned form controls can stretch to the opposite insets, while images and canvas keep their natural-size rules.

The JavaScript interpreter can use the typed array’s existing indexed storage operations directly when the key is a nonnegative integer and the write value is an int32. Narrow integer conversions wrap, except for the clamped view. Bounds, byte offsets and detached buffers use the same validation as a generic property operation. Conversion hooks and BigInt still follow the ordinary path. Small discarded arithmetic assignments can use persistent registers when both operands are already local or literal.

### Repeated DOM reads, handler attributes and style edits

A runtime can keep one small primitive attribute value and a text value per node. Check the DOM version before lookup and after the original getter. Object-valued names still go through normal Web IDL conversion. Cache entries are limited to 4,096 nodes, 64 code units per name and 256 per returned string. The document property path checks the live name index before consulting a built-in getter directly. Only the engine’s own live proxy can use this path. A page-created proxy keeps its normal traps.

Repeated changes to neighboring text boxes share style compatibility checks while the original computed styles stay alive. A style change still invalidates the ancestor chain. CSSOM stores up to 16 short single-declaration parses per page and applies priority and order to each destination independently. Stylo’s update operation preserves unrelated declarations, respects intervening logical properties, replaces important values and avoids spurious mutations. The cache holds neither elements nor declarations from the destination.

Literal bit operations and mask branches use immediate operands in bytecode. Numeric conversions, mixed BigInt errors and object coercions still use the existing operations. Only tests that discard the numeric result can use the branch. Profiling the interpreter separately from DOM and painting motivated these changes.

Content handler discovery now distinguishes element, SVG timing and window attributes from arbitrary names. Listeners still see custom events even when there is no associated content attribute. Form events preserve the submitted button or FormData and inherited flags. The form and a retained event have separate ownership of the entry list. Contextual fragment scripts can run once when connected. Normal script policy checks still apply. History traversals supersede an in-progress navigation before firing popstate.

### Large JavaScript results

The command bridge receives JSON as the settled string produced by the original page intrinsics. Returning that text through the console renderer truncated it at 20,000 characters. The engine now hands the string to the command’s JSON parser intact. Interactive console values and exception messages keep their display formatting. Promise scheduling, navigation and limits are unchanged. The portable CLI check exercises repeated full lists, both compact and full layouts, retained event listeners, queries, numeric operations and per-pixel frames.

### CSS values after the dev.16 preview

A CSSOM edit can have the same resolved value as its predecessor but a different specified string. When Stylo reports equality, compare serialized values before dropping an edit. For a changed serialization, retain the destination order and priorities while replacing the corresponding declarations. HTML slot defaults use a namespace selector. A pending external import can have a live media list before the child sheet is exposed. The usual origin checks still gate CSS rule access. Table cells requesting first-baseline alignment participate in the row’s baseline group before extra cell height is distributed.

### DOM representation and wrapper cache lifetime

The document holds URL metadata for every document but not every node. Boxed document data keeps the largest variant out of the arena’s ordinary slots. A customized built-in element’s is value uses a boxed string slice. The first dynamically created attribute reserves space for two entries.

Every wrapper keeps its native node ID. After a batch of at least 2,048 wrappers, a task checkpoint can discard the wrapper of a detached ordinary HTML element, text or comment only if it still has the realm’s canonical prototype, is extensible and has no properties, private fields, custom element state, cached SameObject or other counted handle. The underlying DOM node stays available to static lists, event targets and ranges. The threshold increases for larger live sets. The optional render diagnostic reports wrapper and arena counts.

The pinned Boa GC already caps both counters at 31 bits. The previously unused high bit of the strong count records whether the allocation has ever been an ephemeron key. The reference count used by the collector masks that bit. A cyclic weak handle is marked at initialization as well. An object observed by a WeakRef, a weak collection or a finalization registry therefore cannot be discarded through this cache. This is conservative and can retain wrappers after the observer is gone. The cache predicate never authorizes direct memory reclamation.

### JavaScript lookup storage and identity in 0.3.2-dev.2

Named lookups allocate inline cache storage on demand. A missing property can be reused only while every ordinary prototype still matches the guarded chain. Literal switch tables preserve the first matching index and ordinary fallthrough. String repetition charges the logical loop budget before doubling the output. The SVG path limits serialization for filters, and preserves definitions for zero-size elements. WebDriver Classic and BiDi announce Crowser and the package version. Earlier builds used Chrome compatibility values for these two handshakes.

### DOM wrapper lifetime and memory

A DOM node can remain accessible from native lists after its wrapper is no longer needed by JavaScript. The runtime considers only unshared ordinary wrappers that retain their original prototype and have no observable changes or weak handles. It removes eligible detached wrappers from the identity cache in batches. The node arena remains live. Document data occupies a separate allocation so small nodes no longer reserve space for document fields. See [the three-process runs](bench/js/0.3.2-dev.1/MEMORY.md) for measured effects and [the direct timing pairs](bench/js/0.3.2-dev.1/PAIRED-INTERACTIONS.md) for the JSON regression.

### Explicit resource management and WebDriver

The Rust VM supplies DisposableStack, AsyncDisposableStack, SuppressedError and the iterator disposal methods. Each entry stores the method selected at registration time. Disposal releases the mutable borrow before calling user code and retains the exception chain. Async disposal uses promise reactions and ignores the return value of a synchronous fallback. The new built-ins are separate from parser support for using declarations.

The external wptrunner product starts Crowser’s WebDriver process and dispatches upstream executors. The HTTP handshake validates every candidate in firstMatch before selecting the first compatible entry. The returned browser name and version identify Crowser. The WebDriver endpoint sends the protocol’s specified response headers. Other endpoints retain their existing headers. Closing a window no longer implicitly selects another window. References include a tab and a frame. The browser still handles JavaScript dialogs without pausing the interpreter. Navigation and script work remain bounded by the host’s execution limits.

### Process tree and JavaScript checks

The separate process tree runner uses each process’s Linux start time and parent to verify membership. It sums PSS over the browser and its descendants at each verification point. It reports summed RSS separately because shared mappings can be counted more than once. An observed peak describes those samples. Single-process high-water marks are comparable within the Crowser series only.

In the cross-window registry, private indices refer to weak imports and leases. Lookups still confirm the original live object before returning it. A navigation changes the active realm. Cross-window calls continue to validate access and the document epoch. Bytecode stores small register and cache indices compactly. Branch targets, table lengths and jump table selectors retain fixed widths so later patches cannot move instructions.

### Detached DOM attribute storage

When an element leaves the mounted tree, the arena may share its attribute data with equivalent detached nodes. A matching fingerprint triggers an equality check. Externally visible changes copy shared data before mutation. The lookup table holds weak references with a fixed capacity, so it cannot keep dead attributes alive. Native node identities and attribute order stay independent.

### Locale-aware formatting

The JavaScript engine uses ICU4X to format relative time, durations, currency and a subset of units. Date and time values use native Temporal fields when available. Formatting preserves signed zero and handles valid subsecond fields larger than a 64-bit integer. The supported-value catalogs come from pinned CLDR archives and can be regenerated with `packaging/intl_data.py`. Number ranges, some units, notation, precision and locale data coverage remain incomplete.

### Promise and binary view semantics

Promise.allKeyed and Promise.allSettledKeyed preserve enumerable own keys, including symbols, in a null-prototype result. Promise.try runs the callback before allocating a capability, and lets a promise with the same constructor retain identity. Error.isError checks the native brand. Atomics.pause issues one processor hint. DataView reports zero length and offset while detached or out of bounds. Reads and writes continue to reject invalid access.

### Immutable ArrayBuffers

A single backing-store flag controls transfer, slicing and writes through typed arrays, DataView, Atomics and host accessors. The engine checks descriptors before conversion and retains read access for immutable views. The typed-array fast path falls back to ordinary assignment for immutable data, preserving the strict-mode exception. List transfers are validated before any buffer is detached. The immutable buffer proposal remains under development.

### Native byte conversions

The Uint8Array methods accept standard and URL-safe Base64, three final chunk policies and hexadecimal input. Destination methods use the target view bounds, commit complete chunks directly to ordinary or shared storage, and report both consumed and written lengths. Option access can resize or detach a target, so native bounds are checked after reading the options. A fixed ArrayBuffer fails the resize brand check before the length is converted.

### Focused Test262 comparisons

`tests/wpt/dashboard_js_checks.py` compares literal URL prefixes to complete unfiltered Test262 runs. It rejects partial runs, duplicate or overlapping inputs, a different binary or reporter and any mismatch in the pinned source or inventory. Development results are retained alongside the original statuses. The full suite is always scored on a single executable.

### WebAssembly resources and shared decoding

Memory growth retains the old fixed-size shared views over the same atomic bytes and detaches earlier ordinary fixed views. Resizable views retain their identity, with page-aligned growth and the same 32 MiB resource limit used for interpreter stores. Shared byte conversion for TextDecoder reads the view’s range. Ordinary BufferSource conversions also avoid copying the full backing allocation for a subarray. The interpreter supports SIMD and memory64 validation. Memory and table imports, non-function exports and general WebAssembly GC remain incomplete.

### WebAssembly call boundaries

Numeric function imports suspend the interpreter and invoke the JavaScript callable without holding a store borrow. A reentrant call can use the same instance. Resuming restores the remaining fuel budget. Numeric exports include live globals and the caller can supply immutable numeric globals. Unused nullable reference signatures can be represented as opaque references after the original binary validates and analysis rules out calls, exports, references and indirect uses of those imports. Import names, order and callability checks remain observable. Rewriting a signature used by guest code is unsupported. General GC instructions, imports during the start function, mutable global imports and table imports remain open.

### Linked WebAssembly memory

Crowser exchanges bytes between a page-visible ArrayBuffer and the interpreter store when entering the module and when control returns, including calls back into JavaScript. Growth updates the exposed buffer. A re-export keeps the imported memory object. Cross-module calls pass numeric values directly to preserve payload bits and check the function signature before linking. This path still copies visible memory between the two representations. The 64 MiB per-memory cap applies to the Wasmi store and exposed buffers, superseding the earlier 32 MiB limit. Unshared buffers allocate the requested pages. Shared buffers reserve up to their bounded maximum. The interpreter does not yet link shared memories, tables or mutable global imports.

### Locale preferences

The native Intl.Locale methods expose calendars, collations, hour cycles, numbering systems, regional time zones, text direction and week information. Calendar aliases and valid first-day overrides are normalized while preserving the option access order. The record stores longer primary languages separately from ICU’s narrow language field. Direct string representations and canonical locale lists preserve the complete tag. Service-specific ICU data lookups still use the undetermined-language fallback for an unregistered extended language. CLDR table generation checks the three archive digests and compares the local license files.

### Localized label data

Intl.DisplayNames uses ICU to label scripts, languages and territories. A separate compiled CLDR table supplies localized currency, calendar and date-field labels for 766 locale identifiers. Each formatter decodes only its own category and locale, with identical data blocks shared on disk and a bounded weak cache for live maps. The 670,312-byte payload embeds in the executable. Regeneration validates the three archive digests and CLDR licenses. The currency list includes historical names exposed by the same source.

### Compression streams

The stream classes use a separate native codec per TransformStream. Crowser snapshots input before invoking page callbacks. The decoder can deliver valid bytes before signaling an error, and both sides surface out-of-range output as a stream error. A single transform can produce up to 64 MiB of output. Brotli accepts RFC 7932 window sizes. The large-window extension is excluded. Inputs may be ordinary ArrayBuffers or views. Text decoding handles detached buffers as empty chunks.

### Number formatting and legacy receivers

Locale patterns supply nonfinite labels, exponent separators, percent positions and range punctuation. The native renderer handles engineering and scientific exponents, numeric range parts, custom currency precision and decimal carry. A constructor called as an ordinary function can observe its actual receiver without relying on the outer frame. The receiver is restored after reentrant calls. Unit coverage, alternate numbering systems, and some compact and range formatting combinations still need work.

### Navigation events and realm identity

The native history and Location paths consult the active document’s Navigation API before mutating the joint history cursor. The page tracks entry identities separately from History state, clones navigation state on read and issues commit and finish promises. The renderer dispatches navigation, entry change, disposal and error events through its event loop. JS interception supports precommit, redirect, cancellation and same-document traversal. Cross-document continuity, frame teardown, form navigation and focus handling are partial. The same-origin bridge resolves the prototype in a checked peer context and maps standard prototypes to the receiving document’s frame view. Epoch and origin checks apply before and after the lookup.

### Task scheduling and shared lock queues

`TaskController` changes the priority of queued tasks and linked signals. The per-realm scheduler separates continuations from ordinary callbacks at each priority. Host timers and microtask checkpoints drive progress. Context propagation after arbitrary asynchronous hops remains incomplete. Web Locks uses a native queue attached to the storage area for the selected partition. Only native requests and weak owner references are shared across realms. Grants run in the requesting event loop. Owners release after promise settlement, failure, abort, or displacement. The queue uses the browser’s existing storage sharing boundary. It does not coordinate separate browser processes.

### Window idle work and document cookie events

A per-document idle queue runs callbacks behind ordinary tasks and rendering, or with no budget when a timeout expires. Remaining time is bounded by animation frames, scheduled timers and a 50 ms maximum. The secure window exposes a lazy Cookie Store API. Cookie reads and writes use the document’s ordinary script-visible cookie path. The network store ignores script attempts to overwrite or expire a protected HttpOnly value. Change notifications compare script-visible snapshots in this document, so separate network responses, changes of cookie attributes alone and cross-document events still need work. Partitioned mutations currently reject with `NotSupportedError`.

### Document encodings and insecure subresource policy

BOM, transport charset and the metadata prescan retain priority. The loader keeps its UTF-8 behavior for unlabeled valid UTF-8 and uses a bounded sample and chardetng for legacy content with enough non-ASCII bytes. ISO-2022-JP autodetection stays disabled. A request from a protected document checks embedding ancestors and its destination. Eligible image, audio and video URLs upgrade before origin and cache checks. Script, Fetch, WebSocket, frame and redirection paths reject mixed network requests. Local loopback URLs keep their trusted status. Top-level navigations are separate from embedded document checks.

### Trusted Types and code compilation

The host keeps typed HTML, script and script URL contents and registered callbacks in native realm objects. Policy names, duplicates and default-policy fallback use the document’s directives. The DOM bindings consult those checks before supported HTML and script mutations, string-based timers and worker creation. Worker entry responses supply their own policy headers. Local worker scripts inherit policy text. The evaluator recognizes script values and checks unapproved dynamic source before the usual CSP gate. Page-script and inspector evaluation have distinct entry points. Cross-realm adoption, full policy reporting and several string sinks still need coverage. The current implementation is incomplete.

### Date range formatting

`Intl.DateTimeFormat` uses the browser's ICU formatter for each endpoint. For ranges it matches the fields and largest difference to CLDR Gregorian interval patterns. Shared fields and endpoint-specific fields stay distinct in `formatRangeToParts`. An unrecognized pattern falls back to both complete dates with the locale separator. The per-thread cache keeps one locale block. Run `python3 -B packaging/date_ranges.py CLDR_DIRECTORY --check` with the same pinned dates archive as the display names table.

The VM reads the native slots of Temporal objects. Plain values are formatted as wall time, while dates and instants use the selected time zone. Temporal calendar compatibility and overlapping component checks run before formatting. Absolute day numbers preserve values beyond the convenience constructor's year limits. Unsupported ICU field combinations, some calendar preferences and fractional-second patterns remain gaps.

### Interpreter dispatch and property sites

The normal execution loop calls synchronous handlers directly. Chained named reads decode each operand again from the current frame, so exceptions and nested getters return control before the next lookup. Every step checks the existing instruction budget, and traced and fuzz-limited modes use the original dispatch path. When a named site has seen more layouts than its weak cache can hold, it can still remember two immutable own data layouts. No additional receiver, property value or GC handle is retained. Prototype and accessor paths keep their existing checks.

### Editing commands and query state

The editor looks up the selection’s actual editing host, reads computed styles over the selected text runs and retains typing overrides at the originating caret. Its document-specific mode flags and paragraph separator are independent of the styles of other documents. Inline formatting splits affected runs and restores the selection. List, block, indent, color and font commands update the actual tree. Complex selections across structural boundaries, whitespace normalization and undo history remain partial.

### Sticky matching and JavaScript string storage

The native regular-expression matcher receives the full Latin-1 or UTF-16 buffer with its original code-unit offsets. A sticky request only considers the requested position. This preserves context for lookbehind and assertions at line or word boundaries. Fixed-width matches on Latin-1 data use the same properties as unpaired UTF-16 input. Unicode iteration aligns a start inside a surrogate pair to its leading code unit. See [the dependency note](vendor/regress/CROWSER.md) for the archive and patch scope.

### Compiling discarded expressions

Comma-separated assignments and side-effect-only branches can omit temporary return registers without omitting either operand’s required evaluation. A direct field assignment from another local field is eligible when both bases are non-escaping registers and both names are fixed. Reentrant getters can still change properties. A captured variable, a computed expression that can assign a different base, or a dynamic binding still takes its original snapshot. Calls and construction commit an assigned local only after returning successfully.

### Document lifetime and heap accounting

A full document replacement retires the old tab after successful loading. Once that tab has dropped its roots, the browser runs collection on large replacements and closed live tabs. The next collection threshold follows the remaining managed bytes with a minimum threshold. Linux workers ask the allocator to return free memory at the same boundary. Other tabs on the thread keep their roots. The DevTools heap command now reports the collector’s managed boxes and tracking space. The DOM arena estimate is returned separately. These counters exclude storage outside the collector, such as the backing memory of some containers and string buffers. For whole-process measurements use Linux process-tree samples.

The [document lifetime fixture](bench/js/document_lifetime.mjs) checks automatic cleanup after navigation and explicit collection via the DevTools command in separate modes. It keeps one live tab throughout and checks the second document’s cycle before dropping it.

### Function parameters and type checks

Up to sixteen positional parameters can be moved into contiguous registers in a single instruction. Constructor calls preserve their original arguments. Mapped parameters, defaults, reused registers, rest and destructuring retain the existing initialization order. Fresh locals in a new frame start undefined, so the compiler skips the redundant write for previously unused slots. Static typeof comparisons consume the original value without creating two strings. The compiler keeps the distinction between a missing global, an uninitialized binding and an ordinary read of an unknown name. The existing abstract equality helper handles comparisons with null.

### Direct field transfer

For a discarded fixed-name assignment between two non-escaping local registers, the compiler allocates independent read and write sites. The read completes before checking the destination’s current layout. An ordinary writable data slot can consume its result directly. An invalidated shape, accessor or proxy takes the previously read value through normal assignment without invoking the source getter again.

### Animated image display and bitmap ownership

The image cache owns the first bitmap and its time-indexed display sequence. Captures and embedded pages share immutable pixel buffers. The painter samples the frame at the page clock and holds the last frame at the end of a finite loop. Canvas reads retain the source bitmap and its origin checks. The animation cache permits up to 256 frames and 32 MiB for one sequence within the existing 64 MiB page image budget. Larger sequences fall back to a still image. A [repeated image fixture](bench/js/shared_images.mjs) samples peak process RSS in fresh instances and verifies all 20 painted positions plus the complete pixel digest.

### JPEG XL image support

The browser recognizes both JPEG XL signatures. Its independent Rust decoder starts with a 64 MiB allocation tracker and produces display colors in sRGB. The normal image and animation budgets remain in force. Frame stream output is checked against the expected dimensions and channel count. The decoder does not create a separate worker pool per image. Responsive images accept the JPEG XL and APNG media types. Unsupported, incomplete or excessively large JPEG XL inputs remain decode failures.

### Partial PNG display and animated frames

A cut inside an interlaced image stream can produce partial rows for painting. A preview cannot satisfy a canvas read or a successful decode promise. The renderer uses the PNG decoder to expand each Adam7 pass, then fills missing samples from available pixels. Bitmap decoding recognizes full-range RGB cICP declarations for sRGB, linear sRGB, Display P3 and linear P3. An explicit gamma and sRGB chromaticities pair can provide a fallback when a higher-priority profile is absent. Other ICC and HDR handling is incomplete.

APNG frames use the same memory ceiling and page clock as other animated images. The decoder expands packed palette, grayscale, alpha and 16-bit rows into an 8-bit display surface. The compositor rounds source-over once for each channel. It can resume a prior frame without copying another backup bitmap. A separate poster remains available to canvas. JPEG XL streams carrying associated alpha skip a second multiplication.

### Releasing callback owners on navigation

A command that can navigate a page keeps a weak reference to the dialog owner. It clears the dialog handler when the same page survives the command. Once a document is dropped, the engine drains only native callback handles whose last owner was released. This lets the existing discard collection reclaim listeners, observers and ports together with the objects they captured. The `callbacks` mode of `bench/js/document_lifetime.mjs` compares the automatic cleanup with an explicit collection while another tab remains open.

### Default arguments and eval scope

A bytecode instruction can load up to ten consecutive positional parameters with simple literal defaults. An omitted parameter and explicit `undefined` use the default. Constructors preserve the original arguments. Captured, destructured and computed defaults keep their original evaluation order. The normal function record no longer allocates two deletion maps and a separate box for its slots. Direct non-strict eval creates a private copy of the function scope on first use and only stores deletion flags for the additional names. Lexical blocks above the function preserve their binding positions when resolving the private scope.

### Native accessor reflection and catch declarations

Reading a property from compact object storage returns a complete accessor descriptor even when the browser installed only a getter or only a setter. A missing callback produces `undefined`. Changing an unconfigurable accessor still fails. In non-strict direct eval, an identifier catch parameter can shadow a variable declaration in the outer variable scope. A pattern binding or an intervening lexical declaration still prevents hoisting.

### Per-element storage for optional relationships

The arena stores ordinary element data inline and allocates infrequent relationships on the first write. Reads of default template, custom element, form owner and shadow root fields require no allocation. Doctype storage is boxed because only a few nodes carry those three strings. This reduces the size of the common node slot while retaining the same generational identifiers, mutation journal and detached subtree contents. It does not remove the remaining growth in node count during repeated document updates.

### Linux accessibility and ARIA reflection

On Linux, a WebDriver session can register an application on a local AT-SPI bus. The browser actor builds owned snapshots. The event thread keeps object paths stable for state changes and replaces the accessible tree on structural changes. The service reports document URLs, element names, attributes, states, links, relations, basic text, ranges and table coordinates. Some interfaces, including editing and selection over AT-SPI, remain incomplete. The bridge needs a local session bus or an explicit AT-SPI address and respects `NO_AT_BRIDGE=1`. The command-line rendering path does not start it.

The DOM binding exposes nullable role and ARIA string attributes on Element. Setters use the native attribute and custom-element reaction paths. Assigning null removes the attribute. ElementInternals defaults stay separate from the attributes authored on the element.

### Controller input state

Keyboard, pointer, wheel and pause sources share tick boundaries. The driver validates a request before dispatch and keeps held keys and buttons across commands. A release follows the cancellation list in reverse order. Pointer positions are relative to the viewport, the previous position or an element’s clipped center. Wheel movement honors cancellation and splits deltas across a timed tick. Ordinary page input still uses the native activation and editing paths. Touch and pen samples carry device properties but simultaneous contacts and platform gestures remain incomplete.

### Small-operand instruction runs

The synchronous interpreter can keep a frame and its program counter local for up to 128 simple instructions, stopping at the next host poll. The loop uses the normal bytecode layout. A wide operand, observable conversion, missed field cache, dynamic binding or reentrant operation returns to the general handler before any side effect at that instruction. Cached writes require a writable own data slot on an ordinary object with a matching immutable layout. Tracing, asynchronous execution and fuzz configurations retain their individual dispatch paths.

### Incremental inline layout

A text-only replacement can be nested under ordinary inline descendants. When the identities of the formatting roots, computed layout, participating children and viewport remain compatible, the renderer rebuilds the affected inline items and updates ownership for moved text. Reuse across changed styles requires the existing box compatibility check and unchanged dimensions. Reflow stops at an edited leaf only if its complete layout output still matches. Changes in line height, margins or overflow propagate to ancestors. Replaced content, shadow trees, generated text, atomic children, fragmentation and unverified changes use ordinary construction. Inline edges can retain line positions until a resolved width changes. The line breaker no longer creates a soft break after an inline box in nowrap text.

### WebDriver references through the native DOM

Classic script arguments now cross the engine boundary as typed node handles. A private conversion routine uses a separate list for returned nodes, including nested or closed shadow roots. The session maps the references to their owning document and rejects obsolete handles after detachment or navigation. Frame lookup, root-scoped queries, focus, input and clicking operate on those nodes directly. Dialogs interrupt waiting script commands without consuming the next alert command. Multiple prompts, window lifecycle and some input sequences remain incomplete.

### Live SVG values

The Rust bindings install getters by SVG interface and defer loading the value conversion code until a property is used. Lengths, angles, numeric fields, view boxes, preserveAspectRatio, text placement lists and polygon points read their current attribute. Setters change the real element, so ordinary DOM invalidation and rendering apply. List entries retain identity while in use and detach after removal. Animated objects are distinct and read-only. Some font-relative conversions use approximations and the animation timeline is separate work.

### SVG presentation at a sample time

The page clock feeds independently pausable SVG timelines. One sample combines supported numeric, color and geometry values in begin-time order and retains fractional colors through additive layers. The private presentation copy contains only elements with active changes. Geometry queries, computed properties, animated DOM values and inline SVG rasterization use these samples. Changes never enter the author attribute journal. XML serialization and selectors continue to see authored values. A document that has never created a supported animation skips sampling. Tests exercise repeat boundaries, frozen values, time travel and static image equivalence.

This is partial SMIL support. Event-based timing, complex pacing, path interpolation, animated CSS cascade interactions and nested viewport conversion remain incomplete.

### Compact property lookup storage

Each immutable data slot pairs a non-recycled layout ID with a 24-bit property offset and the original eight attribute bits. A zero ID, oversized offset, prototype hit or accessor cannot enter this representation. Up to four layouts can be remembered. More dynamic sites preserve two data slots and use checked lookup for the remaining cases. Optional storage for weak entries and prototype paths is created on demand. The lookup cache never retains a receiver or property value.

### Synchronous calls between register-backed functions

The interpreter can enter a function with no runtime environment to allocate by constructing the same frame directly. It uses this path only after classifying the code and checking the receiver and stack limits. Constructor calls, lexical environments needing allocation, primitive boxing and instrumentation retain normal dispatch. A terminal return can move its value to a caller register or discard an unused value after checking the exact continuation and polling budget. Calls that leave the VM still return through the ordinary host path.

### Storage for detached subtrees

A stable generation table maps each native handle to a live node or a page of smaller records. At task boundaries, the arena packs batches of simple detached light trees that fit in a page. Preorder and the index of each parent preserve their links. Element sharing requires equality of the full element data. Reads that require ordinary node references materialize a page once. A mutation first restores all page members to independent live slots. The identity table continues to own the handles until the usual subtree removal operation. This preserves unwrapped nodes referenced by static lists and observers. Active and complex trees remain in ordinary storage. The render diagnostics include counts for live, packed and expanded nodes.

### Node comparisons and errors between frames

The same-origin bridge uses a private native predicate for DOMException instances. It rechecks the document generation before transferring an exception through the ordinary handle table. This preserves identity and the child prototype without inspecting the exception’s user-defined properties. Cross-document node comparisons resolve the owning document for each handle. Structural equality traverses corresponding children and attributes, while identity and containment require the same arena. Range insertion performs its hierarchy checks before changing the text or parent links.

### Compilation of small WebAssembly functions

A compact module that hits the interpreter’s minimum average function length can be admitted under a separate, smaller structural budget. This applies only to core modules up to 32 KiB and 512 functions, with independent caps on locals, signature slots, tables, globals and code bytes. Parser checks include imports and expanded local counts. All other failures follow the ordinary error path. The interpreter still validates the binary and enforces fuel and store limits. This supports code generators that export many short arithmetic operations.

### Lexical resource management

The interpreter allocates an internal disposal stack only in scopes with a resource declaration. The compiler records the disposal method before binding the value and routes normal and abrupt exits through cleanup. Resources run in reverse order. Async cleanup resumes through the existing await machinery, and additional errors are combined with earlier failures through SuppressedError. A for-of declaration creates a new resource scope each iteration. An initializer in a classic for loop stays live until loop exit. Modules can suspend during cleanup. The vendored parser tracks line breaks, contextual identifiers and forbidden script and switch declaration sites.

### Accessible image geometry

The Linux WebDriver desktop snapshot includes the bounds of visible images in viewport and accessible-parent coordinates, plus inherited language and description. Addressable images answer native AT-SPI image queries. MathML table cells expose grid positions and spans. The first summary of a details element and the disclosure container advertise reciprocal relations. An unnamed form keeps its form role while a named one becomes a landmark.

### Linux accessibility editing

The AT-SPI service forwards editing and selection requests to the browser thread using a weak reference to the session queue. The browser checks the document epoch and node identity and verifies the current text before replacing a range. Native select controls use the page input path. Custom widgets use activation and must reflect the requested state. Text offsets are measured in Unicode characters and insertion lengths in UTF-8 bytes. A copy buffer belongs only to its document. Password and read-only controls are excluded from editable text. Change signals use the changed span and the original accessible object path. The integration test reads the resulting values through WebDriver.

### CPU tensor graphs

The browser exposes WebNN in secure contexts and runs its own native CPU kernels. The returned context reports hardware acceleration as false. Public operand shapes are immutable. The builder checks data types, ranks, broadcasting and labels, compiles reachable nodes and releases intermediate buffers at the last consumer. Typed inputs and outputs are checked again at the native boundary. Individual tensors are capped at 64 MiB, with 256 MiB context and dispatch workspace budgets. GPU buffer sharing is unsupported. Operator coverage remains partial. The implementation builds fresh capability dictionaries from cached internal object layouts, so mutations made by a caller do not survive the next query.

### Spatial and matrix operations

The CPU backend handles batched matrix multiplication with broadcast batches, affine products, batch, instance and layer normalization, and grouped image filters. Kernels use the operand strides and declared layouts directly. Padded extents count against the tensor budget. Pooling rejects an output position with no samples in the original image and preserves 32-bit integer maxima. Transposed convolution shape inference uses the filter output channels per group. Building a CPU graph with uneven input channel partitions raises `NotSupportedError`. Query strings selecting a device in the upstream suite do not change the CPU backend.

### Indexed and recurrent CPU operations

Gather and scatter transfer the original bytes, preserving large integers. Linear quantization uses block coordinates, ties-to-even rounding and the target integer bounds. Bilinear interpolation samples pixel centers. The nearest option resolves ties to the smaller coordinate. Recurrent kernels keep state for one batch item at a time and place both directions in the original temporal order. Different requested output slots are computed independently. Execution is bounded by a CPU work limit, and some otherwise valid graphs can exceed the current backend limits.

### Ordinary constructor initializers

A simple constructor can predecode a list of field names, argument references and constants once. Ordinary construction still selects the prototype using the actual new target. The shortcut needs a new empty object, a verified sequence of own data slot additions, and the absence of every assigned name on each ancestor. The cached destination is weak. Both shared identity and revisions of mutable layouts are checked before a write. An unsupported operation, a changed ancestor, a pending deadline check or tracing selects normal interpretation. The fast path does not cache objects from previous invocations.

### Object literal evaluation

Plain object layouts record constants and register sources in property order. Temporary registers hold the results of all expressions that could execute script or precede a later side effect. Only the final group of already-resolved, local register reads can wait until allocation. Rest, computed names, duplicate keys, prototype changes and method definitions use the existing general creation path. Each evaluation receives its own storage.

### Synchronous operations and frame calls

Argument setup shares its transfer and default-value operations with the general interpreter. A copied field can take the short path only when the read is an own data value with no side effects. A missed write guard may then restart the operation without running a getter twice. The local loop retains host polls and falls back for conversions or exhausted loop limits. Direct same-origin window calls copy primitive values in the same JavaScript agent. The object wrappers, document generation checks, origins and postMessage transfer mechanisms retain their previous behavior.

### Scroll and view timelines

The animation API exposes typed percentage progress for scroll and view timelines. Views use the closest scroll container in the requested axis, logical writing direction, the subject bounds, scroll padding and explicit insets. Disconnected and unscrollable sources have unresolved time. A private per-document sampler runs before animation frame callbacks and advances the native effect by seeking its existing style slot. It keeps weak animation references and schedules a frame on scroll, without a permanent animation timer. Named CSS timeline rules, complex transformed views and full timing behavior remain incomplete.

### Script-created keyframes

The animation binding separates the effect timing data from the current owner. A standalone effect can be copied, attached to a player, edited and retargeted. The renderer replaces its existing script slot on repeated edits. Properties are read in name order after filtering non-animatable names, then parsed as CSS values. Invalid programmatic timing changes leave the last accepted values intact. Number and percentage offsets use the typed CSS math parser. The script timing model accepts positive infinite duration on a document timeline and uses a long finite duration in the style layer. Pseudo-element painting, live cascade changes, easing of computed timing and full playback event semantics remain incomplete.

### Root formatting constraints

The auto width of a block root is subject to the same resolved minimum and maximum as a declared width, including the box-sizing adjustment. Resolve automatic margins with the clamped size. Document scrolling includes the trailing margin edge of the root as well as border and descendant overflow. A negative outer margin cannot reduce an existing overflow extent.

### Tensor read ordering and integer precision

A read snapshots the bytes when requested, then checks both the resource and destination again on completion. A later write cannot change the earlier read. Destroying a context, graph or tensor makes further operations on that resource invalid. A tensor belonging to another context still produces a type error. Indexed integer reductions compare values before conversion to floating point, preserving the order of adjacent 64-bit values. Non-finite floating-point parameters use explicit representations in the internal graph description.

### Deferred JavaScript imports

Eager and deferred imports use the same module cache entry but distinct, stable namespace objects. A deferred import loads and links its graph and evaluates asynchronous roots in source order. Synchronous bodies wait until an export is observed. Symbol access, assignment and the promise assimilation key do not trigger evaluation. String property reads, inspection and enumeration first check the dependency graph for active evaluations or pending asynchronous work. A blocked access fails before running another dependency. The interpreter preserves error identity and tracks an internally handled rejection when a synchronous read throws. Dynamic imports observe dependencies through internal promise reactions.

### Promise rejection delivery

A checkpoint queues a snapshot of outstanding rejections for later delivery. The browser checks each promise again before dispatch. The promise itself records whether a notice was delivered without a handler. This permits one late-handled event without keeping an extra reference to an unreachable promise. Canceling the first event suppresses default logging. Classic scripts loaded across origins without CORS carry their muted error status into callbacks. Tasks share their existing FIFO source during parsing.

### Detached DOM storage

The arena still uses generational node IDs. A four-byte location describes a live index or a packed page position, with exceptional locations stored in a side table. Short text and comment records refer to consecutive UTF-8 end offsets within their page. Large strings and shared elements keep separate storage. Expanding a page for a read never mutates the packed representation. At a mutable task boundary the arena can release materialized read copies after 16 page fills. Any write restores the entire affected page before changing links or content.

### Raw bytes in JavaScript modules

A byte module retains the response body and supplies an immutable Uint8Array as its default export. The loader keeps byte, text, CSS, JSON and JavaScript module maps distinct by URL and requested type. Text modules and scripts still interpret a leading UTF-8 byte order mark. Anonymous parenthesized classes in a default export receive their inferred constructor name before static initialization. A method or field with the same name can then replace it.

### Separate JavaScript realms and module ownership

ShadowRealm creates a JavaScript global and standard intrinsics without installing a DOM. An indirect evaluation uses the existing compilation policy, execution limits and current task. Callable wrappers convert the receiver, arguments and result one by one. Non-callable objects cannot cross through those wrappers. Initial syntax errors differ from exceptions thrown by executing code, including nested evaluation. Same-origin frame views have their own constructors. Each realm keeps its own imported module map. The loader uses the page’s normal fetch rules and borrows valid UTF-8 response bytes during compilation. These language semantics do not provide process isolation.

### Plain text font selection

Within a single resolved style, printable ASCII without normalization or emoji handling can skip grapheme-by-grapheme font selection. The first candidate must cover every character. The shaper still receives the full text and original cluster positions. A coverage miss, a style change, a non-printable character or a more complex script follows the usual grapheme and fallback algorithm.

### CSS-controlled shaping

The layout layer maps kerning, ligatures, capitals, numerals, subscripts, superscripts and East Asian variants to OpenType features. Explicit feature settings override the earlier choices. Duplicate tags take the final value. The shaper’s per-font cache records supported optical size and slant axes. Explicit variation settings take priority. The effective coordinates and language participate in shaping cache lookups. A single font family uses the single-family representation. Static fonts do not acquire extra variation lists by default.

### Indexed elements and arithmetic

Both synchronous and general dispatch use the same indexed element checks. Direct writes require the receiver to be the base. Dense slots, typed array bounds, immutable buffers and object-key conversion keep their existing checks. Array holes and inherited accessors take the normal path. Primitive comparisons and arithmetic use the existing conversion-free operations. Integer division preserves negative zero and the minimum signed integer modulo negative one produces negative zero. Postfix operators retain the old value, including on overflow or conversion.

### Closure binding storage

Function and lexical environments use two inline value slots followed by a boxed value slice for scopes with three to 32 bindings. A separate bit indicates whether a slot has been initialized. Clearing a binding drops the previous value and clears that bit. Dynamic eval can extend the environment while preserving both live values and uninitialized slots. The test driver records process memory before and after invoking every closure and after closing the tab.

### Audio planes and encoded media data

The new media classes load on demand. A handle retains private bytes and its own close state. A local clone can share immutable backing data. The message encoder validates a transfer list before detaching the source. A separate storage path rejects these media objects in history entries and database values. PCM conversion supports interleaved and planar unsigned 8-bit, signed 16- and 32-bit and 32-bit floating point samples. Identical layouts copy a bounded range directly. Conversion checks the actual buffer lengths and accounts for signed integer endpoints. Individual media buffers and conversion scratch space are capped at 64 MiB.

### Argument storage and large closures

The interpreter can use the existing argument positions for the initial register set when the whole parameter transfer is known at call entry. One extra slot provides the undefined register. Scope setup, defaults that require code, rest arguments, constructors and overflow keep their original paths where the guard cannot prove the complete transfer. Calls preserve the return address and the deadline is charged for the transferred instruction. Environments with more than 32 bindings now group eight values with a mask in each group. These groups use one allocation, and the mask distinguishes a missing value from a variable initialized to undefined.

### Downloaded font feature defaults

Font feature and variation settings in a face descriptor are retained with the font resource that provided the glyphs. The fallback face in a family list does not inherit another face’s settings. Parsing supports up to 256 tag entries per descriptor. Each tag must contain four printable ASCII bytes. A later occurrence of a tag wins. Invalid descriptors do not partially update a previous value. Explicit element settings take priority. The layout and image paths share the same rules.

### VideoFrame storage and painting

Raw frames can use RGB or BGR packing with alpha or an opaque fourth channel, planar 4:2:0, 4:2:2 or 4:4:4, or interleaved NV12 chroma. Plane layout checks include offsets, stride, overlap and partial chroma samples. Copying a crop does not reinterpret source-plane offsets. CPU conversion and paint apply rotation and mirroring for display while copyTo reads unrotated samples. Local clones retain shared media bytes with independent lifetimes. Message transfers preserve the agent cluster restriction. Source payloads and converted surfaces are each limited to 64 MiB. Color conversion is partial, including limited handling of wide gamuts and no complete HDR pipeline. Encoders, decoders and WebGL remain separate work.

### Font coverage and metrics

The CSS font loader accepts individual Unicode code points, ranges and wildcards. It merges sorted, overlapping and adjoining ranges per downloaded font and keeps the current declaration intact when a later list fails to parse. A descriptor can contain up to 2,048 entries. Selection considers both coverage and the font’s character map, including on the single-font ASCII path. Font-relative metrics and inline baseline calculations skip faces whose declared ranges exclude the space character. Unrestricted pages use the earlier metrics path.

### Color glyphs and absent fonts

The painter reads COLR base and layer records and CPAL entries from the selected font. Palette type flags choose light and dark variants. Named palettes apply only when that family supplied the actual font resource. Layer order, foreground color entries and alpha survive clipping. The painter limits each glyph to 1,024 layers. COLR version 1 paint graphs and gradients remain incomplete. Canvas fill and bounds use the same layer records. The outline cache separates coordinate tuples for variable fonts and retains a direct path for static text. Quoted empty names remain distinct from an omitted descriptor. A font list with no usable family falls back to the default serif.

### Locale formatting and collection of bound date methods

The seven Temporal types use the native locale formatter. The internal call checks the brand before accessing user options, derives fields from the corresponding type and checks calendar compatibility before emitting text. A zoned value supplies its own time zone and rejects an explicit override without converting it to a string. The range formatter shares the same selection of fields.

The collector now traces the bound function held by an Intl.DateTimeFormat instance. Keeping the function alone keeps its formatter callable. Once both are otherwise unreachable, their cycle can be collected. The formatter lifetime driver tracks these relationships across three batches with explicit collections.

### Reuse of locale patterns

The date formatter retains eight immutable ICU patterns per JavaScript context, keyed by the resolved preferences and fields. A lookup follows the ordinary validation and option getter calls. A hit can reduce the native state stored per wrapper. Each JavaScript object keeps its own time zone, properties and bound function. Evicting an entry cannot invalidate a function the caller still holds.

The private memory experiment uses 512 and 4,096 live owners, drops all but one method, calls it and then drops the last method. Reading weak references only after collection distinguishes wrapper retention from pages that the memory allocator keeps.

### Operand transfer and lexical initialization

When a local call target is read from a captured binding, adjacent local arguments can be copied in the same stack extension. This also applies to successive pairs of local arguments. A property read followed by a transfer of its temporary result can place the value directly on the operand stack. Each original instruction still consumes its own budget. Sequential moves preserve register dependencies. The interpreter takes the normal path for wide arguments, effectful property lookups and imminent interrupt polls.

Iterator completion can be inspected on the current frame. Only private direct values from built-in iteration skip the observable property getter path. Binding initialization borrows its locator in both regular and short handlers.

### CJK punctuation spacing

The layout engine exposes the common single keywords for [text-spacing-trim](https://drafts.csswg.org/css-text-4/#text-spacing-trim-property). It classifies fullwidth punctuation by Unicode category, East Asian width and language convention. The shaper groups adjoining marks that need the OpenType half-width alternate, including pairs split between ordinary styles or different fallback faces. Explicit font width choices take priority. The implementation uses horizontal glyph advances for rotated text.

The start and end rules currently know paragraph edges and hard breaks. Reconsidering punctuation at soft breaks, mixed spacing keywords, font-specific placement and expanded vertical shaping remain open.

### Static query lists and observable wrappers

Eligible selector queries retain an immutable array of native node identifiers for the current DOM revision. A fresh NodeList owns a reference to the array on each cache hit. Properties, identity and iterator state belong to each wrapper. Mutation invalidates future lookups and existing lists still see their original members. Live collections continue to refresh their own membership.

At a task boundary the runtime may discard a reconstructible connected wrapper if it has only its cache reference. Weak observation, custom state, an indexed or private property, nonextensibility, a changed prototype or a cached same-object attribute prevents eviction. This does not remove the native node. A fresh read can reconstruct a plain wrapper with the existing identity. Immutable strings use a pointer shortcut and then fall back to content comparison. Strict equality keeps canonical NaN distinct and sends mixed numeric representations and signed zeros through numeric comparison.

### Link activation and referrer policy

An SVG link uses its current href or, when absent, the XLink attribute. MathML links use the hyperlink URL operations and expose the [MathML anchor interface](https://w3c.github.io/mathml-core/#linking-a). Clicks respect cancellation, bubbling and listener changes to the link. Other namespaces do not acquire link behavior.

The navigation carries its initiating document and selected [referrer policy](https://w3c.github.io/webappsec-referrer-policy/). The network and receiving document use the same calculation for each destination, including a queued replacement of an initial frame. A redirect first reduces the source to the previously permitted value before applying any new policy. Later hops cannot restore previously removed information. The interval between sending and committing a navigation can include a controller hold. These changes target navigations. Script and module requests have separate processing paths.

### Installed font fallback

A missing cluster reaches the same shaper in live layout, canvas text, CLI screenshots, print layout and DevTools captures. CSS families, document-local faces and bundled fonts get first choice. When none covers the cluster, the renderer can use a matching host TrueType or OpenType face, including faces in a collection. Regional CJK preferences affect the search order. A preceding face is reused only after checking its coverage and style again. Separate faces in the same family keep distinct indices and blob identities through shaping.

The first miss initializes the platform font inventory. The process consults system directories or an explicit list in `CROWSER_FONT_DIR`. Document content never supplies these paths. The lookup inspects Unicode mapping tables before loading full files. A bounded cache shares host files across documents. Author fonts remain private to the document. The cache targets at most 16 retained files and 96 MiB, allowing a single larger face up to 256 MiB. It keeps up to 24 MiB of mapping tables separately. Live layouts can continue to reference evicted files. Network font blocking leaves local fallback available.

Thanks to [zibo2025’s macOS report and reproduction](https://github.com/adybag14-cyber/Crowser/pull/1). The [language checks](TESTING.md#installed-typefaces-and-language-coverage) exercise the separate live and capture paths.

### Captured scope storage

Declarative records carry a traced outer link and each environment handle records its depth. Pushing a scope allocates a single traced record. Capturing the current scope clones the tip handle, and returning to an outer scope follows its existing parent link. An object environment retains the original object as the receiver for method calls and continues to consult its live unscopables. The global environment still lives in its realm.

### Wrapped punctuation and offline audio

After the first line break pass, the engine can reconsider punctuation at soft boundaries in an ordinary unfragmented paragraph. It repeats only when the relevant boundaries change and limits feedback to three passes. A later layout clears width-dependent adjustments before measuring intrinsic sizes again. This currently excludes inline boxes, float bands, ruby and certain fragmented flows.

The offline [Web Audio](https://www.w3.org/TR/webaudio-1.1/) implementation uses a document-local graph and bounded native CPU operations for planar samples. It supports AudioBuffer, AudioParam scheduling, buffer sources, constant sources, basic oscillators, gain, delay, waveshaping, stereo panning and channel splitting and merging. Source acquisition detaches the previous channel views and retains the sample planes. A subsequent writable view copies that plane on demand. Rendering may suspend on a 128-frame boundary and resume after graph edits. The final buffer retains the requested length while currentTime reaches the end of the last quantum.

This implementation is partial. It has no real-time AudioContext, device output, audio decoding, worklet execution, convolution or full multichannel speaker mixing. Oscillator and oversampling quality are basic. Unsupported feedback cycles are silent. Suspension rerenders a prefix to recover state. Buffers are limited to 16,777,216 samples across channels and the renderer bounds intermediate storage and work.

### DevTools idle collection

The browser controller offers the existing explicit heap collection path a single chance to run after a busy period. Queued messages, socket polling and pending evaluation deadlines take precedence. With a managed heap of at least 4 MiB it waits for 1.5 seconds of inactivity. More traffic interrupts the wait. Automatic collections are at least 15 seconds apart. There is no periodic timer after a completed collection. Heap measurements alone do not mark the controller dirty.

Collection stays on the thread owning the live realms, with the modal callbacks unwound and other tabs still rooted. It reevaluates the allocation threshold against the surviving heap. Linux also asks the allocator to purge available pages. [Two-tab tests](bench/js/README.md#quiet-tabs) cover pending promises, repeated requests, listeners and weak maps. Single-call CLI evaluation does not enter the controller loop.

### Scripted font membership and angle descriptors

A separate capture layout starts from the current document's registered FontFace objects. It reuses their decoded buffers and applies the capture's own stylesheet sources. Removing a scripted face from its last set rebuilds the live collection from the remaining registrations in order. The stylesheet entries hold references to the existing decoded data and drop the source URLs. Their resource limits still apply. Layout is invalidated after rebuilding.

The shaper distinguishes adjacent requested styles even when the face and synthesis flags are identical. Literal oblique angle bounds are converted to CSS degrees, sorted and applied before the OpenType sign conversion. Explicit settings keep their higher priority. See the [CSS Fonts descriptor rules](https://www.w3.org/TR/css-fonts-4/#font-prop-desc) and [live checks](bench/js/README.md#font-lifetime-in-devtools). This covers static angle tokens. It does not implement every calculated descriptor, synthetic slant or multi-face matching case.
