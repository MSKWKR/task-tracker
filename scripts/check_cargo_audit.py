#!/usr/bin/env python3
"""Fail CI when `cargo audit --json` reports a medium-or-worse vulnerability.

Policy (knowledge/security.md): medium+ (CVSS base score >= 4.0) blocks.
Advisories without a CVSS vector fail closed (treated as medium+), because
their severity is unknown. Low/none advisories are reported but pass.

Usage: cargo audit --json > audit.json; python3 scripts/check_cargo_audit.py audit.json
(cargo audit itself exits 1 when any vulnerability exists, including low
ones, so CI captures its JSON and lets this script decide.)
"""
import json
import math
import sys

MEDIUM_FLOOR = 4.0


def cvss31_base_score(vector: str) -> float | None:
    """CVSS v3.0/v3.1 base score from a vector string, or None if unparsable."""
    metrics = {}
    for part in vector.split("/"):
        if ":" in part:
            key, value = part.split(":", 1)
            metrics[key] = value
    try:
        av = {"N": 0.85, "A": 0.62, "L": 0.55, "P": 0.2}[metrics["AV"]]
        ac = {"L": 0.77, "H": 0.44}[metrics["AC"]]
        ui = {"N": 0.85, "R": 0.62}[metrics["UI"]]
        scope_changed = metrics["S"] == "C"
        pr_table = (
            {"N": 0.85, "L": 0.68, "H": 0.5}
            if scope_changed
            else {"N": 0.85, "L": 0.62, "H": 0.27}
        )
        pr = pr_table[metrics["PR"]]
        c = {"N": 0.0, "L": 0.22, "H": 0.56}[metrics["C"]]
        i = {"N": 0.0, "L": 0.22, "H": 0.56}[metrics["I"]]
        a = {"N": 0.0, "L": 0.22, "H": 0.56}[metrics["A"]]
    except KeyError:
        return None
    isc_base = 1 - (1 - c) * (1 - i) * (1 - a)
    if scope_changed:
        isc = 7.52 * (isc_base - 0.029) - 3.25 * (isc_base - 0.02) ** 15
    else:
        isc = 6.42 * isc_base
    exploitability = 8.22 * av * ac * pr * ui
    if isc <= 0:
        return 0.0
    if scope_changed:
        score = min(1.08 * (isc + exploitability), 10.0)
    else:
        score = min(isc + exploitability, 10.0)
    # CVSS round-up to one decimal.
    return math.ceil(score * 10 - 1e-9) / 10


def main(path: str) -> int:
    try:
        with open(path) as fh:
            report = json.load(fh)
    except (OSError, json.JSONDecodeError) as exc:
        print(f"cargo audit gate: cannot read {path}: {exc}", file=sys.stderr)
        return 2
    # A report without this list means cargo audit broke or changed its format.
    # That says nothing about vulnerabilities, so it must not pass.
    try:
        vulns = report["vulnerabilities"]["list"]
        if not isinstance(vulns, list):
            raise TypeError
    except (KeyError, TypeError):
        print(f"cargo audit gate: {path} is not a cargo audit report", file=sys.stderr)
        return 2
    blocking, passing = [], []
    for vuln in vulns:
        advisory = vuln.get("advisory", {})
        package = vuln.get("package", {})
        label = f"{advisory.get('id', '?')} {package.get('name', '?')} {package.get('version', '?')}"
        score = cvss31_base_score(advisory.get("cvss") or "")
        if score is None:
            blocking.append(f"{label} (no CVSS vector; failing closed)")
        elif score >= MEDIUM_FLOOR:
            blocking.append(f"{label} (CVSS {score:.1f})")
        else:
            passing.append(f"{label} (CVSS {score:.1f}, below medium)")
    for line in passing:
        print(f"cargo audit: {line}")
    if blocking:
        print("cargo audit gate FAILED — medium-or-worse vulnerabilities:", file=sys.stderr)
        for line in blocking:
            print(f"  {line}", file=sys.stderr)
        return 1
    print(f"cargo audit gate passed ({len(vulns)} advisories, none medium+).")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else "audit.json"))
