#!/bin/bash
# Native CPU, Android userspace libraries and Linux kernel. No phone, APK,
# privileged application, or emulator service is required for these CLI checks.
set -euo pipefail
abi=$1
image=$2
checksum=$3
case "$abi:$(uname -m)" in
    x86_64:x86_64|arm64-v8a:aarch64) ;;
    *) echo "Runtime CPU does not match $abi" >&2; exit 1 ;;
esac
work=$(mktemp -d)
(
    cd dist
    sha256sum -c *.sha256
    tar -xzf crowser-*-android-*.tar.gz --strip-components=1 -C "$work"
)
cd "$work"
curl -fsSL --retry 3 "https://dl.google.com/android/repository/sys-img/android/$image" -o image.zip
echo "$checksum  image.zip" | sha1sum -c -
unzip -p image.zip "$abi/system.img" > system.img
file system.img
if file system.img | grep -q 'Android sparse'; then
    sudo apt-get update -qq
    sudo apt-get install -y android-sdk-libsparse-utils
    simg2img system.img raw.img
    mv raw.img system.img
fi
# Emulator images can be either a filesystem or a GPT disk. Extract only
# from a partition that has the ext superblock signature.
python3 - <<'PY'
import os, struct
with open("system.img","rb") as disk:
    disk.seek(512)
    header=disk.read(512)
    if header[:8]!=b"EFI PART":
        raise SystemExit(0)
    lba,entries,width=struct.unpack_from("<QII",header,72)
    for i in range(min(entries,128)):
        disk.seek(lba*512+i*width)
        entry=disk.read(width)
        start,end=struct.unpack_from("<QQ",entry,32)
        if not start or end<start:
            continue
        disk.seek(start*512+1080)
        if disk.read(2)!=b"\x53\xef":
            continue
        print("Android ext partition",start,end)
        disk.seek(start*512)
        remaining=(end-start+1)*512
        with open("filesystem.img","wb") as dst:
            while remaining:
                part=disk.read(min(remaining,1<<22))
                if not part:
                    raise EOFError("truncated partition")
                dst.write(part)
                remaining-=len(part)
        os.replace("filesystem.img","system.img")
        break
    else:
        raise RuntimeError("no ext partition found")
PY
mkdir -p root/system/{bin,lib64,etc} root/dev root/proc root/data/local/tmp
base=""
if debugfs -R 'stat /system/lib64' system.img 2>&1 | grep -q Inode; then base=/system; fi
debugfs -R "dump $base/bin/linker64 root/system/bin/linker64" system.img
for lib in libc.so libm.so libdl.so liblog.so libstdc++.so libc++.so; do
    debugfs -R "dump $base/lib64/$lib root/system/lib64/$lib" system.img
done
cp crowser root/data/local/tmp/
chmod 755 root/system/bin/linker64 root/data/local/tmp/crowser
chmod 1777 root/data/local/tmp
readelf -d crowser | grep NEEDED
# No inherited tokens or repository files in the test root.
sudo unshare --mount --net --pid --fork bash -eu -c '
    mount --make-rprivate /
    mount -t proc proc root/proc
    for dev in null urandom random; do
        touch "root/dev/$dev"
        mount --bind "/dev/$dev" "root/dev/$dev"
    done
    invoke() {
        env -i HOME=/data/local/tmp TMPDIR=/data/local/tmp LD_LIBRARY_PATH=/system/lib64 /usr/sbin/chroot --userspec=65534:65534 root /data/local/tmp/crowser "$@"
    }
    invoke version
    test "$(invoke text --html "<p>running</p>")" = running
    test "$(invoke eval --html "<p>hello</p>" --script "document.body.textContent.length")" = 5
    test "$(invoke eval --html "<p>Android</p>" --script "new DOMMatrix().scale(3).transformPoint({x:4}).x")" = 12
    test "$(invoke eval --html "<p>Android</p>" --script "CSS.cm(2.54).to(CSS.px(0).unit).value.toFixed(0) === String(96)")" = true
    test "$(invoke eval --html "<p>Android</p>" --script "Array.from({length:3},(_,i)=>new Image(i+1).width).join(String()) === String(123)")" = true
    invoke screenshot --html "<h1>Android</h1>" --viewport 200x100 -o /data/local/tmp/shot.png
    file root/data/local/tmp/shot.png | grep "PNG image data, 200 x 100"
'
echo "$abi Android user-space checks passed."
