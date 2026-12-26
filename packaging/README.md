# Crowser 0.2.0 downloads

The [GitHub release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.2.0) has ten archives. Choose the operating system and processor of the machine where Crowser will run. Intel and AMD desktop PCs usually use x64. Apple silicon uses arm64.

| Build | CPU | Runtime checks |
| --- | --- | --- |
| Windows MSVC | x64 and arm64 | On matching Windows runners with the C runtime statically linked |
| macOS | x64 and arm64 | On Intel and Apple silicon macOS 15 runners |
| Linux GNU | x64 and arm64 | Ubuntu 22.04 on both CPUs. Use the musl build if glibc 2.35 is unavailable |
| Linux musl | x64 and arm64 | Static binaries on Ubuntu 24.04. Additional x64 verification on Ubuntu 20.04 |
| Android NDK | x64 and arm64 | API 26 build target. Command-line execution with the API 28 linker and Bionic on Linux hosts of each CPU type |

Android packages contain a command-line executable for an environment that allows native programs. There is no APK, phone UI, iOS package or physical device test. No release binary has a publisher signature or macOS notarization. The portable builds override the repository’s CPU-specific flag while keeping the optimised release profile.

## Check and run

Download the archive and SHA256SUMS from the same release. Compare the SHA-256 digest with the line naming your archive. On Windows PowerShell, run the following from the download directory.

```powershell
$name = 'crowser-0.2.0-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $name).Hash
if ((Get-Content -LiteralPath SHA256SUMS) -notcontains "$hash  $name") { throw 'Digest mismatch' }
Expand-Archive -LiteralPath $name -DestinationPath .
.\crowser-0.2.0-windows-x64\crowser.exe version
```

On Linux, using the static x64 example, run these commands from the download directory.

```sh
grep '  crowser-0.2.0-linux-musl-x64.tar.gz$' SHA256SUMS | sha256sum -c - &&
tar -xzf crowser-0.2.0-linux-musl-x64.tar.gz &&
./crowser-0.2.0-linux-musl-x64/crowser markdown --html '<h1>Ready</h1>'
```

On macOS, select macos-arm64 or macos-x64 and use `shasum -a 256 -c -` in place of `sha256sum -c -`. Each archive contains BUILD.json with the exact source, compiler, build flags, platform, test type and executable digest.

## Release evidence

The [packaging workflow](../.github/workflows/platforms.yml) built [628f68c](https://github.com/adybag14-cyber/Crowser/actions/runs/51919614316) with Rust 1.99.1. The jobs run the version command, Markdown extraction, JavaScript DOM mutation and PNG smoke checks on the eight desktop binaries. Android builds receive ELF checks followed by [a separate Bionic runtime run](https://github.com/adybag14-cyber/Crowser/actions/runs/51920764991). It uses libraries from checksum-verified Android system images and runs each executable under the corresponding Android linker.

The [archive verifier](verify.py) checks target, source, required notices, executable bits, binary architecture and checksums before writing SHA256SUMS. The [upload check](check_upload.py) compares every filename, size and SHA-256 digest against the GitHub API and checks the published tag. To repeat these checks from the repository with Python 3.12, Git and the GitHub CLI, use the commands below while the original workflow artifacts remain available. For published downloads the archive hashes remain available in SHA256SUMS after workflow artifacts expire.

```sh
REV=628f68c3ec660c02a4d96867f5c1063e9676b1c0
gh run download 51919614316 --dir dist/0.2.0
python3 packaging/verify.py dist/0.2.0 "$REV"
python3 packaging/check_upload.py dist/0.2.0 "$REV"
```

Run the last command with `--draft` to check assets before publication. The git tag points to the revision used to compile the programs. Benchmark reports, lab scripts and subsequent documentation are maintained on [the port branch](https://github.com/adybag14-cyber/Crowser/tree/port/rust-browser).
