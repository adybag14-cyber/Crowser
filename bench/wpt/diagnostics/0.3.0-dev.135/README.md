# Rechecking the 13 changed functional files

These are all files whose pass status changed between the [full dev.133 run](../../0.3.0-dev.133/README.md) and the [full dev.135 run](../../0.3.0-dev.135/README.md). Each was run once more per executable with the original runner, deadlines and test content. Each new invocation selected one file, started its own server and used one worker, with up to two invocations at a time. The full comparison keeps its original outcomes.

Both builds agreed on 9 of 13 isolated reruns, including 6 common passes. Three gains repeated in the same direction. The cache freshness result reversed. Dev.135 passed five of its seven lost files when rerun. A single repeat can identify variable results but cannot establish their cause.

| WPT file | Dev.133 | Dev.135 | Repeat 133 | Repeat 135 | 133 ms | 135 ms |
| --- | --- | --- | --- | --- | ---: | ---: |
| `css/css-shadow/idlharness.html` | pass | deadline | pass | pass | 6499 | 6593 |
| `css/cssom/getComputedStyle-pseudo-with-argument.html` | fail | pass | fail | pass | 85 | 77 |
| `fetch/api/basic/response-null-body.any.worker.html` | pass | fail | pass | pass | 365 | 359 |
| `fetch/api/basic/split-byte-order-mark.any.worker.html` | pass | fail | pass | pass | 1167 | 1165 |
| `fetch/http-cache/freshness.any.html` | fail | pass | pass | fail | 2779 | 2706 |
| `html/cross-origin-embedder-policy/credentialless/iframe-coep-none.https.window.html?5-last` | pass | fail | pass | pass | 1920 | 1833 |
| `html/cross-origin-opener-policy/iframe-popup-unsafe-none-to-unsafe-none.https.html?9-last` | deadline | pass | pass | pass | 10305 | 9180 |
| `html/semantics/embedded-content/media-elements/track/track-element/track-cues-cuechange.html` | pass | fail | fail | fail | 102 | 163 |
| `html/semantics/embedded-content/media-elements/track/track-element/track-cues-enter-exit.html` | pass | fail | fail | fail | 99 | 126 |
| `html/semantics/embedded-content/media-elements/track/track-element/track-cues-enter-seeking.html` | fail | pass | fail | fail | 121 | 102 |
| `html/semantics/links/following-hyperlinks/active-document.window.html` | runner error | pass | runner error | pass | 121 | 94 |
| `shadow-dom/untriaged/html-elements-in-shadow-trees/inert-html-elements/test-001.html` | runner error | pass | runner error | pass | 78 | 83 |
| `xhr/split-byte-order-mark.any.worker.html` | pass | fail | pass | pass | 953 | 931 |

## Executables

- Dev.133 SHA-256 `67f5b4f0d6bc45d25a3b0507b7a0145469d5da2880d9ddec3dbae85f51239095`
- Dev.135 SHA-256 `b0c99a0198a9afaeeabef4c536e7f4ae5f0787f674eb05302bb625b60bc4ad8f`
