#!/bin/bash
# Use a dedicated Linux lab directory. Only the private mount namespace sees
# the test domains. Leave the host network, system hosts file and profiles alone.
set -eu
if [[ ${1-} != --isolated ]]; then
    exec unshare --mount --net --pid --fork --mount-proc "$PWD/isolate.sh" --isolated "$@"
fi
shift
test -d suite/tools/serve
test -x node
mount --make-rprivate /
mount --bind "$PWD/hosts" /etc/hosts
for folder in /mnt /home /tmp /run/user; do
    if test -d "$folder"; then mount -t tmpfs -o size=384m,mode=1777 tmpfs "$folder"; fi
done
ip link set lo up
ulimit -c 0
exec setpriv --reuid=nobody --regid=nogroup --clear-groups --no-new-privs env -i \
    PATH="/opt/python-3.12.13/bin:/usr/bin:/bin" HOME=/tmp TMPDIR=/tmp LANG=C.UTF-8 \
    ./node run.cjs "$@"
