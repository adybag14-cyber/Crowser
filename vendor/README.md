# Local browser component patches

The directories here contain the Rust source from CatPaw 0.2.1 on crates.io, [source revision cab8c99c](https://github.com/KernelErr/CatPaw/tree/cab8c99cbb381b4f2c8d32667072abcb21114c59). Each includes its MIT licence. The manifests select the library targets. The upstream test programs and workspace-only manifest metadata are omitted. Generated Web IDL glue comes from the same published crate.

Cargo uses local path overrides so these changes apply to the engine and its callers consistently.

- `catpaw-engine` reuses a process-local asynchronous executor across new network clients. Page state, storage and client cookies stay separate. A document-start hook installs page extensions without inserting a script into page markup. On frame load a same-origin HTML document can be read through an inert DOM copy. Sandboxed and cross-origin frames are excluded. Changes in the copy do not mutate the other realm.
- `catpaw-bindings-boa` installs Web IDL interfaces on demand, retaining canonical constructors and prototypes within each realm. It adds a 2D offscreen canvas backed by the existing raster engine in windows and workers. The initial constructor descriptors, some canvas context options and transfers differ from Chromium.
- `catpaw-net` builds the certificate configuration once, with a fresh resumption store for each client. `CROWSER_EXTRA_CA_CERTS` takes a local PEM path at process startup. This adds explicit trust anchors while keeping certificate chain and hostname checks. Invalid CA files are errors.

These patches are part of Crowser’s build and must be reviewed when updating CatPaw. The other dependencies are locked registry packages.

The independent development build also patches three additional CatPaw 0.2.1 crates from the same source revision.

- `catpaw-web` carries encoding and form navigation, streaming, worker ports, image and font loading and the DOM, CSSOM, SVG and canvas APIs. The static SVG renderer uses resvg and disables subdocument resource resolvers.
- `catpaw-layout` resolves natural image sizes and projected 2D geometry. Hit tests and client rectangles use the transform while layout dimensions stay untransformed.
- `catpaw-paint` implements compositing, shadows, patterns and clipped image draws for canvas, and CSS background layers and group compositing for document capture. Radial gradient sizing and complex 3D transformations remain approximate.

In 0.2.1 the bindings also defer the clone algorithm and attach stream, table, form and media helpers at first use. The new [typed CSS and geometry bindings](catpaw-bindings-boa/src/typed.rs) have document-local caches. Their scripts use the same CSS declarations as the existing CSSOM. Font loading, font decoding limits and stylesheet imports live in the application layer.

In 0.2.2 newly created built-in values are cached in the owning realm instead of overwriting a live accessor during its own getter. Viewport, editing, CSS namespace and visibility helpers initialize when requested. Ordinary pages get their dimensions from the engine configuration. Interactive sessions and explicitly emulated media still receive the document-start override script.
