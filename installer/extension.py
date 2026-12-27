"""Packs the browser extension for each kind of browser: dist/CountLet-Extension-Chrome.zip and -Firefox.zip.

The files inside are those of this repository with its LICENSE and NOTICE, with the same times and line ends everywhere, so anybody can compare a
release with it. The zips themselves may differ in their packing if another version of Python makes them.

With `store` it makes dist/CountLet-Extension-Store.zip instead, for the Chrome Web Store and the store of Edge. They refuse
the "key" that gives the extension its fixed name outside of them (docs/STORES.md)."""
import json, pathlib, sys, zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "extension"
MANIFESTS = {"Chrome": "manifest.json", "Firefox": "manifest.firefox.json"}


def pack(kind, to, store=False):
    files = {p.name: p.read_bytes() for p in sorted(SOURCE.iterdir()) if p.name not in MANIFESTS.values()}
    files["manifest.json"] = (SOURCE / MANIFESTS[kind]).read_bytes()
    # The extension is handed out by itself, so its licence goes with it.
    files.update({f"{name}.txt": (ROOT / name).read_bytes() for name in ("LICENSE", "NOTICE")})
    if store:
        manifest = json.loads(files["manifest.json"])
        del manifest["key"]
        files["manifest.json"] = json.dumps(manifest, indent=2).encode()
    with zipfile.ZipFile(to, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in sorted(files.items()):
            # Git may give text other line ends on another computer.
            if not name.endswith(".png"):
                data = data.replace(b"\r\n", b"\n")
            entry = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
            entry.compress_type, entry.external_attr = zipfile.ZIP_DEFLATED, 0o644 << 16
            z.writestr(entry, data)


versions = {json.loads((SOURCE / m).read_text("utf-8"))["version"] for m in MANIFESTS.values()}
if len(versions) != 1:
    sys.exit(f"The manifests have different versions: {versions}")
(ROOT / "dist").mkdir(exist_ok=True)
if sys.argv[1:] == ["store"]:
    pack("Chrome", ROOT / "dist" / "CountLet-Extension-Store.zip", True)
    sys.exit()
for kind in MANIFESTS:
    pack(kind, ROOT / "dist" / f"CountLet-Extension-{kind}.zip")
