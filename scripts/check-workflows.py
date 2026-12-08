#!/usr/bin/env python3
"""Fails when a workflow or Dependabot file under .github is not valid YAML.

GitHub does not run a workflow it cannot parse, and a pull request then shows
no check for it at all, so a broken file passes as a green build. Needs PyYAML.
Run from anywhere:

    python3 scripts/check-workflows.py
"""
import pathlib
import sys

import yaml

root = pathlib.Path(__file__).resolve().parent.parent
failures = []
for path in sorted((root / ".github").rglob("*.yml")):
    try:
        yaml.safe_load(path.read_text(encoding="utf-8"))
    except yaml.YAMLError as error:
        failures.append(f"{path.relative_to(root)}: {error}")

if failures:
    sys.exit("\n".join(failures))
print("every file under .github parses as YAML")
