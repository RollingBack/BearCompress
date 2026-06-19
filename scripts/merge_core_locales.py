#!/usr/bin/env python3
"""Merge core i18n keys into all locale JSON files."""

import json
from pathlib import Path

LOCALES = Path(__file__).resolve().parents[1] / "crates/bearcompress-egui/locales"
EXTRA_EN = json.loads((LOCALES / "core_extra_en.json").read_text(encoding="utf-8"))
EXTRA_ZH = json.loads((LOCALES / "core_extra_zh.json").read_text(encoding="utf-8"))


def load_extra(stem: str) -> dict:
    path = LOCALES / f"core_extra_{stem}.json"
    if path.exists():
        return json.loads(path.read_text(encoding="utf-8"))
    if stem == "zh":
        return EXTRA_ZH
    return EXTRA_EN


for path in sorted(LOCALES.glob("*.json")):
    if path.name.startswith("core_extra"):
        continue
    data = json.loads(path.read_text(encoding="utf-8"))
    extra = load_extra(path.stem)
    data.update(extra)
    path.write_text(
        json.dumps(data, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"merged {path.name} ({len(data)} keys)")
