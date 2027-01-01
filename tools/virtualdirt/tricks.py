#!/usr/bin/env python3
"""Finds which of Virtual Dirt's tricks the Internet Archive still has.

    python3 tools/virtualdirt/tricks.py > tools/virtualdirt/tricks.txt

Virtual Dirt lists about 1,170 tricks, but their files are gone from it.
This asks the Archive's public lookup for a saved copy of each one's file,
and the launcher lists those that have one. The lookup is slow when asked
much, so this takes a while: run it rarely. Needs curl.
"""
import concurrent.futures
import html
import json
import re
import subprocess
import sys
import time
import urllib.parse

PAGE = "https://virtualdirt.com/download/mcm2/tricks/general"


def curl(url):
    return subprocess.run(["curl", "-sS", "-m", "60", url], capture_output=True).stdout.decode("utf8", "replace")


def saved(slug):
    """(slug, when, address) of the trick's saved file, or None."""
    link = re.search(r'<a href="([^"]+)" class="vdl-download"', curl(f"{PAGE}/{slug}"))
    if not link or not link[1].lower().endswith((".trx", ".zip", ".rar")):
        return None
    # It was on the site itself before it moved to the host linked now.
    address = html.unescape(link[1]).split("ispot.cc/", 1)[-1].removeprefix("https://")
    for wait in (0, 3, 10, 30):
        time.sleep(wait)
        try:
            found = json.loads(curl("https://archive.org/wayback/available?url=" + urllib.parse.quote(address, safe="")))
        except json.JSONDecodeError:
            continue
        copy = found.get("archived_snapshots", {}).get("closest")
        return (slug, copy["timestamp"], "https://" + address) if copy and copy.get("status") == "200" else None
    print(f"{slug}: no answer", file=sys.stderr)
    return None


def main():
    print("# Virtual Dirt's tricks whose files are gone from the site but kept by the")
    print("# Internet Archive: the entry, when it was saved, and the file's address.")
    print("# Made by tools/virtualdirt/tricks.py.")
    slugs = re.findall(r'<td><a href="/download/mcm2/tricks/general/([^"]+)">', curl(PAGE))
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for row in pool.map(saved, slugs):
            if row:
                print(*row)


if __name__ == "__main__":
    main()
