#!/usr/bin/env python3
"""Validate the exact bytes to be attached to a Crowser release, without unpacking paths."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import struct
import tarfile
import zipfile

PLATFORMS = {
    "linux-x64":"x86_64-unknown-linux-gnu",
    "linux-arm64":"aarch64-unknown-linux-gnu",
    "linux-musl-x64":"x86_64-unknown-linux-musl",
    "linux-musl-arm64":"aarch64-unknown-linux-musl",
    "macos-x64":"x86_64-apple-darwin",
    "macos-arm64":"aarch64-apple-darwin",
    "windows-x64":"x86_64-pc-windows-msvc",
    "windows-arm64":"aarch64-pc-windows-msvc",
    "android-x64":"x86_64-linux-android",
    "android-arm64":"aarch64-linux-android",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def machine(data, platform):
    arm = platform.endswith("arm64")
    if platform.startswith("windows"):
        assert data[:2]==b"MZ"
        start=struct.unpack_from("<I",data,60)[0]
        assert data[start:start+4]==b"PE\0\0"
        assert struct.unpack_from("<H",data,start+4)[0]==(0xaa64 if arm else 0x8664)
        assert struct.unpack_from("<H",data,start+24)[0]==0x20b
    elif platform.startswith("macos"):
        assert data[:4]==bytes.fromhex("cffaedfe")
        assert struct.unpack_from("<I",data,4)[0]==(0x100000c if arm else 0x1000007)
    else:
        assert data[:6]==b"\x7fELF\x02\x01"
        assert struct.unpack_from("<H",data,18)[0]==(183 if arm else 62)
        if platform.startswith("android"):
            assert b"/system/bin/linker64\0" in data


def since_preview(version, number):
    """Keep the checks introduced by each preview for later releases."""
    core, _, suffix = version.partition("-")
    release = tuple(map(int, core.split(".")))
    if release != (0, 3, 0):
        return release > (0, 3, 0)
    if suffix.startswith("dev."):
        return int(suffix[4:]) >= number
    return suffix != "dev"


def validate(file, platform, version, commit, records=None):
    win=platform.startswith("windows")
    stem="crowser-"+version+"-"+platform
    exe=stem+("/crowser.exe" if win else "/crowser")
    with (zipfile.ZipFile(file) if win else tarfile.open(file,"r:gz")) as archive:
        names=archive.namelist() if win else archive.getnames()
        assert len(names)==len(set(names))
        for name in names:
            assert PurePosixPath(name).parts[0]==stem and ".." not in PurePosixPath(name).parts
            assert "\\" not in name
            if not win:
                entry=archive.getmember(name)
                assert entry.isdir() or entry.isreg()
        if not win:
            assert archive.getmember(exe).mode & 0o111
        def read(name):
            return archive.read(name) if win else archive.extractfile(name).read()
        for required in ["LICENSE","NOTICE.md","THIRD-PARTY.txt","licenses/DejaVu.txt",
                         "licenses/CatPaw.txt","README.md","COVERAGE.md"]:
            assert read(stem+"/"+required)
        if platform.startswith("linux-") and tuple(map(int,version.partition("-")[0].split(".")))>=(0,2,2):
            assert b"Microsoft Corporation" in read(stem+"/licenses/mimalloc.txt")
            assert b"libmimalloc-sys" in read(stem+"/THIRD-PARTY.txt")
        if since_preview(version, 17):
            notices=read(stem+"/THIRD-PARTY.txt").splitlines()
            assert b"MIT" in read(stem+"/licenses/web-streams-polyfill.txt")
            for crate in (b"html5ever",b"xmlparser",b"taffy",b"catpaw-js"):
                assert any(line.startswith(crate+b"-") and line[len(crate)+1:][:1].isdigit()
                           for line in notices), crate
        if since_preview(version, 26):
            assert b"World Wide Web Consortium" in read(stem+"/licenses/w3c-counter-styles.txt")
            assert b"boa_string-0.22.0" in read(stem+"/THIRD-PARTY.txt")
        if tuple(map(int, version.partition('-')[0].split('.'))) >= (0, 3, 0) and '-' not in version:
            for dep in (b"hyper-1.13.1", b"filtra-0.1.1", b"stylo-0.22.0"):
                assert dep in notices, dep
        if tuple(map(int, version.partition("-")[0].split("."))) >= (0,3,2):
            assert b"web-platform-tests contributors" in read(stem+"/licenses/Web-Platform-Tests.md")
            assert b"Test262" in read(stem+"/licenses/Test262.txt")
            readme = read(stem+"/README.md")
            assert ("Crowser "+version.partition("-")[0]).encode("ascii") in readme
            assert b"subtests.jsonl.gz" in readme
        info=json.loads(read(stem+"/BUILD.json"))
        assert (info["platform"],info["version"],info["target"])==(platform,version,PLATFORMS[platform])
        assert info["source"]==commit, (info["source"],commit)
        assert info["rustflags"] and "target-cpu=native" not in info["rustflags"]
        cross = platform=="macos-arm64" and info["validation"]=="Intel macOS cross-build, ARM64 Mach-O and linker signature inspection"
        if cross:
            assert info["host"]=="x86_64-apple-darwin" and "host: x86_64-apple-darwin" in info["rustc"]
        else:
            assert info["validation"].startswith("Android" if platform.startswith("android") else "Native")
        data=read(exe)
        assert digest(data)==info["binary_sha256"]
        machine(data,platform)
    checksum=digest(file.read_bytes())
    assert file.with_name(file.name+".sha256").read_text().strip().split()==[checksum,file.name]
    if records is not None:
        records[platform] = {**info, "archive_sha256":checksum, "bytes":len(data)}
    print(file.name,info["validation"],len(data),"bytes")
    return checksum+"  "+file.name


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("directory",type=Path)
    parser.add_argument("revision",help="full 40-character Git commit used for the build")
    parser.add_argument("--version",default="0.3.3")
    parser.add_argument("--targets",nargs="+",choices=PLATFORMS,default=sorted(PLATFORMS))
    parser.add_argument("--record",type=Path,help="Save or recheck the ten verified build records")
    args=parser.parse_args()
    if not __debug__ or len(args.revision)!=40:
        parser.error("enable assertions and supply the full revision")
    if len(set(args.targets)) != len(args.targets):
        parser.error("duplicate target")
    if args.record and set(args.targets) != set(PLATFORMS):
        parser.error("--record requires the full release")
    records={}
    checks=[]
    for target in args.targets:
        suffix=".zip" if target.startswith("windows") else ".tar.gz"
        name=f"crowser-{args.version}-{target}{suffix}"
        matches=list(args.directory.rglob(name))
        if len(matches)!=1:
            raise RuntimeError(f"expected one {name}, got {len(matches)}")
        checks.append(validate(matches[0],target,args.version,args.revision,records))
    if args.record:
        payload=(json.dumps(records,indent=2,sort_keys=True)+"\n").encode("utf8")
        if args.record.exists():
            if json.loads(args.record.read_bytes()) != records:
                raise ValueError("Previously recorded archive identities differ")
        else:
            with args.record.open("xb") as f:
                f.write(payload)
    text="\n".join(sorted(checks))+"\n"
    (args.directory/"SHA256SUMS").write_bytes(text.encode("ascii"))


if __name__=="__main__":
    main()
