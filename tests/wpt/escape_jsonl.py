"""Escape literal line separators before resuming a JSONL run with Node readline."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import tempfile


def escape(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError("Expected a regular JSONL file")
    original = path.stat()
    digest = hashlib.sha256()
    count = matched = 0
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".escaped-", delete=False) as out:
        temp = Path(out.name)
        try:
            with path.open("rb") as rows:
                for row in rows:
                    if not row.endswith(b"\n"):
                        raise ValueError("Incomplete line")
                    digest.update(row)
                    replaced = row
                    for char in ("\u2028", "\u2029", "\u0085"):
                        replaced = replaced.replace(char.encode(), json.dumps(char)[1:-1].encode())
                    if json.loads(row) != json.loads(replaced):
                        raise ValueError("Record changed")
                    count += 1
                    matched += int(row != replaced)
                    out.write(replaced)
            out.flush()
            os.fsync(out.fileno())
            out.close()
            if matched:
                if path.stat() != original:
                    raise ValueError("Input file changed during scan")
                backup = path.with_name(path.name + "." + digest.hexdigest() + ".orig")
                os.link(path, backup)
                os.chmod(temp, original.st_mode & 0o777)
                os.replace(temp, path)
                print("Preserved", backup)
        finally:
            out.close()
            if temp.exists():
                temp.unlink()
    print("Checked", count, "records and escaped", matched)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path)
    escape(parser.parse_args().path)
