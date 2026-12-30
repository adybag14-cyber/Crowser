# Source and notices

Crowser adapts the interfaces and behaviour of [Blood Browser](https://github.com/context-dot-dev/blood-browser/tree/7930f96fe879378198cea02b83ea434246986418) by Context.dev and Blood Browser contributors. The [MIT licence](LICENSE) in this repository matches that checkout. The upstream CLI, worker, reading, control and tool contracts guided the Rust implementation. The schema catalogue in `src/tools.json` was adapted from the 0.1.1 program’s MCP tool list. Crowser omits the original secret field.

The Rust dependencies retain their own licences. Versions and checksums are in [Cargo.lock](Cargo.lock). The [CatPaw](https://github.com/KernelErr/CatPaw) crates supply the browser components, including DOM, web bindings, the Boa JavaScript implementation, Stylo integration, layout, fonts, paint and transport. The [DejaVu notice](licenses/DejaVu.txt) covers font data linked by catpaw-text.

The release reference executable, upstream tests, web assets, client packages and model credentials are not part of this source tree. The browser runs without any of those. The automation and comparison scripts need only the dependencies stated in [TESTING.md](TESTING.md).

Crowser 0.2.2 uses [mimalloc](https://github.com/microsoft/mimalloc) 3.7.3 for Rust allocations in Linux builds. The [MIT notice](licenses/mimalloc.txt) accompanies the source and archives.

The independent engine development code uses [resvg](https://github.com/linebender/resvg) for static SVG rasterisation and additional CatPaw 0.2.1 source components for the web platform, layout and paint. The vendored crates retain their MIT licence notices. See [the patch inventory](vendor/README.md).

The local [Stylo 0.22.0](vendor/stylo) sources are from [Servo's published revision](https://github.com/servo/stylo/tree/34d25f741765a0bdb894f8271852e633299352d8/style), available under [MPL 2.0](vendor/stylo/LICENSE). Changes enable the container rule, the container shorthand and query length units for the Servo build. The [adapter](vendor/catpaw-stylo-taffy/CATPAW.md) includes the original project and licence notices.

The subsequent development tree enables the counter-set property in Stylo and includes [Parley 0.11.1](vendor/parley) with changes to preserved whitespace handling. The original [MIT](vendor/parley/LICENSE-MIT) and [Apache 2.0](vendor/parley/LICENSE-APACHE) licences accompany its sources.

The DevTools controller includes local source for [catpaw-boa-engine 0.22.0](vendor/catpaw-boa-engine/CATPAW.md) with a host cancellation flag. The [Boa MIT licence](vendor/catpaw-boa-engine/LICENSE-MIT) and [Unlicense](vendor/catpaw-boa-engine/LICENSE-UNLICENSE) are included from [Boa v0.22](https://github.com/boa-dev/boa/tree/v0.22).

The web bindings embed [web-streams-polyfill 4.5.1](https://github.com/MattiasBuelens/web-streams-polyfill) under the [MIT licence](licenses/web-streams-polyfill.txt).

The layout engine uses [Taffy 0.14.0](vendor/taffy) with a local extension for CSS float geometry. Its [MIT licence](vendor/taffy/LICENSE) is included in the source and the packaged dependency notices.

The HTTP/1 client uses [Hyper 1.13.1](vendor/hyper) with a local extension that validates and preserves header name spelling. Its [MIT licence](vendor/hyper/LICENSE) accompanies the source and appears in the portable distribution notices.

The [Boa syntax tree](vendor/catpaw-boa-ast/CATPAW.md) is the corresponding CatPaw 0.22.0 fork. The local copy adds scope relocation for browser setup code. It is available under the [MIT license](vendor/catpaw-boa-ast/LICENSE-MIT) or the [Unlicense](vendor/catpaw-boa-ast/LICENSE-UNLICENSE).

The [Boa garbage collector](vendor/boa_gc/ABOUT.md) is derived from the locked `boa_gc` 0.22.0 release (crate SHA-256 `af82119558ab1002d1978c8459b53a3ebb506177d29a3aca37c07c1777b1d966`). The local copy records whether a handle has ever been a weak key for conservative browser wrapper caching. See the included [MIT license](vendor/boa_gc/LICENSE-MIT) and [Unlicense](vendor/boa_gc/LICENSE-UNLICENSE).

The [Unicode License v3](licenses/Unicode-3.0.txt) covers the ICU4X internationalization components and locale data used by the time-formatting APIs. The locked dependencies include `icu_experimental` and `icu_experimental_data` 0.6.0.

The generated locale catalog uses the Unicode Common Locale Data Repository, version 48.2.0. The [CLDR license](licenses/Unicode-CLDR.txt) covers the code lists, regional preferences, script metadata and currency fraction data. [The generator](packaging/intl_data.py) pins the three input archives.

Localized display names for currencies, date fields and calendars use CLDR 48.2.0, under the same [Unicode license](licenses/Unicode-CLDR.txt). The [data generator](packaging/display_names_data.py) verifies the dates, locale names and numbers archives before writing the compressed tables.

The URL inventory and named comparison include test identifiers from [Web Platform Tests](https://github.com/web-platform-tests/wpt/tree/9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b), including its vendored [Test262 suite](https://github.com/tc39/test262/tree/3bdf15a6e251c469fea90cc613486b84272785a7). See the [WPT license](licenses/Web-Platform-Tests.md) and [Test262 license](licenses/Test262.txt). The published Chrome data comes from [wpt.fyi run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864). Browser outcomes for Crowser and Blood were measured locally.
