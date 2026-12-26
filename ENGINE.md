# Independent engine development

The 0.3.0 development branch continues the Rust port. Its browser implementation is independent of Chromium. The older [0.2.2 release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.2.2) remains the published binary. The code below is newer than that download.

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

## Reproduce targeted checks

Run from the repository root with the environment described in [TESTING.md](TESTING.md). The paint and font tests require Pillow. The font test reads three resources from the [pinned WPT lab](tests/wpt/README.md).

```sh
cargo test --locked
cargo build --locked --release
export CROWSER="$PWD/target/release/crowser"
python3 tests/encoding.py "$CROWSER"
python3 tests/service_workers.py "$CROWSER"
python3 tests/paint_assets.py "$CROWSER"
python3 tests/fonts.py "$CROWSER" "$TESTROOT/suite"
```

The comparison uses normal browser APIs and a fixed selection of WPT files. Chromium and Blood are separate comparison programs. Crowser never reads expected images, test answers or other browser results. Changing a test inventory or dropping failures cannot establish parity. Only count a full comparison after verifying every ID and both sides of each pair.
