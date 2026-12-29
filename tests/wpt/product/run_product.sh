#!/bin/bash
# Use the same private namespace, privileges, and test CA as the CLI comparisons.
set -euo pipefail
if [[ $# -lt 4 || ! $1 =~ ^[a-zA-Z0-9_-]+$ || ! $2 =~ ^[a-z0-9-]+$ || ! $3 =~ ^[a-zA-Z0-9_-]+$ || ! $4 =~ ^[1-9][0-9]?$ ]]; then
    echo 'Usage: run_product.sh binary kind label parallelism [test path...]' >&2
    exit 2
fi
if [[ $BASHPID != 1 ]]; then
    exec unshare --mount --net --pid --fork --mount-proc "$PWD/run_product.sh" "$@"
fi
binary=$1
kind=$2
label=$3
jobs=$4
shift 4
lab=$PWD
test -x "$lab/$binary"
test -f "$lab/manifest-retained"
test -f "$lab/suite/tools/localpaths.py"
test ! -e "$lab/results/$label.report.json"
mount --make-rprivate /
mount --bind "$PWD/hosts" /etc/hosts
product=crowser
if [[ $binary == blood-browser ]]; then
    product=blood
    mount --bind "$lab/suite/tools/certs/cacert.pem" /etc/ssl/certs/ca-certificates.crt
fi
for folder in /mnt /home /tmp /run/user;do
    if test -d "$folder"; then mount -t tmpfs -o size=512m,mode=1777 tmpfs "$folder"; fi
done
ip link set lo up
ulimit -c 0
mkdir /tmp/meta
chown nobody:nogroup /tmp/meta
env_core=(setpriv --reuid=nobody --regid=nogroup --clear-groups --no-new-privs env -i
    "PATH=$lab/tools-venv/bin:/opt/python-3.12.13/bin:/usr/bin:/bin" HOME=/tmp TMPDIR=/tmp
    LANG=C.UTF-8 PYTHONDONTWRITEBYTECODE=1 "PYTHONPATH=$lab/tlsclose" "CROWSER_EXTRA_CA_CERTS=$lab/suite/tools/certs/cacert.pem")
version=$("${env_core[@]}" "$lab/$binary" version | awk '{print $2}')
test -n "$version"
"${env_core[@]}" "$lab/tools-venv/bin/python3" -B product/record.py "$binary" "$kind" "$label" "$jobs" "$version" "$@"
if [[ $kind == aamtest ]]; then
    # The accessibility client may only observe this run's private session.
    env_core+=("GI_TYPELIB_PATH=$lab/aa-deps/local/usr/lib/x86_64-linux-gnu/girepository-1.0"
               "DBUS_SYSTEM_BUS_ADDRESS=unix:path=/tmp/no-system-bus" dbus-run-session --)
fi
cd "$lab/suite"
exec "${env_core[@]}" "$lab/tools-venv/bin/python3" -B "$lab/product/start_product.py" \
    --product="$product" --binary="$lab/$binary" --browser-version="$version" \
    --tests="$PWD" --metadata=/tmp/meta --manifest="$lab/manifest-retained" \
    --no-manifest-update --no-manifest-download --no-pause-after-test --no-install-fonts --no-restart-on-unexpected --webdriver-arg=--max-sessions=1 \
    --ssl-type=pregenerated --ca-cert-path="$PWD/tools/certs/cacert.pem" \
    --host-key-path="$PWD/tools/certs/web-platform.test.key" --host-cert-path="$PWD/tools/certs/web-platform.test.pem" \
    --processes="$jobs" --test-types="$kind" --headless --log-wptreport="$lab/results/$label.report.json" \
    --log-mach=- --log-mach-level=info "$@"
