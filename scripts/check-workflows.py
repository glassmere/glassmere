#!/usr/bin/env python3
"""Fails when a workflow or Dependabot file under .github is not valid YAML, or
repeats a key, which PyYAML takes and GitHub does not.

GitHub does not run a workflow it cannot parse, and a pull request then shows
no check for it at all, so a broken file passes as a green build. Needs PyYAML.
Run from anywhere:

    python3 scripts/check-workflows.py
"""
import pathlib
import sys

import yaml


class UniqueKeys(yaml.SafeLoader):
    def construct_mapping(self, node, deep=False):
        seen = set()
        for key in (key for key, _ in node.value if isinstance(key, yaml.ScalarNode)):
            if key.value in seen:
                raise yaml.constructor.ConstructorError(None, None, f"duplicate key {key.value!r}", key.start_mark)
            seen.add(key.value)
        return super().construct_mapping(node, deep)


root = pathlib.Path(__file__).resolve().parent.parent
failures = []
for path in sorted((root / ".github").rglob("*.yml")):
    try:
        yaml.load(path.read_text(encoding="utf-8"), UniqueKeys)
    except yaml.YAMLError as error:
        failures.append(f"{path.relative_to(root)}: {error}")

if failures:
    sys.exit("\n".join(failures))
print("every file under .github parses as YAML")
