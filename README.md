# Crowser

A Rust port of [Blood Browser](https://github.com/context-dot-dev/blood-browser) for headless reading, page automation and screenshots. One native executable runs the CLI and servers. Crowser does not launch Chromium, Node or Blood Browser.

**Status** — The eleven page commands share a Rust page pipeline. Interactive sessions use Rust implementations of the browser protocols and a subset of their commands. Crowser uses CatPaw’s Rust engine libraries for the underlying web platform. This is a behavioural port. It does not reproduce every feature of Blood’s original engine.

[Performance](bench/REPLICATION.md) · [Web Platform Tests](bench/wpt/PROGRESS.md) · [Feature coverage and limits](COVERAGE.md) · [Test instructions](TESTING.md) · [Plan](PLAN.md) · [Work log](WORKLOG.md)

## Independent engine development

[Download the independent 0.3.0-dev.2 preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.2) for Windows, macOS, Linux glibc or musl, or Android CLI on x64 and ARM64. The [engine guide](ENGINE.md) separates its features from the later work on main, including live form validation, image fitting, clipping, CSS counters, text wrapping and focus state. Build from source for those later changes.

The [1,000-pair native repeat for 0.3.0-dev.3](bench/dev/0.3.0-dev.3-repeat.md) used the same inputs as its [100-pair run](bench/dev/0.3.0-dev.3.md). Crowser led Blood on 23 of the 24 comparable jobs. Fresh CLI HTML was inconclusive. Loopback fetch had a narrow lead of 7.137 ms versus 7.337 ms. Both PDF jobs differ in output and are unranked. These numbers are for the locally compiled aa66453 binary on this CPU.

The [native 0.3.0-dev.2 timing run](bench/dev/0.3.0-dev.2.md) on e031853 had 22 clear wins and two inconclusive results over 24 paired jobs against Blood Browser 0.1.1. PDF results were excluded. It used CPU-specific code and 100 alternating pairs for each job.

The [newer full engine run](bench/wpt/0.3.0-dev.3/README.md) on aa66453 passed **11,036 functional files**, **12,985 visual references** and **1,676 crash checks**. That still misses 8,073 functional and 11,080 visual files that Chromium passed. The [cross-version report](bench/wpt/PROGRESS.md) shows gains, losses, white images and areas where Blood also passed.

On the [50,743-file WPT selection](bench/wpt/0.3.0-dev.2/README.md) the native build of the preview passed 10,892 of 21,686 functional files and 12,539 of 27,375 visual references. Chromium passed 18,710 and 23,543. The [earlier independent build](bench/wpt/0.3.0-dev/README.md) passed 10,144 and 11,953. Testing the preview against the 360 upstream automation cases reproduced the same [222 passes](bench/dev/0.3.0-dev.2-protocol.json) as 0.2.2.

## Download Crowser 0.2.2

[Get a release archive](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.2.2) for Windows, macOS, Linux with glibc, Linux with musl or Android. Each comes in x64 and ARM64. Android support is for the command line. The [download guide](packaging/README.md) includes checksum verification, runtime checks and platform limits.

Unpack the archive and run `crowser version` or `.\crowser.exe version`. Add the unpacked directory to PATH to run the examples below. These experimental packages use portable CPU settings and have no publisher signature.

0.2.2 fixes repeated constructor access inside loops, defers more browser setup, corrects editing inheritance and uses mimalloc on Linux. The downloadable archives include earlier measurements for reference. Current reports live on the [port branch](https://github.com/adybag14-cyber/Crowser/tree/port/rust-browser/bench).

0.2.1 added local and same-origin web fonts in captures, CSS imports, partial CSS Typed OM, matrix and point geometry, and deferred loading of script interfaces. The [coverage notes](COVERAGE.md) describe the supported subset.

0.2.0 added a 2D offscreen canvas in pages and dedicated workers, same-origin frame snapshots, an optional local certificate authority bundle and changes to loading, visibility checks and encoding. Set `CROWSER_EXTRA_CA_CERTS` to the path of a trusted PEM file before starting the browser to extend its root store. See [the engine notes](vendor/README.md) and [the Web Platform Tests comparison method](tests/wpt/README.md).

## Validation

Crowser 0.2.2 matched the released Blood CLI on all 364 extraction inputs. The full set of CDP, Puppeteer and Playwright checks passed 222 of 360 cases with Crowser and 345 with Blood. Review the [individual outcomes](bench/protocol-results.json) for the operations you rely on. The [coverage notes](COVERAGE.md) also describe JavaScript, graphics and isolation limits.

### 0.2.2 speed against Blood Browser 0.1.1

The native Linux x64 build led on **23 of 24 comparable jobs** in a 1,000-pair repeat on this machine. The one inconclusive result was a fresh CLI fetching HTML over loopback. The measured medians were 5.960 ms for Crowser and 5.993 ms for Blood. The 95% interval for the ratio was 0.979–1.033.

Each cell below shows **Crowser wins / Blood wins / inconclusive** out of 12 comparable jobs. The initial trial used 100 measured pairs per job. A separate repeat ran every native job with 1,000 pairs after four comparisons were inconclusive. PDF is timed separately because the two programs produce different documents.

| Linux x64 build | Pairs per job | Fresh CLI | Resident HTTP |
| --- | ---: | ---: | ---: |
| [Local, native CPU](bench/RESULTS.md) | 100 | 9 / 0 / 3 | 11 / 0 / 1 |
| [Local, native CPU repeat](bench/REPLICATION.md) | 1,000 | 11 / 0 / 1 | 12 / 0 / 0 |
| [Download, glibc](bench/GNU.md) | 100 | 6 / 0 / 6 | 10 / 0 / 2 |
| [Download, static musl](bench/PORTABLE.md) | 100 | 12 / 0 / 0 | 8 / 0 / 4 |

The previous release trailed Blood on the resident 200-node JS job. Crowser led in both native 0.2.2 trials. In the larger run the median was 3.941 ms versus 4.758 ms. The [five-burst memory check](bench/memory/README.md) also shows a cost. Four native page workers retained 63.4 MiB after the bursts, versus 37.4 MiB on 0.2.1. Results are specific to these inputs, machine and compiler settings.

### 0.2.2 standards coverage

Crowser is well below Chromium on functional and visual coverage. The [paired WPT report](bench/wpt/README.md) uses Blood’s pinned selection of 50,743 files, including every error and timeout. This is a local subset of Web Platform Tests.

| Group | Crowser 0.2.2 | Blood 0.1.1 | Chromium |
| --- | ---: | ---: | ---: |
| Functional | 8,005 / 21,686 (36.9%) | 14,883 (68.6%) | 18,710 (86.3%) |
| Visual | 9,984 / 27,375 (36.5%) | 17,768 (64.9%) | 23,543 (86.0%) |
| Crash checks | 1,676 / 1,682 (99.6%) | 1,682 (100%) | 1,641 (97.6%) |

Crash checks only require an image. Visual matches include entirely white pages. Compared to 0.2.1, the port gained 200 functional passes overall, had identical visual passes and lost one crash pass. It matched Chromium's 292 passes on the 298 WOFF2 visual tests, with 291 of the same files passing. See [the directory results](bench/wpt/0.2.2/summary.json) and [a changed rendering example](tests/wpt/README.md#checking-a-changed-visual-result).

## Build

Use Rust 1.99 and a native C/C++ toolchain. Run Cargo from the repository directory so it reads [the CPU setting](.cargo/config.toml).

```sh
cargo build --locked --release -j 2
./target/release/crowser version
```

On Windows with MinGW-w64 installed and its `bin` directory first in PATH, use a matching Rust host toolchain.

```powershell
rustup toolchain install 1.99.1-x86_64-pc-windows-gnu --profile minimal
cargo +1.99.1-x86_64-pc-windows-gnu build --locked --release --jobs 2
.\target\release\crowser.exe version
```

The [release profile](Cargo.toml) uses optimisation level 3, fat LTO, one codegen unit and aborting panics. `target-cpu=native` enables instructions on the build CPU. Rebuild for another machine if its CPU features differ. The final link is expensive. For development use `cargo build`.

## Read a page

The examples below use `crowser` on PATH. Substitute the binary path above to run from the checkout.

```sh
crowser markdown --html '<h1>Shop</h1><p>New <b>tea</b></p>'
crowser render --outputs html,text,markdown --html '<h1>Draft</h1>' \
  --selector h1 --actions '[{"evaluate":"document.querySelector(\"h1\").textContent=\"Final\""}]'
crowser extract https://shop.example/ --html '<li><a href="/mint">Mint</a><b>4</b></li>' \
  --spec '{"items":{"selector":"li","all":true,"fields":{"name":"a","price":{"selector":"b","type":"number"},"url":{"selector":"a","attr":"href","absolute":true}}}}'
crowser eval --html '<title>Menu</title>' --script 'Promise.resolve(document.title)'
crowser text -j 2 data:text/plain,North data:text/plain,South
```

| Command | Output |
| --- | --- |
| `html`, `text`, `markdown` | Serialised DOM, visible text or Markdown |
| `links`, `metadata` | Destinations, page metadata, JSON-LD and microdata |
| `tables` | Expanded rows as JSON or `--format csv` |
| `extract` | Nested fields selected by CSS, with attribute, regex and numeric conversions |
| `eval`, `evaluate` | JSON result of the caller’s page script |
| `screenshot`, `pdf` | PNG, JPEG or a paginated PDF |
| `render` | Multiple outputs from one document, with the optional data script last |

Use `--json` to wrap the output with its URL, status, title and notes. `--timings` adds microsecond stage measurements. Multiple URLs give ordered JSON Lines, or use `-o 'page-{n}.html'` to write one file per input. See `crowser help`, `crowser reference` and `crowser serve --help`.

## Capture

```sh
crowser screenshot --html '<h1>Menu</h1>' --viewport 800x480 --scale 2 -o menu.png
crowser screenshot --html '<article>Mint</article>' --selector article --format jpeg -o mint.jpg
crowser pdf --html '<h1>Receipt</h1><p>Mint £4</p>' --paper A4 --header-footer -o receipt.pdf
```

### Local Windows demo

From the checkout, run the built-in [tea counter](examples/shop.html) through two button clicks and capture the resulting document.

```powershell
$page = [Uri]::new((Resolve-Path .\examples\shop.html).Path).AbsoluteUri
$actions = '[{"click":"#add"},{"click":"#add"}]'
.\target\release\crowser.exe text $page --actions $actions --selector '#count'
.\target\release\crowser.exe screenshot $page --actions $actions --viewport 640x420 -o shop.png
```

Both the returned text and the screenshot should show `2 cups`.

## Automate

Start one of these modes at a time or give each a distinct `--port`.

```sh
crowser serve --workers 4
crowser serve --cdp --webdriver
crowser mcp --tools goto,tree,markdown,screenshot
crowser serve --mcp
```

For HTTP jobs, send a request to the first mode. The service provides `/ready`, `/health`, `/metrics` and `/openapi.json`.

```sh
curl -sS http://127.0.0.1:9222/v1/text -H 'Content-Type: application/json' \
  -d '{"html":"<p>Tea</p>","json":true}'
```

For Playwright, connect to the CDP mode. The client is the only part of this example that needs Node.

```js
import { chromium } from 'playwright-core';
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222');
const page = await browser.newPage();
await page.goto('data:text/html,<title>Menu</title><h1>Mint</h1>');
console.log(await page.title());
await page.screenshot({path: 'mint.png'});
await browser.close();
```

Puppeteer can use `connect({browserURL:'http://127.0.0.1:9222'})`. Selenium can use `webdriver.Remote` with Chrome options against the WebDriver endpoint. The [client tests](tests/clients.mjs) and [Selenium example](tests/selenium_client.py) show the actual operations checked.

Saved scripts run as async function bodies in a separate JS environment. They see the `page` tools. Only code passed to `page.evaluate` runs inside the document.

```sh
crowser run examples/read.js
crowser agent --no-llm --task '!6 * 7'
```

`agent` also accepts slash commands interactively. To use a model, choose `--provider` and `--model` explicitly. The model receives the prompt and tool results. Model-selected actions are restricted by default. Only enable `--allow-actions` on trusted jobs. Custom provider URLs use `CROWSER_AGENT_API_KEY` so they do not inherit another service’s key.

## Boundaries

Treat this as experimental browser software. Run untrusted input in a disposable environment without personal data, credentials or access to a sensitive network. Keep the server on loopback. HTTP and WebSockets are plaintext. Set `CROWSER_TOKEN` or use `--token-file` for authentication. An authenticated listener denies private destinations by default. MCP and agent traffic require an explicit `--allow-private-networks` for local sites. Use that flag only for trusted fixtures.

CLI pages can read local files. HTTP page jobs cannot. Browser process limits and the current isolation model are described in [COVERAGE.md](COVERAGE.md). See [NOTICE.md](NOTICE.md) for the upstream licence, adapted material and dependencies.
