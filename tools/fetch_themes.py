#!/usr/bin/env python3
"""Downloads the public Obsidian theme list, stylesheets and licences into a folder, for
examples/build_catalog.rs. Only needed to refresh assets/themes.json; the app never does this.

    python3 tools/fetch_themes.py /tmp/themes
    cargo run --release --example build_catalog -- /tmp/themes
"""
import collections, concurrent.futures, json, pathlib, sys, urllib.error, urllib.request

RAW = "https://raw.githubusercontent.com"


def get(path):
    for _ in range(2):
        try:
            with urllib.request.urlopen(f"{RAW}/{path}", timeout=25) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
        except OSError:
            pass
    return None


def main():
    root = pathlib.Path(sys.argv[1])
    (root / "css").mkdir(parents=True, exist_ok=True)
    data = get("obsidianmd/obsidian-releases/HEAD/community-css-themes.json")
    (root / "list.json").write_bytes(data)
    themes = json.loads(data)

    def one(i):
        base = f"{themes[i]['repo']}/HEAD/"
        css = get(base + "theme.css") or get(base + "obsidian.css")
        if not css:
            return "missing"
        (root / f"css/{i:04}.css").write_bytes(css)
        for name in ("LICENSE", "LICENSE.md", "LICENSE.txt", "license", "LICENCE"):
            if text := get(base + name):
                (root / f"css/{i:04}.lic").write_bytes(text)
                break
        return "ok"

    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        print(collections.Counter(pool.map(one, range(len(themes)))))


main()
