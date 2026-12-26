#!/bin/bash
# Build a reproducible lab outside the checkout. Requires Linux, Python 3.12,
# Node 24, npm, curl, unzip, iproute2, util-linux and the headless Chrome libraries.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
lab=$1
candidate=$(realpath "$2")
blood=$(realpath "$3")
python=$(command -v python3.12)
node=$(command -v node)
case "$lab" in /var/local/*|/srv/*) ;; *) echo "Choose a new direct child of /var/local or /srv" >&2; exit 2;; esac
test "$(dirname "$lab")" = /var/local || test "$(dirname "$lab")" = /srv
test ! -e "$lab"
mkdir "$lab"
cd "$lab"
cp "$here"/{isolate.sh,choose.py,run.cjs,testharnessreport.js} .
cp -R "$here/tlsclose" .
command -v certutil
cp "$blood/tests/lab/png.mjs" .
cp "$node" node
cp "$candidate" candidate
chmod +x isolate.sh
mkdir results
chown nobody:nogroup results
pin=38815ba225aac5315b7a87d3f9e300f48053e2e7
curl -fL --retry 3 "https://codeload.github.com/web-platform-tests/wpt/tar.gz/$pin" -o wpt.tar.gz
echo 'e102c2aaccb9ccfb2ca92d0de2cd778934f908a7073472a5e66bdeda3396203c  wpt.tar.gz' | sha256sum -c -
mkdir suite
tar -xzf wpt.tar.gz --strip-components=1 --no-same-owner -C suite
curl -fL --retry 3 'https://storage.googleapis.com/chrome-for-testing-public/151.0.7922.108/linux64/chrome-headless-shell-linux64.zip' -o chrome.zip
echo '4b1fcf40e81938086d4d24e2c0339192abc432ef086f02c6956a98a2ce29bc82  chrome.zip' | sha256sum -c -
unzip -q chrome.zip
npm install --prefix . --ignore-scripts --no-fund --no-audit playwright-core@1.66.1
cp -a node_modules/playwright-core .
(
    cd suite
    "$python" wpt manifest --no-download --rebuild -p ../manifest.json --tests-root "$PWD"
    "$python" wpt make-hosts-file > ../wpt-hosts
    _venv3/bin/python3 -m pip install -r tools/serve/requirements.txt
)
chmod 644 manifest.json
(echo '127.0.0.1 localhost'; grep '^127' wpt-hosts) > hosts
printf '%s\n' "/resources/testharnessreport.js, $PWD" > aliases
echo '{"check_subdomains":false,"logging":{"level":"critical"}}' > config.json
"$python" choose.py manifest.json list.json
echo "Ready in $PWD"
