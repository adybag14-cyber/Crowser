#!/bin/bash
# Create a new disposable Linux lab without changing the host resolver or trust store.
# Arguments are the lab path and the exact Crowser executable under test.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
candidate=$(realpath "$2")
python=$(command -v python3.12)
node=$(command -v node)
test -x "$candidate"
lab=$1
case "$(dirname "$lab")" in /var/local|/srv) ;; *) echo "Choose a new directory in /srv or /var/local" >&2;exit 2;; esac
test ! -e "$lab"
mkdir "$lab"
cd "$lab"
cp "$here"/{run.cjs,isolate.sh,dashboard_print.py} .
mkdir product
cp "$here"/product/{crowser_product.py,start_product.py,record.py,pyproject.toml} product/
cp "$here"/product/run_product.sh .
chmod +x run_product.sh
cp "$here/dashboard_reporter.js" testharnessreport.js
cp -R "$here/tlsclose" .
chmod +x isolate.sh
cp "$node" node
cp "$candidate" candidate
mkdir results
chown nobody:nogroup results

get() { curl --fail --show-error --silent --location --retry 3 "$@"; }
verify() { printf '%s  %s\n' "$1" "$2" | sha256sum -c -; }
pin=9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b
run=5112853464612864
get "https://wpt.fyi/api/runs?run_id=$run" -o run.json
get --compressed -D manifest.headers "https://wpt.fyi/api/manifest?sha=9aa0ce3053" -o manifest-retained
grep -iq "^x-wpt-sha: $pin" manifest.headers
get --compressed "https://storage.googleapis.com/wptd/$pin/chrome-159.0.8154.112-linux-22.04-f6ab78b622-summary_v2.json.gz" -o summary-retained
get -H 'Accept-Encoding: gzip' "https://storage.googleapis.com/wptd-results/$pin/chrome-159.0.8154.112-linux-22.04-f6ab78b622/report.json" -o chrome159-full.json.gz
get "https://codeload.github.com/web-platform-tests/wpt/tar.gz/$pin" -o wpt.tar.gz
"$python" -B "$here/dashboard_inputs.py" --lab "$lab" --prepare
"$python" -B "$here/dashboard_inputs.py" --lab "$lab" --check
"$python" -B "$here/dashboard_names.py" --lab "$lab"
mkdir suite
tar -xzf wpt.tar.gz --strip-components=1 --no-same-owner -C suite

get 'https://github.com/context-dot-dev/blood-browser/releases/download/v0.1.12/blood-browser-linux-x64.gz' -o blood-browser-linux-x64.gz
verify 8671c280575f8b568869f02c2dc51c84338bcbe4a8cd6ff359641ea9d3a6fd2c blood-browser-linux-x64.gz
gzip -cd blood-browser-linux-x64.gz >blood-browser
verify d524402e482037fadcc42c19e8c83285f8bb3b5443ee7105deafb7d771e08c08 blood-browser
chmod +x blood-browser
get 'https://raw.githubusercontent.com/context-dot-dev/blood-browser/7930f96fe879378198cea02b83ea434246986418/tests/lab/png.mjs' -o png.mjs
verify 7f71e751014e2b694ecf3f5621f1f8046a73c926a64e1019271c3500f988557e png.mjs
(
  cd suite
  "$python" -B -m venv _venv3
  _venv3/bin/python3 -B -m pip install --no-cache-dir -r tools/serve/requirements.txt
  _venv3/bin/python3 -B wpt --venv "$PWD/_venv3" --skip-venv-setup make-hosts-file > ../wpt-hosts
)
(echo '127.0.0.1 localhost'; grep '^127' wpt-hosts) >hosts
printf '%s\n' "/resources/testharnessreport.js, $PWD" >aliases
echo '{"check_subdomains":false,"logging":{"level":"critical"}}' >config.json
"$python" -B -m venv tools-venv
tools-venv/bin/python3 -B -m pip install --no-cache-dir -r suite/tools/wptrunner/requirements.txt \
    'pypdfium2==5.16.1' 'setuptools>=68'
tools-venv/bin/python3 -B -m pip install --no-cache-dir --no-build-isolation --no-deps ./product
./candidate version
./blood-browser version
sha256sum candidate blood-browser list.json run.cjs testharnessreport.js
echo "Ready in $PWD"
