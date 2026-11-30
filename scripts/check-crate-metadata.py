#!/usr/bin/env python3
"""Fails when a published crate would show an empty page on crates.io.

Every crate that is not `publish = false` needs a description, keywords, a
license, a repository and homepage, and a README of its own in its directory
that names the crate and holds a usage snippet. Run from anywhere:

    python3 scripts/check-crate-metadata.py
"""
import json
import pathlib
import subprocess
import sys

metadata = json.loads(
    subprocess.check_output(["cargo", "metadata", "--no-deps", "--format-version", "1"])
)
failures = []

for package in metadata["packages"]:
    if package["publish"] == []:
        continue
    name = package["name"]
    directory = pathlib.Path(package["manifest_path"]).parent

    for field in ("description", "license", "repository", "homepage", "documentation"):
        if not package.get(field):
            failures.append(f"{name}: no `{field}` in Cargo.toml")
    if not package["keywords"]:
        failures.append(f"{name}: no `keywords`")
    if not package["categories"]:
        failures.append(f"{name}: no `categories`")

    readme = package.get("readme")
    if readme != "README.md":
        failures.append(
            f'{name}: `readme` is {readme!r}; give the crate a README.md of its own and set readme = "README.md"'
        )
        continue
    path = directory / readme
    if not path.is_file():
        failures.append(f"{name}: {path} does not exist")
        continue
    text = path.read_text()
    if f"# {name}" not in text:
        failures.append(f"{name}: README.md does not start with the crate's name")
    if "```" not in text:
        failures.append(f"{name}: README.md has no usage snippet")
    if "docs.rs/" + name not in text:
        failures.append(f"{name}: README.md does not link its docs.rs page")

if failures:
    print("\n".join(failures))
    sys.exit(1)
print("every published crate has the metadata and README crates.io needs")
