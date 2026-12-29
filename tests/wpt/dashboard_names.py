"""Read every named subtest from the published Chrome report and audit summary_v2."""
import argparse
from collections import Counter
import gzip
import json
from pathlib import Path
import sqlite3
import zlib

from dashboard_inputs import HASHES, RUN, sha

STATUS = {"OK":"O", "PASS":"P", "FAIL":"F", "CRASH":"C", "TIMEOUT":"T",
          "ERROR":"E", "NOTRUN":"N", "SKIP":"S", "PRECONDITION_FAILED":"PF"}


def read_results(stream):
    """Stream the pinned report. One giant JSON list would use far more RAM."""
    decoder = json.JSONDecoder()
    prefix = '{"results": ['
    if stream.read(len(prefix)) != prefix:
        raise ValueError("Unknown report layout")
    data = ""
    index = 0
    while True:
        while index < len(data) and data[index] in " \n\t\r,":
            index += 1
        if index == len(data):
            data = stream.read(256 * 1024)
            if not data:
                raise ValueError("Incomplete results")
            index = 0
            continue
        if data[index] == "]":
            metadata = json.loads('{"results": []' + data[index+1:] + stream.read())
            if metadata["run_info"]["product"] != "chrome":
                raise ValueError("Unexpected product")
            return
        if data[index] != "{":
            raise ValueError("Expected a result object")
        try:
            entry, index = decoder.raw_decode(data, index)
        except json.JSONDecodeError:
            tail = data[index:]
            block = stream.read(max(256 * 1024, len(tail)))
            if not block:
                raise
            data, index = tail + block, 0
            continue
        yield entry


def encode(pairs):
    return zlib.compress(json.dumps(pairs, separators=(",",":")).encode(), 2)


def decode(blob):
    return json.loads(zlib.decompress(blob))


def build(lab, output):
    for path in ("summary-retained", "chrome159-full.json.gz"):
        if sha(lab/path) != HASHES[path]:
            raise ValueError("Unexpected report digest")
    summary = json.loads((lab/"summary-retained").read_bytes())
    total = Counter()
    mismatches = Counter()
    examples = []
    if output.exists():
        raise FileExistsError(output)
    db = sqlite3.connect(output)
    try:
        db.execute("CREATE TABLE chrome(id TEXT PRIMARY KEY, status TEXT, subtests BLOB) WITHOUT ROWID")
        with gzip.open(lab/"chrome159-full.json.gz","rt",encoding="utf-8") as stream:
            for r in read_results(stream):
                path = r["test"]
                if not path.startswith("/") or r.get("subsuite"):
                    raise ValueError(f"Unexpected test identity {path!r}")
                pairs = [(s["name"], s["status"]) for s in r["subtests"]]
                if any(not isinstance(name, str) or code not in STATUS for name, code in pairs):
                    raise ValueError(f"Unexpected subtest in {path}")
                counts = [sum(code == "PASS" for _, code in pairs), len(pairs)]
                ref = summary.pop(path, None)
                status = STATUS[r["status"]]
                if ref is None or ref["c"] != counts or ref["s"] != status:
                    mismatches[status, str(ref and ref["s"])] += 1
                    if len(examples) < 4:
                        examples.append([path,counts,status,ref])
                    continue
                db.execute("INSERT INTO chrome VALUES(?,?,?)", (path[1:],r["status"],encode(pairs)))
                total.update(ids=1, passed=counts[0], subtests=counts[1],
                             repeated_names=len(pairs)-len(set(n for n, _ in pairs)),
                             complete=status in ("P","O") and counts[0] == counts[1],
                             zero_ok=status == "O" and counts[1] == 0)
        if summary or mismatches:
            raise ValueError((len(summary), mismatches, examples))
        if (total["ids"],total["passed"],total["subtests"]) != (130328,2221027,2286038):
            raise ValueError(total)
        db.execute("CREATE TABLE report(run INTEGER PRIMARY KEY, source TEXT, counts TEXT)")
        db.execute("INSERT INTO report VALUES(?,?,?)",
                   (RUN,HASHES["chrome159-full.json.gz"],json.dumps(total,sort_keys=True)))
        db.commit()
    except BaseException:
        db.close()
        output.unlink()
        raise
    db.close()
    print(dict(total))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab",type=Path,required=True)
    args = parser.parse_args()
    build(args.lab, args.lab/"chrome-names.sqlite3")
