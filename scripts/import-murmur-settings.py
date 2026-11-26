"""Copies the vocabulary and replacements of murmur for Mac into this app.

Reads murmur's `reglages.json` and this app's `settings_store.json`, and prints
the merged store on stdout. The app must be closed while its store is replaced.

    python3 scripts/import-murmur-settings.py reglages.json settings_store.json > merged.json
"""
import json
import sys


def merge(mac: dict, store: dict) -> dict:
    if not isinstance(store.get("settings"), dict):
        sys.exit("settings_store.json has no 'settings' object: run the app once first")
    words = mac.get("vocabulaire", [])
    rules = mac.get("remplacements", [])
    if not all(isinstance(w, str) for w in words):
        sys.exit("reglages.json: 'vocabulaire' must be a list of strings")
    if not all(isinstance(r, dict) and isinstance(r.get("de"), str) and isinstance(r.get("vers"), str) for r in rules):
        sys.exit("reglages.json: each 'remplacements' entry needs 'de' and 'vers' strings")
    store["settings"]["custom_words"] = [w for w in words if w.strip()]
    store["settings"]["text_replacements"] = [
        {"from": r["de"], "to": r["vers"]} for r in rules if r["de"].strip()
    ]
    return store


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    with open(sys.argv[1], encoding="utf-8") as f:
        mac = json.load(f)
    with open(sys.argv[2], encoding="utf-8") as f:
        store = json.load(f)
    json.dump(merge(mac, store), sys.stdout, ensure_ascii=False, indent=2)
