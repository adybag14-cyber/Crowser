# Crowser downloads

[Preview 0.3.0-dev.33](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.33) packages cb76b14. It adds network iframe embedding checks missing from dev.26. Use trusted pages in isolation. Nine packages passed the [original build](https://github.com/adybag14-cyber/Crowser/actions/runs/52039253018). The Apple silicon job and the [native retry](https://github.com/adybag14-cyber/Crowser/actions/runs/52040850392) were cancelled while queued. The [Intel Mac cross-build](https://github.com/adybag14-cyber/Crowser/actions/runs/52041754819) verified ARM64 Mach-O and the linker signature. Native Apple silicon execution is unverified. Both [Android API 28 runtime checks](https://github.com/adybag14-cyber/Crowser/actions/runs/52040886706) passed with the original artifacts. We verified all ten public archives and SHA256SUMS against the local files and the Git tag. For the preview, substitute 0.3.0-dev.33 in the example commands below and use its checksum file.

## Stable 0.2.2

The [GitHub release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.2.2) has ten archives. Choose the operating system and processor of the machine where Crowser will run. Intel and AMD desktop PCs usually use x64. Apple silicon uses arm64.

| Build | CPU | Runtime checks |
| --- | --- | --- |
| Windows MSVC | x64 and arm64 | On matching Windows runners with the C runtime statically linked |
| macOS | x64 and arm64 | On Intel and Apple silicon macOS 15 runners |
| Linux GNU | x64 and arm64 | Ubuntu 22.04 on both CPUs. Use the musl build if glibc 2.35 is unavailable |
| Linux musl | x64 and arm64 | Static binaries on Ubuntu 24.04. Additional x64 verification on Ubuntu 20.04 |
| Android NDK | x64 and arm64 | API 26 build target. Command-line execution with the API 28 linker and Bionic on Linux hosts of each CPU type |

Android packages contain a command-line executable for an environment that allows native programs. There is no APK, phone UI, iOS package or physical device test. No release binary has a publisher signature or macOS notarization. Linux uses mimalloc on both glibc and musl. The portable builds override the repository’s CPU-specific flag while keeping the optimised release profile.

## Check and run

Download the archive and SHA256SUMS from the same release. Compare the SHA-256 digest with the line naming your archive. On Windows PowerShell, run the following from the download directory.

```powershell
$name = 'crowser-0.2.2-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $name).Hash
if ((Get-Content -LiteralPath SHA256SUMS) -notcontains "$hash  $name") { throw 'Digest mismatch' }
Expand-Archive -LiteralPath $name -DestinationPath .
.\crowser-0.2.2-windows-x64\crowser.exe version
```

On Linux, using the static x64 example, run these commands from the download directory.

```sh
grep '  crowser-0.2.2-linux-musl-x64.tar.gz$' SHA256SUMS | sha256sum -c - &&
tar -xzf crowser-0.2.2-linux-musl-x64.tar.gz &&
./crowser-0.2.2-linux-musl-x64/crowser markdown --html '<h1>Ready</h1>'
```

On macOS, select macos-arm64 or macos-x64 and use `shasum -a 256 -c -` in place of `sha256sum -c -`. Each archive contains BUILD.json with the exact source, compiler, build flags, platform, test type and executable digest.

## Release evidence

The [packaging workflow](../.github/workflows/platforms.yml) uses Rust 1.99.1. The eight desktop builds check the version, Markdown extraction, JavaScript DOM mutation, typed CSS, matrix operations, structured cloning, image construction and PNG capture. Android builds receive ELF checks and run under the Android linker with libraries from checksum-verified API 28 system images.

The [archive verifier](verify.py) checks target, source, required notices, executable bits, binary architecture and checksums before writing SHA256SUMS. The [upload check](check_upload.py) compares every filename, size and SHA-256 digest against the GitHub API and checks the published tag. To repeat these checks from the repository with Python 3.12, Git and the GitHub CLI, use the commands below while the original workflow artifacts remain available. For published downloads the archive hashes remain available in SHA256SUMS after workflow artifacts expire.

```sh
REV=$(git rev-list -n 1 v0.2.2)
RUN=$(gh run list --commit "$REV" --status success --json databaseId --jq '.[0].databaseId')
gh run download "$RUN" --dir dist/0.2.2
python3 packaging/verify.py dist/0.2.2 "$REV" --version 0.2.2
python3 packaging/check_upload.py dist/0.2.2 "$REV" --version 0.2.2
```

Run the last command with `--draft` to check assets before publication. The git tag points to the revision used to compile the programs. Benchmark reports, lab scripts and subsequent documentation are maintained on [main](https://github.com/adybag14-cyber/Crowser/tree/main).

## Retrying an unavailable macOS ARM64 runner

The [Apple silicon retry workflow](../.github/workflows/macos-retry.yml) takes the original full Git revision and runner image. Both native runner choices use the same target and run the command, DOM and screenshot checks. A separately supported Intel host builds the Apple silicon target with the macOS SDK and checks the architecture, executable type, linked system library and ad hoc linker signature. Its BUILD.json records that validation mode. Such a cross-build has no Apple silicon execution result.

Keep the exact checked-out revision for the release. Verify every archive with `packaging/verify.py`, including any separately retried artifact, and compare all remote digests after upload. The earlier [Android verification workflow](../.github/workflows/android-cli.yml) can consume both Android artifacts from the main build when the job matrix stops before running its Bionic tests.

## 0.3.0-dev.3 preview

[The ten packages](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.3) identify aa66453307152c0e1f6c3ccbd703f9abcf0fd964 in BUILD.json. Nine come from [the main build](https://github.com/adybag14-cyber/Crowser/actions/runs/51970692779). Both [Android API 28 runtime checks](https://github.com/adybag14-cyber/Crowser/actions/runs/51972684864) passed separately. The macOS ARM64 job and [a native retry](https://github.com/adybag14-cyber/Crowser/actions/runs/51972824185) were canceled before a runner became available. The [successful cross-build](https://github.com/adybag14-cyber/Crowser/actions/runs/51974031096) used Intel macOS with the Apple silicon target. Binary validation passed, but the new Mac ARM64 executable has not run on an ARM64 Mac. The [earlier preview](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.0-dev.2) includes a natively exercised Apple silicon build.

The Windows x64 and Linux musl x64 downloads were also run locally. The Windows check exercised constraints and focus on a moved element. The musl checks included Selenium, BiDi, fonts, clipping, image fitting, automation and worker recovery.
