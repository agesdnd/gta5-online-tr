#!/usr/bin/env python3
"""Extracts English UI strings from t(lang, "...", "...") calls into lang/template.json."""
import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC_DIR = ROOT / "src"
OUT_PATH = ROOT / "lang" / "template.json"

PATTERN = re.compile(
    r'\bt\(\s*[a-zA-Z0-9_.]+\s*,\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)',
    re.S,
)


def unescape_rust_str(s: str) -> str:
    return (
        s.replace('\\"', '"')
        .replace("\\n", "\n")
        .replace("\\r", "\r")
        .replace("\\t", "\t")
        .replace("\\\\", "\\")
    )


def main() -> None:
    keys: set[str] = set()
    for path in sorted(SRC_DIR.rglob("*.rs")):
        text = path.read_text(encoding="utf-8")
        for m in PATTERN.finditer(text):
            en = unescape_rust_str(m.group(2))
            if en.strip():
                keys.add(en)

    OUT_PATH.parent.mkdir(parents=True, exist_ok=True)
    template = {k: "" for k in sorted(keys)}
    OUT_PATH.write_text(
        json.dumps(template, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"Wrote {len(template)} UI strings to {OUT_PATH}")


if __name__ == "__main__":
    main()
