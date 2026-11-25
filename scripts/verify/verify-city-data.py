#!/usr/bin/env python3
"""Check a city's data files against the digests recorded beside them.

    python3 -I scripts/verify/verify-city-data.py --city sydney
    python3 -I scripts/verify/verify-city-data.py --city sf --report-only

For the city's folder `public/data/<id>/` this checks, and changes nothing:

  * every `*.NOTICE.txt` names a data file beside it and records its
    `Output sha256`, and that digest is the file's;
  * where a NOTICE records the digest of what is inside the gzip (`JSON
    sha256`, `Inside sha256`), the unpacked bytes have it;
  * a digest a NOTICE gives for another file it names (a `Table sha256`
    under a line that names the table, `(<file>, sha256 <digest>)` or
    `<file> (sha256 <digest>)`) is that file's, where the file is in the
    repository;
  * every data file of the folder has a NOTICE;
  * where the city has a tracked walk route (`native/shots/<id>-walk.json`,
    a built file derived from the city's data and kept beside the shot
    lists), it has a NOTICE beside it, checked the same way;
  * where the city has a sources lock
    (`scripts/world-data/cities/<id>.sources.lock.json`): every `Source
    sha256` of a NOTICE is a digest the lock pins, and every raw input that
    is present under `external/world-data/<id>/raw/` has the pinned size
    and digest. A raw input that is absent is reported and not an error:
    raw downloads are never committed.

Exit status 0 when everything checked agrees, 1 otherwise. `--report-only`
lists what disagrees and exits 0: it is for a city whose notices are known
to be stale and are not this script's to edit. Digests are never written
here; a NOTICE is rewritten only by the builder that made its file.

Python 3 standard library only. Raw inputs are untrusted data: they are
read as bytes and hashed, never parsed or executed.
"""

import argparse
import gzip
import hashlib
import json
import os
import re
import sys

REPO_ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
HEX64 = r"[0-9a-f]{64}"
CITY_ID = re.compile(r"^[a-z0-9-]{1,32}$")
# `Output sha256: <digest> (<file>, <n> bytes)`; the file and the size are optional.
OUTPUT = re.compile(r"^Output sha256:\s+(" + HEX64 + r")(?:\s+\(([^,)]+)(?:,\s*(\d+) bytes)?\))?\s*$")
INSIDE = re.compile(r"^(JSON|Inside) sha256:\s+(" + HEX64 + r")\b")
SOURCE = re.compile(r"^\s*Source sha256:\s+(" + HEX64 + r")\b")
TABLE = re.compile(r"^Table sha256:\s+(" + HEX64 + r")\b")
NAMED = re.compile(r"\(([A-Za-z0-9_./-]+), sha256 (" + HEX64 + r")\)")
# `<file> (sha256 <digest>)`, the form San Francisco's notices use for an input.
NAMED_BEFORE = re.compile(r"([A-Za-z0-9_./-]+\.[A-Za-z0-9.]+) \(sha256 (" + HEX64 + r")\)")
ANY = re.compile(r"\b" + HEX64 + r"\b")
PATH_IN_LINE = re.compile(r"((?:scripts|native|public)/[A-Za-z0-9_./-]+)")


def rel(path):
    return os.path.relpath(path, REPO_ROOT)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def sha256_unpacked(path):
    h = hashlib.sha256()
    with gzip.open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


class Report:
    def __init__(self):
        self.ok = []
        self.bad = []
        self.notes = []

    def good(self, text):
        self.ok.append(text)

    def fail(self, text):
        self.bad.append(text)

    def note(self, text):
        self.notes.append(text)


def data_file_of(notice_path, named):
    """The data file a NOTICE stands beside: the one its Output line names,
    else the one file of the folder that shares its stem."""
    folder = os.path.dirname(notice_path)
    if named:
        return os.path.join(folder, os.path.basename(named.strip()))
    stem = os.path.basename(notice_path)[: -len(".NOTICE.txt")]
    found = sorted(n for n in os.listdir(folder) if n.startswith(stem + ".") and not n.endswith(".NOTICE.txt"))
    return os.path.join(folder, found[0]) if len(found) == 1 else None


def check_notice(notice_path, lock_digests, report):
    """Check one NOTICE; returns the data file it covers (or None)."""
    name = rel(notice_path)
    with open(notice_path, encoding="utf-8") as f:
        lines = f.read().splitlines()
    outputs = [(i, OUTPUT.match(line)) for i, line in enumerate(lines)]
    outputs = [(i, m) for i, m in outputs if m]
    explained = set()
    if len(outputs) > 1:
        report.fail(f"{name}: records {len(outputs)} Output sha256 lines; one file, one digest")
    named = outputs[0][1].group(2) if outputs else None
    data = data_file_of(notice_path, named)
    if data is None or not os.path.isfile(data):
        report.fail(f"{name}: the file it describes ({named or 'by its name'}) is not beside it")
        return None
    if outputs:
        want, size = outputs[0][1].group(1), outputs[0][1].group(3)
        explained.add(want)
        got = sha256_file(data)
        if got == want:
            report.good(f"{rel(data)}: sha256 {got} as its NOTICE records")
        else:
            report.fail(f"{rel(data)}: sha256 is {got}, its NOTICE records {want}")
        if size is not None and int(size) != os.path.getsize(data):
            report.fail(f"{rel(data)}: {os.path.getsize(data)} bytes, its NOTICE records {size}")
    else:
        loose = [line for line in lines if line.startswith("Output sha256")]
        report.fail(f"{name}: records no Output sha256 for {rel(data)}" + (f" (unreadable line: {loose[0]!r})" if loose else ""))
    for i, line in enumerate(lines):
        inside = INSIDE.match(line)
        if inside:
            explained.add(inside.group(2))
            try:
                unpacked = sha256_unpacked(data)
            except OSError as e:
                report.fail(f"{rel(data)}: cannot unpack for its {inside.group(1)} sha256: {e}")
                continue
            if unpacked == inside.group(2):
                report.good(f"{rel(data)}: unpacked sha256 {unpacked} as its NOTICE records")
            else:
                report.fail(f"{rel(data)}: unpacked sha256 is {unpacked}, its NOTICE records {inside.group(2)}")
        source = SOURCE.match(line)
        if source:
            explained.add(source.group(1))
            if lock_digests is not None and source.group(1) not in lock_digests:
                report.fail(f"{name}: Source sha256 {source.group(1)} is not a digest the sources lock pins")
            elif lock_digests is not None:
                report.good(f"{name}: source {lock_digests[source.group(1)]} is the one the lock pins")
        table = TABLE.match(line)
        if table:
            explained.add(table.group(1))
            path = PATH_IN_LINE.search(lines[i - 1]) if i > 0 else None
            check_named(name, path.group(1) if path else None, table.group(1), os.path.dirname(notice_path), report)
        for other in list(NAMED.finditer(line)) + list(NAMED_BEFORE.finditer(line)):
            if check_named(name, other.group(1), other.group(2), os.path.dirname(notice_path), report):
                explained.add(other.group(2))
    unexplained = sorted({d for line in lines for d in ANY.findall(line)} - explained)
    if unexplained:
        report.note(f"{name}: {len(unexplained)} other digest(s) recorded and not checked here (inputs this script cannot locate)")
    return data


def check_named(notice_name, path, want, folder, report):
    """A digest a NOTICE gives for another tracked file it names. False
    where the file is not in the repository (a raw input: left to the note
    of unchecked digests)."""
    if not path:
        report.fail(f"{notice_name}: a digest ({want}) with no file named for it")
        return True
    for candidate in (os.path.join(REPO_ROOT, path), os.path.join(folder, path)):
        if os.path.isfile(candidate):
            got = sha256_file(candidate)
            if got == want:
                report.good(f"{notice_name}: {rel(candidate)} has the sha256 the NOTICE records")
            else:
                report.fail(f"{notice_name}: {rel(candidate)} has sha256 {got}, the NOTICE records {want}")
            return True
    if PATH_IN_LINE.fullmatch(path):
        report.fail(f"{notice_name}: names {path}, which is not in the repository")
        return True
    return False


def check_lock(city, report):
    """The sources lock against the raw inputs present. Returns {digest: source id}, or None without a lock."""
    lock_path = os.path.join(REPO_ROOT, "scripts", "world-data", "cities", f"{city}.sources.lock.json")
    if not os.path.isfile(lock_path):
        report.note(f"no sources lock for {city} ({rel(lock_path)}): its raw inputs are not checked")
        return None
    with open(lock_path, encoding="utf-8") as f:
        lock = json.load(f)
    raw_dir = os.path.join(REPO_ROOT, "external", "world-data", city, "raw")
    digests = {}
    for source_id in sorted(lock.get("sources", {})):
        entry = lock["sources"][source_id]
        missing = [k for k in ("url", "bytes", "sha256", "retrieved", "file", "licence") if not entry.get(k)]
        if missing:
            report.fail(f"{rel(lock_path)}: source {source_id} has no {', '.join(missing)}")
            continue
        if not re.fullmatch(HEX64, entry["sha256"]) or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", entry["retrieved"]):
            report.fail(f"{rel(lock_path)}: source {source_id} has a malformed sha256 or retrieval date")
            continue
        digests[entry["sha256"]] = source_id
        path = os.path.normpath(os.path.join(raw_dir, entry["file"]))
        if os.path.isabs(entry["file"]) or not path.startswith(raw_dir + os.sep):
            report.fail(f"{rel(lock_path)}: source {source_id} names a file outside {rel(raw_dir)}")
            continue
        if not os.path.isfile(path):
            report.note(f"raw input {rel(path)} ({source_id}) is absent: not checked (raw downloads are never committed)")
            continue
        size = os.path.getsize(path)
        if size != entry["bytes"]:
            report.fail(f"raw input {rel(path)}: {size} bytes, the lock pins {entry['bytes']}")
            continue
        got = sha256_file(path)
        if got == entry["sha256"]:
            report.good(f"raw input {rel(path)}: {size} bytes, sha256 {got} as the lock pins")
        else:
            report.fail(f"raw input {rel(path)}: sha256 is {got}, the lock pins {entry['sha256']}")
    return digests


def notices_under(folder):
    out = []
    for base, dirs, files in os.walk(folder):
        dirs.sort()
        out.extend(os.path.join(base, n) for n in sorted(files) if n.endswith(".NOTICE.txt"))
    return out


def main():
    ap = argparse.ArgumentParser(description="Check a city's data files against the digests recorded beside them.")
    ap.add_argument("--city", required=True, help="the city id (the folder under public/data)")
    ap.add_argument("--report-only", action="store_true", help="list what disagrees and exit 0")
    ap.add_argument("--quiet", action="store_true", help="print only what disagrees and the summary")
    args = ap.parse_args()
    if not CITY_ID.match(args.city):
        print(f"verify-city-data: \"{args.city}\" is not a city id", file=sys.stderr)
        return 2
    folder = os.path.join(REPO_ROOT, "public", "data", args.city)
    if not os.path.isdir(folder):
        print(f"verify-city-data: no data folder {rel(folder)}", file=sys.stderr)
        return 2
    report = Report()
    lock_digests = check_lock(args.city, report)
    notices = notices_under(folder)
    if not notices:
        report.fail(f"{rel(folder)}: no NOTICE file")
    covered = set()
    cited = set()
    for notice in notices:
        data = check_notice(notice, lock_digests, report)
        if data:
            covered.add(os.path.normpath(data))
        with open(notice, encoding="utf-8") as f:
            cited.update(ANY.findall(f.read()))
    # every data file directly in the folder has a NOTICE (documentation aside).
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if os.path.isfile(path) and not name.endswith(".NOTICE.txt") and not name.endswith(".md") and not name.startswith("."):
            if os.path.normpath(path) not in covered:
                report.fail(f"{rel(path)}: no NOTICE records its digest")
    # the city's tracked walk route, where it has one: a built file outside the data folder, with a NOTICE of the same form.
    route = os.path.join(REPO_ROOT, "native", "shots", f"{args.city}-walk.json")
    route_notice = os.path.join(REPO_ROOT, "native", "shots", f"{args.city}-walk.NOTICE.txt")
    if os.path.isfile(route_notice):
        notices.append(route_notice)
        if check_notice(route_notice, lock_digests, report) is None or not os.path.isfile(route):
            report.fail(f"{rel(route_notice)}: {rel(route)} is not beside it")
    elif os.path.isfile(route):
        report.fail(f"{rel(route)}: no NOTICE records its digest")
    subfolders = sorted(n for n in os.listdir(folder) if os.path.isdir(os.path.join(folder, n)))
    if subfolders:
        report.note(f"{rel(folder)}: subfolder(s) {', '.join(subfolders)} are checked only where they hold a NOTICE of this form")
    for digest, source_id in sorted((lock_digests or {}).items(), key=lambda kv: kv[1]):
        if digest not in cited:
            report.fail(f"sources lock: {source_id} is pinned but no NOTICE of {rel(folder)} cites its digest")

    if not args.quiet:
        for line in report.ok:
            print(f"ok    {line}")
    for line in report.notes:
        print(f"note  {line}")
    for line in report.bad:
        print(f"{'STALE' if args.report_only else 'FAIL '} {line}")
    mode = " (report only)" if args.report_only else ""
    print(f"verify-city-data: {args.city}: {len(notices)} notices, {len(report.ok)} checks agree, {len(report.bad)} disagree, {len(report.notes)} notes{mode}")
    return 0 if (args.report_only or not report.bad) else 1


if __name__ == "__main__":
    sys.exit(main())
