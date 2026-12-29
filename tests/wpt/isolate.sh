#!/bin/bash
# Use a dedicated Linux lab directory. Only the private mount namespace sees
# the test domains. Leave the host network, system hosts file and profiles alone.
set -eu
if [[ ${1-} != --isolated ]]; then
    exec unshare --mount --net --pid --fork --mount-proc "$PWD/isolate.sh" --isolated "$@"
fi
# Refuse to change mounts in an ordinary shell, even if the internal
# argument is passed manually.
if [[ $BASHPID != 1 ]]; then echo "The WPT runner requires its own PID namespace" >&2; exit 2; fi
shift
test -d suite/tools/serve
test -x node
mount --make-rprivate /
mount --bind "$PWD/hosts" /etc/hosts
if [[ $1 == blood-browser ]]; then
    # The released Blood CLI uses the OS trust bundle. Mount the lab anchor
    # only within this already-unshared Linux mount namespace.
    mount --bind "$PWD/suite/tools/certs/cacert.pem" /etc/ssl/certs/ca-certificates.crt
fi
for folder in /mnt /home /tmp /run/user; do
    if test -d "$folder"; then mount -t tmpfs -o size=384m,mode=1777 tmpfs "$folder"; fi
done
ip link set lo up
ulimit -c 0
if [[ $2 == print-reftest ]]; then
    exec setpriv --reuid=nobody --regid=nogroup --clear-groups --no-new-privs env -i \
        PATH="/opt/python-3.12.13/bin:/usr/bin:/bin" HOME=/tmp TMPDIR=/tmp LANG=C.UTF-8 \
        ./tools-venv/bin/python3 -B dashboard_print.py "$@"
fi
exec setpriv --reuid=nobody --regid=nogroup --clear-groups --no-new-privs env -i \
    PATH="/opt/python-3.12.13/bin:/usr/bin:/bin" HOME=/tmp TMPDIR=/tmp LANG=C.UTF-8 \
    ./node run.cjs "$@"
