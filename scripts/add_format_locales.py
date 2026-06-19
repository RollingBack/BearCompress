#!/usr/bin/env python3
"""Add archive format option labels to all locale JSON files."""

import json
from pathlib import Path

LOCALES = Path(__file__).resolve().parents[1] / "crates/bearcompress-egui/locales"

COMMON = {
    "format.seven_z": ".7z",
    "format.zip": ".zip",
    "format.tar_gz": ".tar.gz",
    "format.tar_xz": ".tar.xz",
    "format.tar": ".tar",
}

TRANSLATIONS: dict[str, dict[str, str]] = {
    "en": {
        "format.zstd": ".tar.zst / .zst (ZSTD, recommended)",
        "format.zstd_short": ".tar.zst (recommended)",
    },
    "zh": {
        "format.zstd": ".tar.zst / .zst (ZSTD，推荐)",
        "format.zstd_short": ".tar.zst（推荐）",
    },
    "ja": {
        "format.zstd": ".tar.zst / .zst (ZSTD、おすすめ)",
        "format.zstd_short": ".tar.zst（おすすめ）",
    },
    "ko": {
        "format.zstd": ".tar.zst / .zst (ZSTD, 권장)",
        "format.zstd_short": ".tar.zst (권장)",
    },
    "de": {
        "format.zstd": ".tar.zst / .zst (ZSTD, empfohlen)",
        "format.zstd_short": ".tar.zst (empfohlen)",
    },
    "fr": {
        "format.zstd": ".tar.zst / .zst (ZSTD, recommandé)",
        "format.zstd_short": ".tar.zst (recommandé)",
    },
    "es": {
        "format.zstd": ".tar.zst / .zst (ZSTD, recomendado)",
        "format.zstd_short": ".tar.zst (recomendado)",
    },
    "pt": {
        "format.zstd": ".tar.zst / .zst (ZSTD, recomendado)",
        "format.zstd_short": ".tar.zst (recomendado)",
    },
    "ru": {
        "format.zstd": ".tar.zst / .zst (ZSTD, рекомендуется)",
        "format.zstd_short": ".tar.zst (рекомендуется)",
    },
    "tr": {
        "format.zstd": ".tar.zst / .zst (ZSTD, önerilen)",
        "format.zstd_short": ".tar.zst (önerilen)",
    },
    "vi": {
        "format.zstd": ".tar.zst / .zst (ZSTD, khuyến nghị)",
        "format.zstd_short": ".tar.zst (khuyến nghị)",
    },
    "th": {
        "format.zstd": ".tar.zst / .zst (ZSTD, แนะนำ)",
        "format.zstd_short": ".tar.zst (แนะนำ)",
    },
    "lo": {
        "format.zstd": ".tar.zst / .zst (ZSTD, ແນະນຳ)",
        "format.zstd_short": ".tar.zst (ແນະນຳ)",
    },
    "kk": {
        "format.zstd": ".tar.zst / .zst (ZSTD, ұсынылады)",
        "format.zstd_short": ".tar.zst (ұсынылады)",
    },
    "uz": {
        "format.zstd": ".tar.zst / .zst (ZSTD, tavsiya etiladi)",
        "format.zstd_short": ".tar.zst (tavsiya etiladi)",
    },
    "uk": {
        "format.zstd": ".tar.zst / .zst (ZSTD, рекомендовано)",
        "format.zstd_short": ".tar.zst (рекомендовано)",
    },
}


def main() -> None:
    for lang in TRANSLATIONS:
        path = LOCALES / f"{lang}.json"
        data = json.loads(path.read_text(encoding="utf-8"))
        data.update(COMMON)
        data.update(TRANSLATIONS[lang])
        path.write_text(
            json.dumps(data, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        print(f"{path.name}: {len(data)} keys")


if __name__ == "__main__":
    main()
