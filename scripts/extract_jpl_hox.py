#!/usr/bin/env python3
"""Extract Table 1B HOx bimolecular recommendations from JPL Publication 19-5.

Requires `pdftotext` (poppler-utils). The raw publication PDF stays unchanged
under data/imported/; this script produces a small, audit-traceable JSON
catalog of the clean single-line rows of Table 1B only. Numeric values retain
raw source spelling plus parsed values. No other tables are auto-parsed.

Usage:
  python3 scripts/extract_jpl_hox.py JPL_PDF OUTPUT.json
"""

from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROW = re.compile(
    r"^\s{2,}(?P<rxn>.+?→.+?)\s{2,}"
    r"(?P<temp>\d{2,4}(?:[–-]\d{2,4})?)\s+"
    r"(?P<a>\d+(?:\.\d+)?×10[–−-]\d+)\s+"
    r"(?P<er>[–−-]?\d+(?:\.\d+)?)\s+"
    r"(?P<k>\d+(?:\.\d+)?×10[–−-]\d+)\s+"
    r"(?P<f>\d+(?:\.\d+)?)\s+"
    r"(?P<g>\d+)\s+"
    r"(?P<note>[A-Z]\d+)\s*$"
)


def parse_sci(raw: str) -> float:
    return float(raw.replace("×10", "e").replace("–", "-").replace("−", "-"))


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    pdf_path = Path(sys.argv[1])
    output_path = Path(sys.argv[2])
    text = subprocess.run(
        ["pdftotext", "-layout", str(pdf_path), "-"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    pages = text.split("\f")
    entries = []
    for page_index, page_text in enumerate(pages, start=1):
        lines = page_text.splitlines()
        start = None
        end = len(lines)
        for index, line in enumerate(lines):
            if "Table 1B: HOx Reactions" in line and "...." not in line:
                start = index + 1
                continue
            if start is not None and "Notes: HOx Reactions" in line and "...." not in line:
                end = index
                break
        if start is None:
            continue
        for line in lines[start:end]:
            match = ROW.match(line)
            if not match:
                continue
            data = match.groupdict()
            if "–" in data["temp"]:
                low, high = data["temp"].split("–", 1)
            elif "-" in data["temp"]:
                low, high = data["temp"].split("-", 1)
            else:
                low = high = data["temp"]
            reaction = re.sub(r"\s+", " ", data["rxn"]).strip()
            reaction = re.sub(r"\s*\+\s*", " + ", reaction)
            entries.append(
                {
                    "id": f"JPL19-1B-{data['note']}",
                    "reaction": reaction,
                    "temperature_min_k": float(low),
                    "temperature_max_k": float(high),
                    "a_factor": {"raw": data["a"], "value": parse_sci(data["a"])},
                    "e_over_r_k": float(data["er"].replace("–", "-").replace("−", "-")),
                    "k_298": {"raw": data["k"], "value": parse_sci(data["k"])},
                    "f_298": float(data["f"]),
                    "g_k": float(data["g"]),
                    "note": data["note"],
                    "source_table": "Table 1B: HOx Reactions",
                    "source_page_pdf": page_index,
                    "source_text": line.strip(),
                }
            )
    entries.sort(key=lambda entry: entry["note"])
    catalog = {
        "schema_version": 1,
        "dataset_id": "nasa-jpl-evaluation-19-2020",
        "licence": "CC0-1.0",
        "licence_note": "JPL Open Repository dataset metadata records CC0 1.0; the archived PDF title page also carries 'Copyright 2019, California Institute of Technology... All rights reserved.' Both are preserved; owner instructed use of this dataset on 2026-12-30.",
        "citation": "Burkholder, J. B., Sander, S. P., Abbatt, J. P. D., Barker, J. R., Cappa, C., Crounse, J. D., Dibble, T. S., Huie, R. E., Kolb, C. E., Kurylo, M. J., Orkin, V. L., Percival, C. J., Wilmouth, D. M., & Wine, P. H. (2020). Chemical Kinetics and Photochemical Data for Use in Atmospheric Studies, Evaluation No. 19 (JPL Publication 19-5). Jet Propulsion Laboratory.",
        "evaluation_number": 19,
        "publication": "JPL Publication 19-5 (May 2020), Evaluation Number 19",
        "table": "Table 1B: HOx Reactions",
        "units": {
            "rate_constant": "cm3 molecule-1 s-1",
            "e_over_r": "K",
            "temperature": "K",
            "uncertainty_factor": "1",
            "g": "K (used in the publication's f(T) expression)",
        },
        "entries": entries,
    }
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {len(entries)} JPL Table 1B HOx rows to {output_path}")
    print("pdf sha256", hashlib.sha256(pdf_path.read_bytes()).hexdigest())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
