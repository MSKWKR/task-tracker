#!/usr/bin/env python3
"""Offline unit tests for the cargo-audit medium+ gate. Run: python3 -m unittest scripts.test_check_cargo_audit (from repo root) or directly."""
import json
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from check_cargo_audit import cvss31_base_score, main


class CvssTest(unittest.TestCase):
    def test_known_vectors(self):
        # AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H = 9.8 critical
        self.assertEqual(
            cvss31_base_score("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H"), 9.8
        )
        # AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H = 7.5 high (DoS)
        self.assertEqual(
            cvss31_base_score("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H"), 7.5
        )
        # AV:L/AC:H/PR:H/UI:R/S:U/C:L/I:N/A:N = 1.8 low
        self.assertEqual(
            cvss31_base_score("CVSS:3.1/AV:L/AC:H/PR:H/UI:R/S:U/C:L/I:N/A:N"), 1.8
        )
        self.assertIsNone(cvss31_base_score(""))
        self.assertIsNone(cvss31_base_score("garbage"))


class GateTest(unittest.TestCase):
    def run_gate(self, vulns):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as fh:
            json.dump({"vulnerabilities": {"list": vulns}}, fh)
            path = fh.name
        try:
            return main(path)
        finally:
            os.unlink(path)

    def vuln(self, cvss):
        return {
            "advisory": {"id": "RUSTSEC-0000-0000", "cvss": cvss},
            "package": {"name": "example", "version": "1.0.0"},
        }

    def test_clean_passes(self):
        self.assertEqual(self.run_gate([]), 0)

    def test_low_passes_medium_blocks(self):
        low = self.vuln("CVSS:3.1/AV:L/AC:H/PR:H/UI:R/S:U/C:L/I:N/A:N")
        self.assertEqual(self.run_gate([low]), 0)
        # AV:N/AC:L/PR:N/UI:R/S:U/C:L/I:L/A:N = 5.4 medium
        medium = self.vuln("CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:U/C:L/I:L/A:N")
        self.assertEqual(self.run_gate([medium]), 1)

    def test_unexpected_report_fails_closed(self):
        for report in ({}, {"vulnerabilities": {}}, {"vulnerabilities": None}, []):
            with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as fh:
                json.dump(report, fh)
            try:
                self.assertEqual(main(fh.name), 2, report)
            finally:
                os.unlink(fh.name)

    def test_missing_cvss_fails_closed(self):
        self.assertEqual(self.run_gate([self.vuln(None)]), 1)


if __name__ == "__main__":
    unittest.main()
