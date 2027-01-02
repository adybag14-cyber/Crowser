# Crowser downloads

## 0.3.4

The [0.3.4 release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.4) includes ten platform archives. Choose the operating system and processor of the machine where Crowser will run. Intel and AMD desktop PCs usually use x64. Apple silicon uses arm64.

| Build | CPU | Runtime checks |
| --- | --- | --- |
| Windows MSVC | x64 and arm64 | On matching Windows runners with the C runtime statically linked |
| macOS | x64 and arm64 | Intel and Apple silicon runners |
| Linux GNU | x64 and arm64 | Ubuntu 22.04 on both CPUs. Use the musl build if glibc 2.35 is unavailable |
| Linux musl | x64 and arm64 | Static binaries on Ubuntu 24.04. Additional x64 verification on Ubuntu 20.04 |
| Android NDK | x64 and arm64 | API 26 build target. Command-line execution with the API 28 linker and Bionic on Linux hosts of each CPU type |

Android packages contain a command-line executable for an environment that allows native programs. There is no APK, phone UI, iOS package or physical device test. No release binary has a publisher signature or macOS notarization. Linux uses mimalloc on both glibc and musl. The portable builds override the repository’s CPU-specific flag while keeping the optimised release profile.

## Check and run

Download the archive and SHA256SUMS from the same release. Compare the SHA-256 digest with the line naming your archive. On Windows PowerShell, run the following from the download directory.

```powershell
$name = 'crowser-0.3.4-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $name).Hash
if ((Get-Content -LiteralPath SHA256SUMS) -notcontains "$hash  $name") { throw 'Digest mismatch' }
Expand-Archive -LiteralPath $name -DestinationPath .
.\crowser-0.3.4-windows-x64\crowser.exe version
```

On Linux, using the static x64 example, run these commands from the download directory.

```sh
grep '  crowser-0.3.4-linux-musl-x64.tar.gz$' SHA256SUMS | sha256sum -c - &&
tar -xzf crowser-0.3.4-linux-musl-x64.tar.gz &&
./crowser-0.3.4-linux-musl-x64/crowser markdown --html '<h1>Ready</h1>'
```

On macOS, select macos-arm64 or macos-x64 and use `shasum -a 256 -c -` in place of `sha256sum -c -`. Each archive contains BUILD.json with the exact source, compiler, build flags, platform, test type and executable digest.

## 0.3.4 release evidence

[All twelve build and test jobs](https://github.com/adybag14-cyber/Crowser/actions/runs/53256656709) passed at [edec019](https://github.com/adybag14-cyber/Crowser/commit/edec01903dc04e82b153fdcb1849a5e97c74c415). The release tag identifies the build source. The later report commits on main contain the measurements and download receipts. Both Mac architectures ran native checks including Han text. Android x64 and ARM64 ran the command-line tests against Bionic.

The [package records](../bench/dev/0.3.4-downloads.json) include the target, compiler, CPU flags, build commit, executable digest and archive digest for each program. The [SHA256SUMS](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.4/SHA256SUMS) manifest has SHA-256 `052e4dac5901b746d34b92ee3ba2317666ff12a19aacb7697c84fae05b785259`.

We checked the [Windows](../bench/js/0.3.4/portable-windows-x64.json) and [Linux musl](../bench/js/0.3.4/portable-linux-musl-x64.json) x64 executables on 27 JavaScript results, 12,000 complete rows and 921,600 pixels each. The [Linux musl timing report](../bench/js/0.3.4/linux-musl-x64/README.md) uses the executable in the archive. The [HTML parser report](../bench/wpt/0.3.4/PARSER.md) compares the same package against the corresponding 0.3.3 package and the Blood release.

Verify the public downloads from the repository root using a fresh directory. This compares every file to both the public manifest and GitHub's asset digest.

```sh
rev=$(git rev-list -n 1 v0.3.4)
gh release download v0.3.4 --dir dist/public-0.3.4
(cd dist/public-0.3.4 && sha256sum --check SHA256SUMS)
python3 -B packaging/check_upload.py dist/public-0.3.4 "$rev" --version 0.3.4
node bench/js/portable_check.mjs bench/js/0.3.4/portable-windows-x64.json bench/js/0.3.4/portable-linux-musl-x64.json
```

While workflow artifacts are available, use their per-archive checksum files to verify the package structure and compare the build records with the records on main.

```sh
gh run download 53256656709 --dir dist/workflow-0.3.4
python3 -B packaging/verify.py dist/workflow-0.3.4 "$(git rev-list -n 1 v0.3.4)" --version 0.3.4 --record bench/dev/0.3.4-downloads.json
```

## 0.3.3 release evidence

[All twelve CI jobs](https://github.com/adybag14-cyber/Crowser/actions/runs/53232562592) passed at `b69be15`, including native macOS and Android Bionic checks on both architectures. The ten [archive and executable digests](../bench/dev/0.3.3-downloads.json) were checked with [`verify.py`](verify.py). [`check_upload.py`](check_upload.py) verified all eleven public assets and the tag. The downloaded [SHA256SUMS](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.3/SHA256SUMS) matched the local manifest.

The packaged [Windows](../bench/js/0.3.3/portable-windows-x64.json) and [Linux musl](../bench/js/0.3.3/portable-linux-musl-x64.json) x64 executables each passed 27 results, 12,000 row checks and 921,600 pixel comparisons.

## 0.3.2 release evidence

The [release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.2) points to [23b2f0f](https://github.com/adybag14-cyber/Crowser/commit/23b2f0f3920b19f13a2291154015513b95ece7c7). The [main build](https://github.com/adybag14-cyber/Crowser/actions/runs/52836444484) produced nine archives. GitHub cancelled its Apple silicon job in the runner queue. A [native Apple silicon retry](https://github.com/adybag14-cyber/Crowser/actions/runs/52838304546) supplied the tenth archive. The separate [Android runtime checks](https://github.com/adybag14-cyber/Crowser/actions/runs/52838942904) passed on x64 and ARM64 using the two original Android archives. All three workflows used the same source revision.

The [package records](../bench/dev/0.3.2-downloads.json) contain the target, source, compiler, flags, executable size and both SHA-256 digests for every build. The [published manifest](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.2/SHA256SUMS) has SHA-256 `a7c5cb6e9f9f3200c7a1ba791c6f28c82e7b15b7884f3f86af84ec48f6777872`. Every remote filename, size and digest matched the local package before and after publication. Both native Mac jobs passed the Chinese font fallback check. See [the Windows and Linux rendering comparison](../bench/js/0.3.2/PORTABLE.md).

To reproduce the archive verification from the repository, use Python 3.12, Git and the GitHub CLI. The workflow artifacts are retained for seven days. After expiry, published downloads can still be checked against SHA256SUMS and the retained build records.

```sh
REV=$(git rev-list -n 1 v0.3.2)
gh run download 52836444484 --dir dist/0.3.2
gh run download 52838304546 --name crowser-macos-arm64 --dir dist/0.3.2/crowser-macos-arm64
python3 packaging/verify.py dist/0.3.2 "$REV" --version 0.3.2 --record bench/dev/0.3.2-downloads.json
python3 packaging/check_upload.py dist/0.3.2 "$REV" --version 0.3.2
```

## 0.3.1 release evidence

The [main workflow](https://github.com/adybag14-cyber/Crowser/actions/runs/52581903405) produced nine archives. The first Apple silicon runner was unavailable. The [native macOS ARM64 retry](https://github.com/adybag14-cyber/Crowser/actions/runs/52584674012) and the [two Android runtime jobs](https://github.com/adybag14-cyber/Crowser/actions/runs/52584689426) passed for [bd005ab](https://github.com/adybag14-cyber/Crowser/commit/bd005ab2f24b6c761b5279341513ce72752b49a9). The release uses the native Apple silicon binary. The Intel-hosted ARM64 fallback was stopped once a native runner started.

The [ten package records](../bench/dev/0.3.1-downloads.json) identify the compiler, architecture, flags, source commit and binary digest. The [published SHA256SUMS](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.1/SHA256SUMS) file has SHA-256 `34d67f0a276a19c1b96775c522a0f5e8b79c602e601d3c4a58dad06646a3a0a9`. Windows and Linux checks include [full list responses and pixel comparisons](../bench/js/0.3.1/PORTABLE.md). The Linux musl build passed 356/360 [client cases](../bench/dev/0.3.1-musl-protocol.json) by default and 359/360 with explicit file access.

## Previous 0.3.1-dev.16 preview

[Get the preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.1-dev.16) for x64 or ARM64 on Windows, macOS, Linux GNU, Linux musl or Android. The platform table above also applies to this preview. Use the version from your archive in the commands.

All 12 jobs in [the portable workflow](https://github.com/adybag14-cyber/Crowser/actions/runs/52562842022) passed at [71e26cd](https://github.com/adybag14-cyber/Crowser/commit/71e26cdd3c886f165eb8789c1d81e5cd51a29514). Each desktop package passed a local CLI check that returns a complete 3,000-row JavaScript result. Windows x64 and Linux musl x64 also passed the [three-input rendering checks](../bench/js/0.3.1-dev.16/PORTABLE.md). Android verification used the API 28 Bionic linker on Linux hosts. It does not cover a physical device.

The [SHA256SUMS](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.1-dev.16/SHA256SUMS) file has SHA-256 `da3e4aa99368b871bb10d538eb9c57ab812e4ce12d8564cad11b95ecb0ea7335`. The archives are unsigned. Use trusted content in isolation.

## 0.3.0 release evidence

[Workflow 52413597289](https://github.com/adybag14-cyber/Crowser/actions/runs/52413597289) completed all ten archive jobs and both Bionic runs for [4865f40](https://github.com/adybag14-cyber/Crowser/commit/4865f40ccf38f4ac743affdcefbc20fcd239fff4). All ten platform identifiers, architectures, source revisions, license inventories and SHA-256 digests were verified. The SHA-256 of the [combined checksum file](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.0/SHA256SUMS) is `e8dd1fb9715350039e9f0bc9df71675aef37e61cefc5632534c431ea581e3699`. The first preflight workflow at fb2153d was superseded before publication.

Both x64 Linux downloads passed all 49 Blood smoke tests and agreed with Blood on all 364 extraction inputs. Each engine met 359 of the original expectations. The Windows x64 download passed the direct CDP, Playwright, Puppeteer and MCP checks locally. See [Linux x64 package timings](../bench/dev/0.3.0-portable.md) for measurements on the actual distributions.

The [packaging workflow](../.github/workflows/platforms.yml) uses Rust 1.99.1. The eight desktop builds check the version, Markdown extraction, JavaScript DOM mutation, typed CSS, matrix operations, structured cloning, image construction and PNG capture. Android builds receive ELF checks and run under the Android linker with libraries from checksum-verified API 28 system images.

The [archive verifier](verify.py) checks target, source, required notices, executable bits, binary architecture and checksums before writing SHA256SUMS. The [upload check](check_upload.py) compares every filename, size and SHA-256 digest against the GitHub API and checks the published tag. To repeat these checks from the repository with Python 3.12, Git and the GitHub CLI, use the commands below while the original workflow artifacts remain available. For published downloads the archive hashes remain available in SHA256SUMS after workflow artifacts expire.

```sh
REV=$(git rev-list -n 1 v0.3.0)
RUN=$(gh run list --workflow platforms.yml --commit "$REV" --status success --json databaseId --jq '.[0].databaseId')
gh run download "$RUN" --dir dist/0.3.0
python3 packaging/verify.py dist/0.3.0 "$REV" --version 0.3.0
python3 packaging/check_upload.py dist/0.3.0 "$REV" --version 0.3.0
```

Run the last command with `--draft` to check assets before publication. The git tag points to the revision used to compile the programs. Benchmark reports, lab scripts and subsequent documentation are maintained on [main](https://github.com/adybag14-cyber/Crowser/tree/main).

## Retrying an unavailable macOS ARM64 runner

The [Apple silicon retry workflow](../.github/workflows/macos-retry.yml) takes the original full Git revision and runner image. Both native runner choices use the same target and run the command, DOM and screenshot checks. A separately supported Intel host builds the Apple silicon target with the macOS SDK and checks the architecture, executable type, linked system library and ad hoc linker signature. Its BUILD.json records that validation mode. Such a cross-build has no Apple silicon execution result.

Keep the exact checked-out revision for the release. Verify every archive with `packaging/verify.py`, including any separately retried artifact, and compare all remote digests after upload. The earlier [Android verification workflow](../.github/workflows/android-cli.yml) can consume both Android artifacts from the main build when the job matrix stops before running its Bionic tests.

## Prior builds

[Preview 0.3.0-dev.135](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.135) packages [6942aa0](https://github.com/adybag14-cyber/Crowser/commit/6942aa028377f062368e60b0ce3ef07164153718). The [portable workflow](https://github.com/adybag14-cyber/Crowser/actions/runs/52216855226) passed all ten package jobs and both Android Bionic checks. Each desktop archive ran on the corresponding processor. The Android targets are CLI builds for API 26 and later. Test coverage uses the API 28 linker and libraries on Linux. No physical phones were tested.

The [checksum manifest](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.0-dev.135/SHA256SUMS) and all ten uploaded digests matched local verification before and after publication. The tag resolves to the build commit. For the preview, substitute 0.3.0-dev.135 in the example commands below. Use trusted content in isolation.

SHA-256 of the published manifest is `855806869c643916947ef3dac05a72ca18d8fe518994deaee7d9d09445edad65`. The portable archives use generic CPU targets. The [native WPT report](../bench/wpt/0.3.0-dev.135/README.md) and [speed measurements](../bench/dev/0.3.0-dev.135-repeat.md) use the same source with a machine-specific executable.

[Previous preview dev.133](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.133) packages 6a9031c and passed its own [portable checks](https://github.com/adybag14-cyber/Crowser/actions/runs/52206926175).

[Previous preview dev.116](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.116) packages a4e483a and passed its own [portable checks](https://github.com/adybag14-cyber/Crowser/actions/runs/52182910587).

[Previous preview dev.98](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.98) packages 271616b and passed its own [portable checks](https://github.com/adybag14-cyber/Crowser/actions/runs/52162974172).

[Earlier preview dev.85](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.85) packages 1454fd5 and passed its own [portable builds](https://github.com/adybag14-cyber/Crowser/actions/runs/52142535714).

[Earlier preview dev.40](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.40) packages 384899b and passed its own [portable builds](https://github.com/adybag14-cyber/Crowser/actions/runs/52045935901).

The older dev.33 Mac ARM64 build was cross-compiled and lacked a native Apple silicon run. Dev.26 lacks enforcement for frame-ancestors and X-Frame-Options. Dev.17 also lacks a required Fetch redirect check.

The previous [0.2.2 release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.2.2) also packaged ten targets.

## 0.3.0-dev.3 preview

[The ten packages](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.3) identify aa66453307152c0e1f6c3ccbd703f9abcf0fd964 in BUILD.json. Nine come from [the main build](https://github.com/adybag14-cyber/Crowser/actions/runs/51970692779). Both [Android API 28 runtime checks](https://github.com/adybag14-cyber/Crowser/actions/runs/51972684864) passed separately. The macOS ARM64 job and [a native retry](https://github.com/adybag14-cyber/Crowser/actions/runs/51972824185) were canceled before a runner became available. The [successful cross-build](https://github.com/adybag14-cyber/Crowser/actions/runs/51974031096) used Intel macOS with the Apple silicon target. Binary validation passed, but the new Mac ARM64 executable has not run on an ARM64 Mac. The [earlier preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.2) includes a natively exercised Apple silicon build.

The Windows x64 and Linux musl x64 downloads were also run locally. The Windows check exercised constraints and focus on a moved element. The musl checks included Selenium, BiDi, fonts, clipping, image fitting, automation and worker recovery.
