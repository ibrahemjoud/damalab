#!/usr/bin/env python3
"""Convert a selected Open Reaction Database Parquet shard to DamaLab JSON.

This is a build-time conversion helper, not a runtime dependency. It requires
the optional `ord_schema` Python package (Apache-2.0) to decode the ORD
Protocol Buffers rows. The raw Parquet file and its licence remain unchanged
under data/imported/; the generated JSON is a derived, loss-limited lookup
catalog containing only the fields needed for reaction-reference display.

Usage:
  python3 scripts/extract_ord_catalog.py RAW.parquet OUTPUT.json
"""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

from ord_schema.datasets import load_dataset
from ord_schema.proto import reaction_pb2


def enum_field_name(message, field_name: str) -> str:
    field = message.DESCRIPTOR.fields_by_name[field_name]
    number = int(getattr(message, field_name))
    return field.enum_type.values_by_number[number].name


def amount_dict(amount):
    for field in ("moles", "volume", "mass"):
        if amount.HasField(field):
            sub = getattr(amount, field)
            if sub.HasField("value"):
                return field, float(sub.value), enum_field_name(sub, "units")
    return None


def component_dict(component):
    smiles = None
    name = None
    for identifier in component.identifiers:
        kind = enum_field_name(identifier, "type")
        if kind in ("SMILES", "CXSMILES") and smiles is None:
            smiles = identifier.value
        if kind in ("NAME", "IUPAC_NAME") and name is None:
            name = identifier.value
    result = {
        "role": enum_field_name(component, "reaction_role"),
        "smiles": smiles,
        "name": name,
        "is_limiting": bool(component.is_limiting),
    }
    amount = amount_dict(component.amount)
    if amount is not None:
        field, value, unit = amount
        result["amount_kind"] = field
        result["amount_value"] = value
        result["amount_unit"] = unit
    return result


def product_dict(product):
    smiles = None
    name = None
    for identifier in product.identifiers:
        kind = enum_field_name(identifier, "type")
        if kind in ("SMILES", "CXSMILES") and smiles is None:
            smiles = identifier.value
        if kind in ("NAME", "IUPAC_NAME") and name is None:
            name = identifier.value
    yield_percent = None
    for measurement in product.measurements:
        if enum_field_name(measurement, "type") == "YIELD" and measurement.HasField("percentage"):
            yield_percent = float(measurement.percentage.value)
    return {
        "role": enum_field_name(product, "reaction_role"),
        "smiles": smiles,
        "name": name,
        "is_desired_product": bool(product.is_desired_product),
        "yield_percent": yield_percent,
    }


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    raw_path = Path(sys.argv[1])
    output_path = Path(sys.argv[2])
    raw = raw_path.read_bytes()
    dataset = load_dataset(str(raw_path), as_dataset=True)
    entries = []
    for reaction in dataset.reactions:
        inputs = []
        for label, input_value in reaction.inputs.items():
            for component in input_value.components:
                item = component_dict(component)
                item["label"] = label
                inputs.append(item)
        products = []
        for outcome in reaction.outcomes:
            for product in outcome.products:
                products.append(product_dict(product))
        temperature = None
        if reaction.conditions.HasField("temperature") and reaction.conditions.temperature.HasField(
            "setpoint"
        ):
            setpoint = reaction.conditions.temperature.setpoint
            temperature = {
                "value": float(setpoint.value),
                "unit": enum_field_name(setpoint, "units"),
            }
        reaction_time = None
        if reaction.outcomes:
            for outcome in reaction.outcomes:
                if outcome.HasField("reaction_time"):
                    reaction_time = {
                        "value": float(outcome.reaction_time.value),
                        "unit": enum_field_name(outcome.reaction_time, "units"),
                    }
                    break
        entries.append(
            {
                "reaction_id": reaction.reaction_id,
                "provenance_doi": reaction.provenance.doi or None,
                "provenance_publication_url": reaction.provenance.publication_url or None,
                "inputs": inputs,
                "products": products,
                "temperature": temperature,
                "reaction_time": reaction_time,
            }
        )
    catalog = {
        "schema_version": 1,
        "dataset_id": dataset.dataset_id,
        "name": dataset.name,
        "description": dataset.description,
        "source_repository": "https://github.com/open-reaction-database/ord-data",
        "source_commit": "5274485bd65df23794517aef6a3f6e0ac982a8ce",
        "source_path": "data/4d/ord_dataset-4d431564f3ef4e9c91d8da5836f4eae6.parquet",
        "raw_sha256": hashlib.sha256(raw).hexdigest(),
        "licence": "CC-BY-SA-4.0",
        "citation": "Kearnes, S. M. et al. (2021) The Open Reaction Database. J. Am. Chem. Soc. 143(45), 18820-18826, doi:10.1021/jacs.1c09820; dataset DOI 10.5281/zenodo.4321713.",
        "entries": entries,
    }
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {len(entries)} ORD reaction entries to {output_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
