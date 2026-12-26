#!/bin/bash
# Native CPU, Android userspace libraries and Linux kernel. No phone, APK,
# privileged application, or emulator service is required for these CLI checks.
set -euo pipefail
abi=$1
image=$2
checksum=$3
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
    invoke screenshot --html "<h1>Android</h1>" --viewport 200x100 -o /data/local/tmp/shot.png
    file root/data/local/tmp/shot.png | grep "PNG image data, 200 x 100"
'
echo "$abi Android user-space checks passed."
