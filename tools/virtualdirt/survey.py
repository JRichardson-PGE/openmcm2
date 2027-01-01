#!/usr/bin/env python3
"""Finds what on Virtual Dirt can't go in Motocross Madness 2, for the launcher.

    python3 tools/virtualdirt/survey.py > tools/virtualdirt/skip.txt

Reads each category the launcher shows (`crates/mm2-launcher/src/virtualdirt.rs`),
follows every entry to its file and looks at the names inside, reading
only the end of a big zip and the start of a big rar. An entry is named in
the list when its file is gone, or when it plainly holds no file the game
can use (MX vs. ATV Unleashed's .pak and .dxt, pictures alone). One it
can't tell about is left out, so the launcher still shows it.

It asks the site for about 2,800 pages, three at a time: run it rarely.
Needs curl.
"""
import concurrent.futures
import html
import io
import re
import subprocess
import sys
import zipfile

HOME = "https://virtualdirt.com"
# What an entry must hold to be any use; None only asks that it's there.
KINDS = {
    "tracks/national": None,
    "tracks/supercross": None,
    "tracks/freestyle": None,
    "skins/bike": "tga",
    "skins/rider": "tga",
    "objects/general": "slt",
}
NAMES = re.compile(rb"[ -~]{1,120}?\.(tga|slt|pak|dxt|dds|env|pkg|cub|lib|trx|pco|jpe?g|gif|png|bmp|psd)", re.I)


def curl(*args):
    return subprocess.run(["curl", "-sS", "-m", "60", "--retry", "2", *args], capture_output=True).stdout


def size_of(url):
    """The file's HTTP status and size."""
    text = curl("-I", url).decode("latin1")
    status = re.findall(r"HTTP/\S+ (\d+)", text)
    size = re.findall(r"(?i)content-length: (\d+)", text)
    return int(status[-1]) if status else 0, int(size[-1]) if size else 0


def inside(url, size):
    """The kinds of file in the download, by their endings."""
    ending = url.rsplit(".", 1)[-1].lower()
    if ending == "zip" and size < 400_000:
        try:
            names = zipfile.ZipFile(io.BytesIO(curl(url))).namelist()
        except zipfile.BadZipFile:
            return set()
        return {n.rsplit(".", 1)[-1].lower() for n in names if "." in n}
    if ending == "zip":
        data = curl("-r", f"{size - 65536}-", url)
        data = b"\n".join(re.findall(rb"PK\x01\x02.{42}([^\x00-\x1f]{1,120})", data, re.S))
    elif ending == "rar":
        data = curl(url) if size < 6_000_000 else b""
    else:
        return {ending}
    return {m.group(1).decode().lower() for m in NAMES.finditer(data)}


def why_not(kind, slug):
    """Why an entry is no use, or None."""
    page = curl(f"{HOME}/download/mcm2/{kind}/{slug}").decode("utf8", "replace")
    if "vdl-page" not in page:
        return None
    link = re.search(r'<a href="([^"]+)" class="vdl-download"', page)
    if not link:
        return "no-file"
    url = html.unescape(link[1]).replace(" ", "%20")
    status, size = size_of(url)
    if status == 404:
        return "gone"
    want = KINDS[kind]
    if status != 200 or want is None:
        return None
    found = inside(url, size)
    if not found or want in found:
        return None
    return "other-game" if found & {"pak", "dxt", "dds"} else "nothing-usable"


def main():
    print("# Entries on Virtual Dirt the launcher doesn't list, and why.")
    print("# Made by tools/virtualdirt/survey.py.")
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        for kind in KINDS:
            page = curl(f"{HOME}/download/mcm2/{kind}").decode("utf8", "replace")
            slugs = re.findall(rf'<td><a href="/download/mcm2/{kind}/([^"]+)">', page)
            reasons = list(pool.map(lambda s: why_not(kind, s), slugs))
            bad = sorted((s, r) for s, r in zip(slugs, reasons) if r)
            for slug, reason in bad:
                print(f"{kind}/{slug} {reason}")
            print(f"{kind}: {len(slugs)} listed, {len(bad)} left out", file=sys.stderr)


if __name__ == "__main__":
    main()
