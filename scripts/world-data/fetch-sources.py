#!/usr/bin/env python3
"""Fetch a city's raw inputs into external/world-data/<id>/raw/ and check
each against the sources lock (scripts/world-data/cities/<id>.sources.lock.json).

    python3 -I scripts/world-data/fetch-sources.py --city sydney
    python3 -I scripts/world-data/fetch-sources.py --city sydney --pin osm-extract

Without --pin: a file that is there and matches the lock is left alone; a
missing one is downloaded and must match the lock, else it is refused (the
download is kept beside it as <file>.rejected for inspection, never used).

With --pin <source>: record the bytes, SHA-256 and retrieval date of that
source in the lock, downloading it first unless it is already there; no other
source is fetched or checked in that run. This is
the only way a digest enters the lock. --retrieved gives the date a file
already on disk was downloaded; otherwise it is today (UTC). For a file
already on disk the server is asked (one HEAD request) for its file's size
and date, and the date is recorded only if the size is the same.

Standard library only. TLS is always verified; where Python has no
certificates, point SSL_CERT_FILE at a bundle. Run with -I: raw inputs are
untrusted data.
"""
import argparse
import os
import re
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from eo_citydata import common  # noqa: E402


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--city", required=True)
    ap.add_argument("--pin", metavar="SOURCE", help="record this source's bytes, sha256 and retrieval date in the lock")
    ap.add_argument("--retrieved", metavar="YYYY-MM-DD", help="with --pin, the date a file already on disk was downloaded")
    ap.add_argument("--refresh", action="store_true", help="with --pin, download again even if the file is there")
    args = ap.parse_args()
    city = common.City(args.city)
    lock = common.load_lock(city)
    sources = lock.get("sources", {})
    if args.pin and args.pin not in sources:
        raise common.BuildError(f"{common.rel(city.lock_path)} has no source \"{args.pin}\"")
    if args.retrieved and not re.fullmatch(r"\d{4}-\d{2}-\d{2}", args.retrieved):
        raise common.BuildError("--retrieved takes a date as YYYY-MM-DD")

    for source_id in sorted(sources):
        if args.pin and args.pin != source_id:
            continue  # pinning one source says nothing about the others
        entry = sources[source_id]
        path = common.source_path(city, entry)
        if args.pin == source_id:
            modified = ""
            retrieved = args.retrieved
            if args.refresh or not os.path.isfile(path):
                print(f"{source_id}: downloading {entry['url']}")
                _size, _digest, modified = common.download(entry["url"], path)
                retrieved = common.today_utc()
            else:
                # a file already on disk: note the server's date only while
                # the server still offers a file of the same size.
                length, server_modified = common.head(entry["url"])
                if length == os.path.getsize(path):
                    modified = server_modified
            entry["bytes"] = os.path.getsize(path)
            entry["sha256"] = common.sha256_file(path)
            entry["retrieved"] = retrieved or common.today_utc()
            entry.pop("serverLastModified", None)
            if modified:
                entry["serverLastModified"] = modified
            common.save_lock(city, lock)
            print(f"{source_id}: pinned {common.rel(path)} ({entry['bytes']} bytes, sha256 {entry['sha256']}, retrieved {entry['retrieved']})")
            continue
        if not os.path.isfile(path):
            if not entry.get("sha256"):
                raise common.BuildError(f"{source_id}: not pinned yet; run with --pin {source_id}")
            print(f"{source_id}: downloading {entry['url']}")
            tmp = path + ".download"
            size, digest, _modified = common.download(entry["url"], tmp)
            if size != entry["bytes"] or digest != entry["sha256"]:
                os.replace(tmp, path + ".rejected")
                raise common.BuildError(
                    f"{source_id}: the server now has a different file ({size} bytes, sha256 {digest}) than the lock pins "
                    f"({entry['bytes']} bytes, sha256 {entry['sha256']}). Kept as {common.rel(path)}.rejected and not used. "
                    f"See public/data/{city.id}/README.md, 'Re-pinning'."
                )
            os.replace(tmp, path)
        common.verify_source(city, lock, source_id)
        print(f"{source_id}: ok {common.rel(path)} ({entry['bytes']} bytes, sha256 {entry['sha256']})")


if __name__ == "__main__":
    try:
        main()
    except common.BuildError as e:
        print(f"error: {e}", file=sys.stderr)
        sys.exit(1)
