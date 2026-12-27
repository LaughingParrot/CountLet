"""Writes THIRD-PARTY-NOTICES.txt: the licences of everything that is inside CountLet.exe and its installer.

Run it after a library is added or updated:  python installer/notices.py
With --check it changes nothing and fails if the file is out of date. Needs Rust and Inno Setup 6.
"""
import glob, html, json, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "THIRD-PARTY-NOTICES.txt")
TARGET = "x86_64-pc-windows-msvc"
INNO = os.environ.get("INNO") or os.path.join(os.environ["LOCALAPPDATA"], "Programs", "Inno Setup 6")
LINE = "=" * 80
# Where a library offers a choice, the first of these is taken.
CHOICE = ["GPL-3.0-only", "MIT", "BSD-3-Clause", "BSD-2-Clause", "Zlib", "Unicode-3.0", "BSL-1.0", "Apache-2.0"]
# How the text of each licence is recognised.
SIGN = {
    "GPL-3.0-only": "GNU GENERAL PUBLIC LICENSE Version 3, 29 June 2007",
    "MIT": "Permission is hereby granted, free of charge, to any",
    "BSD-3-Clause": "Redistribution and use in source and binary forms",
    "BSD-2-Clause": "Redistribution and use in source and binary forms",
    "Zlib": "This software is provided 'as-is'",
    "Unicode-3.0": "UNICODE LICENSE V3",
    "BSL-1.0": "Boost Software License",
    "Apache-2.0": "Apache License",
}
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=ROOT, capture_output=True, encoding="utf-8", check=True).stdout


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return "\n".join(line.rstrip() for line in f.read().replace("\f", "\n").strip().splitlines())


def flat(text):
    return re.sub(r"\s+", " ", text).replace("‘", "'").replace("’", "'").lower()


def libraries():
    """What is linked into the program. Tools that only run while building are left out."""
    tree = cargo("tree", "--locked", "-p", "countlet", "-e", "normal,no-proc-macro", "--target", TARGET, "--prefix", "none", "-f", "{p}")
    used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    known = json.loads(cargo("metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET))["packages"]
    found = [p for p in known if p["source"] and (p["name"], "v" + p["version"]) in used]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def texts(package):
    """The licence names and the texts that apply to a library."""
    folder = os.path.dirname(package["manifest_path"])
    files = [f for part in ("*", "LICENSES/*") for f in sorted(glob.glob(os.path.join(folder, part)))
             if os.path.isfile(f) and re.match(r"(?i)(licen[sc]e|copying|copyright|notice|unlicense)", os.path.basename(f))]
    bodies = [read(f) for f in files]
    rule = (package["license"] or "").replace("/", " OR ")
    parts = [p.strip(" ()") for p in rule.split(" AND ")]
    names, chosen = [], []
    for part in parts:
        options = [o.strip(" ()") for o in part.split(" OR ")]
        wanted = [c for c in CHOICE if c in options]
        if not wanted:
            sys.exit(f"{package['name']}: no accepted licence in {package['license']!r}")
        for name in wanted:
            match = [b for b in bodies if flat(SIGN[name]) in flat(b)]
            if match:
                break
        else:
            name, match = wanted[0], []
        names.append(name)
        if match:
            chosen += [min(match, key=len)]
        elif name == "MIT":
            chosen.append(f"Copyright (c) the authors of {package['name']}: {', '.join(package['authors']) or package['repository']}\n\n{MIT}")
        elif name == "GPL-3.0-only":
            # Some parts of Slint name this licence without its text. The text is the same for everyone.
            chosen.append(read(os.path.join(ROOT, "installer", "GPL-3.0.txt")))
        elif name == "BSL-1.0" and Boost:
            chosen.append(Boost[0])
        else:
            sys.exit(f"{package['name']}: the text of {name} is missing")
    chosen += [b for f, b in zip(files, bodies) if os.path.basename(f).lower().startswith("notice")]
    return names, list(dict.fromkeys(chosen))


Boost = []


def standard_library():
    root = subprocess.run(["rustc", "--print", "sysroot"], cwd=ROOT, capture_output=True, encoding="utf-8", check=True).stdout.strip()
    page = read(os.path.join(root, "share", "doc", "rust", "COPYRIGHT-library.html"))
    page = re.sub(r"(?is)<(style|script|head).*?</\1>", "", page)
    page = re.sub(r"(?i)<(/p|/h\d|/li|/pre|br|/summary|/div)[^>]*>", "\n", page)
    page = html.unescape(re.sub(r"<[^>]+>", "", page))
    text = re.sub(r"\n\s*\n\s*\n+", "\n\n", "\n".join(line.rstrip() for line in page.splitlines())).strip()
    # It lists the libraries for every system. Only those that Rust has for Windows can be in CountLet.
    own, *others = text.split("\U0001F4E6 ")
    here = {re.sub(r"^lib(.*)-[0-9a-f]+\.rlib$", r"\1", f) for f in os.listdir(os.path.join(root, "lib", "rustlib", TARGET, "lib"))}
    kept = [o.strip() for o in others if re.sub(r"-\d+\.\d+.*", "", o.split()[0]).replace("-", "_") in here]
    if not kept:
        sys.exit("The list of Rust's own libraries has changed its form")
    return "\n\n".join([own.strip(), *kept])


def build():
    all_ = libraries()
    for p in all_:
        if p["license"] == "BSL-1.0":
            folder = os.path.dirname(p["manifest_path"])
            Boost.extend(read(f) for f in glob.glob(os.path.join(folder, "LICENSE*")) if SIGN["BSL-1.0"] in read(f))
    groups = {}
    for p in all_:
        names, bodies = texts(p)
        for body in bodies:
            groups.setdefault(body, []).append(f"{p['name']} {p['version']}  ({' and '.join(names)})\n    {p['repository'] or 'https://crates.io/crates/' + p['name']}")
    out = ["CountLet - third-party notices", "", "CountLet contains the software listed here. Each part belongs to its authors and is used under the licence",
           "shown with it. These licences do not cover CountLet's own code.", "",
           "The user interface is made with Slint (https://slint.dev), used under the GNU General Public License,",
           "version 3. CountLet itself is under the GNU Affero General Public License, version 3. Section 13 of both",
           "licences allows this combination.", ""]
    for body, users in groups.items():
        out += [LINE, *users, "-" * 80, "", body, ""]
    out += [LINE, "The Rust standard library", "    https://www.rust-lang.org", "-" * 80, "", standard_library(), ""]
    out += [LINE, "Inno Setup (in the installer and the uninstaller only)", "    https://jrsoftware.org", "-" * 80, "", read(os.path.join(INNO, "license.txt")), ""]
    return "\n".join(out), len(all_), len(groups)


if __name__ == "__main__":
    text, count, different = build()
    if "--check" in sys.argv:
        old = read(OUT) if os.path.exists(OUT) else ""
        if old != "\n".join(line.rstrip() for line in text.strip().splitlines()):
            sys.exit("THIRD-PARTY-NOTICES.txt is out of date. Run: python installer/notices.py")
        print("THIRD-PARTY-NOTICES.txt is up to date")
    else:
        with open(OUT, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        print(f"{count} libraries, {different} different texts, {len(text) // 1024} KB")
