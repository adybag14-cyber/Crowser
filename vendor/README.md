# Local browser component patches

The directories here contain the Rust source from CatPaw 0.2.1 on crates.io, [source revision cab8c99c](https://github.com/KernelErr/CatPaw/tree/cab8c99cbb381b4f2c8d32667072abcb21114c59). Each includes its MIT licence. The manifests select the library targets. The upstream test programs and workspace-only manifest metadata are omitted. Generated Web IDL glue comes from the same published crate.

Cargo uses local path overrides so these changes apply to the engine and its callers consistently.

- `catpaw-engine` reuses a process-local asynchronous executor across new network clients. Page state, storage and client cookies stay separate. A document-start hook installs page extensions without inserting a script into page markup. Same-origin frames support checked access to the active realm, plus document snapshots for selected DOM operations. The controller checks the document epoch and origin before using peer handles. A navigation retires the old realm.
- `catpaw-bindings-boa` installs Web IDL interfaces on demand, retaining canonical constructors and prototypes within each realm. It adds a 2D offscreen canvas backed by the existing raster engine in windows and workers. The initial constructor descriptors, some canvas context options and transfers differ from Chromium.
- `catpaw-fetch` 0.2.1 scans bounded HTML tag and attribute syntax when selecting an encoding. The original package SHA-256 was `e5079e4185bd6ba5e3ff1a6739809b00f4a88dbaa9653bb7fbcfcbf20f16dc81`. The transport charset and byte order mark continue to take precedence.
- `catpaw-net` builds the certificate configuration once, with a fresh resumption store for each client. `CROWSER_EXTRA_CA_CERTS` takes a local PEM path at process startup. This adds explicit trust anchors while keeping certificate chain and hostname checks. Invalid CA files are errors.

These patches are part of Crowser’s build and must be reviewed when updating CatPaw. The root manifest and lockfile identify other source overrides and registry dependencies.

The independent development build also patches four additional CatPaw 0.2.1 crates from the same source revision.

- `catpaw-web` carries encoding and form navigation, streaming, worker ports, image and font loading and the DOM, CSSOM, SVG and canvas APIs. The static SVG renderer uses resvg and disables subdocument resource resolvers.
- `catpaw-style` enables size container queries with measured content boxes. It resolves the first-letter pseudo-element in the computed style of each element. Layout and paint keep graphemes and their punctuation together without changing the DOM.
- `catpaw-layout` resolves table columns and spans, natural image sizes and projected 2D geometry. Hit tests and client rectangles use the transform while layout dimensions stay untransformed.
- `catpaw-paint` implements compositing, shadows, patterns and clipped image draws for canvas, and CSS background layers and group compositing for document capture. Radial gradient sizing and complex 3D transformations remain approximate.

The [Stylo-to-Taffy adapter](catpaw-stylo-taffy/CATPAW.md) is the separately versioned catpaw-stylo-taffy 0.3.0-beta.2 from crates.io. Crowser limits explicit track counts before Taffy's 16-bit arithmetic, preserving complete repeated track groups. The upstream MIT and Apache licences are included.

In 0.2.1 the bindings also defer the clone algorithm and attach stream, table, form and media helpers at first use. The new [typed CSS and geometry bindings](catpaw-bindings-boa/src/typed.rs) have document-local caches. Their scripts use the same CSS declarations as the existing CSSOM. Font loading, font decoding limits and stylesheet imports live in the application layer.

In 0.2.2 newly created built-in values are cached in the owning realm instead of overwriting a live accessor during its own getter. Viewport, editing, CSS namespace and visibility helpers initialize when requested. Ordinary pages get their dimensions from the engine configuration. Interactive sessions and explicitly emulated media still receive the document-start override script.

## Stylo 0.22.0

The Stylo sources here come from the published stylo-0.22.0 crate, SHA-256 `7a255e46af2478628c48daab3774090caabd7812b1dd3ca98801c2b9c53491ed`. The package includes the build-time Python files from that crate. Its standalone lockfile and redundant original manifest are omitted. The active Cargo resolution is in the repository root. See [MPL 2.0](stylo/LICENSE).

Crowser builds the Servo feature set. The existing default-disabled container query preference also controls the container shorthand in properties/shorthands.toml, the @container parser in stylesheets/rule_parser.rs and the six size units in values/specified/length.rs. The container shorthand implementation in properties/shorthands.rs is shared. The engine provides actual container sizes via the CatPaw DOM wrapper.

The development tree also enables counter-set in Stylo's properties/longhands.toml. The local [Parley source](parley/README.md) is version 0.11.1 from [eea3503d](https://github.com/linebender/parley/tree/eea3503dd6cf17130cbb07348e0ff2c918300e94/parley), SHA-256 `22d2ff88bd3f7d68d1d9b09c7e6209f9a8e8c05088295140a2bcf2e9b17038c5` for the registry crate. The source and both licences are included. Layout marks preserved whitespace after shaping, keeping the original glyphs, text and offsets. The line breaker distinguishes a hanging run from spaces which wrap individually.

The local catpaw-dom 0.2.1 crate comes from the same locked CatPaw release. It keeps live focus, checkedness and placeholder state separate from content attributes and notifies style matching through its ordinary change journal. Full document parsing and HTML serialization make bounded initial capacity estimates. The author-facing DOM stays unchanged when focus moves or a marker is generated.

## Interruptible JavaScript

The controller work uses [catpaw-boa-engine 0.22.0](catpaw-boa-engine/CATPAW.md), the exact Boa fork in the earlier Cargo lock, from [CatPaw 7690e365](https://github.com/KernelErr/CatPaw/tree/7690e365359b26f13cb967a6db9977b0bff27617/vendor/boa_engine). The vendored build selects the Rust library target and omits standalone benchmarks, tests and development dependencies. Upstream licensing files accompany the original sources. The context can hold an optional host interrupt flag. The VM checks it with its existing deadline, outside JavaScript and only at the usual safe points. This lets the controller cancel an active evaluation when the matching target closes.

`catpaw-bindings-boa/src/extensions/web-streams/ponyfill.js` is the unchanged `dist/ponyfill.js` from `npm pack web-streams-polyfill@4.5.1 --ignore-scripts`. The npm tarball integrity is `sha512-pFmV/G8K9uKW3I3xx3vqpKYLBer7K1wZej5uU66zhtjzG1bfE6e+OHNxhmGb9UsXe+geX4/lndxJDgs7wbYO9g==`. See [the MIT licence](../licenses/web-streams-polyfill.txt). It runs inside Boa. Rust remains responsible for body storage and transport.

## SVG pattern sampling

The [resvg library](resvg/src/path.rs) comes from the resvg 0.51.0 crate with SHA-256 `30b1d5d388d99fc4d575e4bb7c649638990e4468b1f4ac17ac6a92f974f96851`. The library-only copy omits the binary, examples and development dependencies. Crowser avoids a second filtering pass for a vector pattern already rasterized into exact device pixels. Fractional placement and non-orthogonal transforms retain bicubic sampling. The original [Apache](resvg/LICENSE-APACHE) and [MIT](resvg/LICENSE-MIT) licences accompany the source.

The SVG clip compositor combines sibling silhouettes as a union and intersects a child with its own clip before combining it. An overlap no longer toggles pixels out of the parent's coverage.

## Document timeline

Stylo's servo animation implementation now exposes iteration seeking and resolved keyframes and constructs effects for script-provided keyframes. The CSS parser supplies the same normalized frame declarations and interpolation path as stylesheet animations. The property generator also exposes the four logical and physical intrinsic containment sizes, the corresponding shorthand and content visibility.

## Float geometry

The library source under [taffy](taffy/) is from the taffy 0.14.0 crate, SHA-256 `639627c87f43b9181c811f40a6296409e093a17bc761214cba3c15df74f86b99`. The [MIT licence](taffy/LICENSE) comes from [the corresponding upstream revision](https://github.com/DioxusLabs/taffy/tree/77f385683c1d698c91a23a259f87fdddf26925fb). The copy omits examples and development dependencies. The [block context](taffy/src/compute/block.rs) exposes placed floats and their box edges to the inline layout code. Stylo supplies `shape-outside` and `shape-margin` for computing line intersections.

## Text and XML

Crowser enables Stylo text-box values and passes direction and final-line alignment to Parley. The changed layout code keeps line metrics, ink and hit testing in the same coordinates. CatPaw DOM uses xmlparser 0.13.6 from crates.io for CDATA token boundaries alongside its existing XML tree builder.

## Inline SVG script handling

The [html5ever library](html5ever/) is the source from the html5ever 0.40.1 crate with SHA-256 `456a1a377e608e555d22ddab27ac0114bc7a7b4199078108e34c2aeae6c9b130`. The [upstream revision](https://github.com/servo/html5ever/tree/d7232d746d3112f08926d169591576bd12fe2fdf/html5ever) is available under the [MIT](html5ever/LICENSE-MIT) or [Apache](html5ever/LICENSE-APACHE) licence. The library copy omits examples, tests, benchmarks and development dependencies. The tree builder yields completed inline SVG script elements to the document scheduler, including self-closing scripts with an external source.

## Cross-realm messages

The [catpaw-js interface](catpaw-js/) is from the catpaw-js 0.2.1 crate, SHA-256 `2a686603220383e58217a3bad9b0ecd71f3d16264c63b0954c84c6d52c5dc757`, under the [CatPaw MIT licence](catpaw-js/LICENSE-MIT). The local ScriptHost passes serialized graphs with owned byte payloads, and can return a list of transferred local ports. The Boa adapter checks whether an ArrayBuffer accepts the ordinary transfer key before detaching it.

In dev.18 the graph encoder returns private handles for stream transport. CatPaw Web moves port endpoints between pages on the same browser thread. The [stream adapter](catpaw-bindings-boa/src/extensions/stream-transfer.js) runs inside the JS realm and uses the existing bundled Streams implementation. Service worker messages use native transferable endpoints.

## Collapsed table borders

Crowser's CatPaw layout and painting changes share a grid of resolved border segments. The Stylo to Taffy wrapper accepts optional per-side used widths. Computed CSS values remain available to script. No extra rendering dependency is required.

## Counter styles

Stylo accepts counter style rules and uses initial device font metrics for numeric descriptor calculations. CatPaw Style exposes the winning descriptors and implements checked CSSOM edits. CatPaw Layout formats markers and generated counter text.

The [additional stylesheet](catpaw-style/src/counter-styles.css) contains the 134 named styles in the W3C [Ready-made Counter Styles source](https://github.com/w3c/predefined-counter-styles/blob/0705852c9edacef11520e7b30a9dfc1b283c9b8c/index.html) outside Stylo's existing predefined list. The source SHA-256 is 7b043317aa58e6a2320969946fff34e5c180ee0f20a941a8502d21569343254f. The embedded CSS rules were extracted without comments and with whitespace normalized. See the [W3C license and attribution](../licenses/w3c-counter-styles.txt).

## Multiple columns

CatPaw layout, web bindings and paint share a set of column fragments. The Stylo property generator enables column rules, fill and break controls on the Servo backend. Widows and orphans use inherited positive integers and the corresponding Typed OM representation. The generator no longer counts those two properties as unknown.

## Repeated JavaScript string additions

[boa_string](boa_string/) is version 0.22.0, based on [Boa revision 337a3668](https://github.com/boa-dev/boa/tree/337a3668a0dc86dd401ea20906e782249a64a228/core/string). The verified crate archive SHA-256 is 30bf86c2bcff5bf2547acbfc516c5d3108ca527cb131511d749bf6fbef762c0e. Included the [MIT](boa_string/LICENSE-MIT) and [Unlicense](boa_string/LICENSE-UNLICENSE) notices from the vendored Boa engine. The local change gives long sums of small strings immutable prefix views and makes decoding to a Rust string use a direct ASCII or UTF-16 conversion. The Boa engine uses the new path for JavaScript addition.

## Text tracks and redirects

CatPaw Web maintains the media element’s track list, reflects track attributes and invokes the local Boa cue adapter. The adapter uses the existing browser Fetch implementation. Script Fetch and XHR both use the same redirect validation on network and cached responses.

## Hyper 1.13.1

The published crate archive had SHA-256 `0b4103e2402359816f712c8d94e2258d6a1af36030e67bdec27448b22526eb0c`. The [local source](hyper/src/ext/mod.rs) adds a helper to validate existing HTTP/1 request header names and preserve their spelling through Hyper’s original-case encoder. The public function cannot add a new header or change its value. The HTTP/2 encoder continues using lowercase names. The [MIT licence](hyper/LICENSE) and original documentation are included.

## Canvas storage and line breaking

CatPaw Paint and Web use the existing float16 0.1.7 dependency directly for native-endian half-float image data. ImageData and the software raster convert channels through Stylo. The Parley tree builder accepts ICU paragraph break options alongside its existing per-run word-break rules.

[catpaw-boa-ast 0.22.0](catpaw-boa-ast/CATPAW.md) comes from the locked crates.io archive, SHA-256 `20b37304e30bea43fa972bd6f7b42e1b093f2e8ed6a26e12a09f6a80fd0734c4`. The local `ScopeCopy` addition copies every scope and binding ID into a fresh global scope for Crowser's compiled host helpers. The original MIT and Unlicense notices accompany the sources.

[regress 0.12.0](regress/CROWSER.md) exposes a single-position regular-expression operation for sticky matches and reads Latin-1 input without a widening copy. Both upstream licenses are included.
