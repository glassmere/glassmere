#!/usr/bin/env python3
"""Fails when a published crate would show an empty page on crates.io.

Every crate that is not `publish = false` needs a description, keywords, a
license, a repository and homepage, and a README of its own in its directory
that names the crate and holds a usage snippet, and a copy of the
repository's LICENSE, because a package carries only its own folder. Its links must work from
crates.io, where a relative link is resolved against the crate's own folder
in the repository and so leads nowhere: every link in a README is absolute,
and a link into the repository names a path that exists in this checkout.
It also fails when `.github/dependabot.yml` targets a branch that origin lacks.
Run from anywhere:

    python3 scripts/check-crate-metadata.py
"""
import json
import os
import pathlib
import re
import subprocess
import sys
import tomllib

metadata = json.loads(
    subprocess.check_output(["cargo", "metadata", "--no-deps", "--format-version", "1"])
)
root = pathlib.Path(metadata["workspace_root"])
repository_links = re.compile(
    r"https://github\.com/glassmere/glassmere/(?:blob|tree)/main/([^)\s\"'>#]+)"
)
failures = []


def check_links(label, text):
    """Reports each link that crates.io or docs.rs would send to a 404."""
    # Code is not rendered as links, but a reference definition is one.
    text = re.sub(r"^(```|~~~).*?^\1", "", text, flags=re.M | re.S)
    for target in (
        re.findall(r"\]\(([^)\s]+)", text)
        + re.findall(r'(?:href|src)="([^"]+)"', text)
        + re.findall(r"^ {0,3}\[[^\]]+\]:\s*<?([^\s>]+)", text, flags=re.M)
    ):
        if not re.match(r"(https?://|mailto:|#)", target):
            failures.append(
                f"{label}: `{target}` is a relative link; crates.io resolves it "
                "against the crate's folder, so use the full "
                "https://github.com/glassmere/glassmere/blob/main/... address"
            )
    for path in repository_links.findall(text):
        if not (root / path.rstrip("/")).exists():
            failures.append(f"{label}: links `{path}`, which is not in the repository")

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
    text = path.read_text(encoding="utf-8")
    first = next((line for line in text.splitlines() if line.strip()), "")
    if not re.match(rf"#\s+{re.escape(name)}(?![\w-])", first):
        failures.append(f"{name}: README.md does not start with the heading `# {name}`")
    if "```" not in text:
        failures.append(f"{name}: README.md has no usage snippet")
    if not re.search(rf"docs\.rs/{re.escape(name)}(?![\w-])", text):
        failures.append(f"{name}: README.md does not link its docs.rs page")
    check_links(f"{name}: README.md", text)
    license_file = directory / "LICENSE"
    if not license_file.is_file() or license_file.read_text(encoding="utf-8") != (root / "LICENSE").read_text(encoding="utf-8"):
        failures.append(
            f"{name}: LICENSE is missing or differs from the repository's; the package must carry the license text (cp LICENSE {directory.relative_to(root)}/)"
        )

# Documentation comments are rendered by docs.rs, one crate at a time, so a
# relative link from one crate's page to another crate's leads nowhere there.
for source in sorted(root.glob("crates/*/src/**/*.rs")):
    for number, line in enumerate(source.read_text(encoding="utf-8").splitlines(), 1):
        if line.lstrip().startswith(("//!", "///")) and re.search(
            r"\]\((?:\.\./|\./)[^)]*\)", line
        ):
            failures.append(
                f"{source.relative_to(root)}:{number}: a documentation link by relative path "
                "does not resolve on docs.rs; use an intra-doc link or a full address"
            )

# The crates that hold unsafe code (glassmere-win32, glassmere-allocations,
# examples/embedded-firmware) cannot inherit the workspace lint table, so each
# carries a copy of its clippy list.
workspace_lints = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))[
    "workspace"
]["lints"]["clippy"]
for package in metadata["packages"]:
    manifest = tomllib.loads(
        pathlib.Path(package["manifest_path"]).read_text(encoding="utf-8")
    )
    lints = manifest.get("lints", {})
    if "clippy" in lints and lints["clippy"] != workspace_lints:
        failures.append(
            f"{package['name']}: `[lints.clippy]` differs from "
            "`[workspace.lints.clippy]` in the root Cargo.toml"
        )

# Dependabot opens its pull requests against `target-branch`, and a branch that
# is gone (a release that was merged) stops it without a word. Without a network
# or an `origin` it is skipped on a machine, and fails in CI, which has both.
try:
    heads = subprocess.run(
        ["git", "ls-remote", "--heads", "origin"],
        cwd=root,
        capture_output=True,
        text=True,
        timeout=30,
    )
except subprocess.TimeoutExpired:
    heads = None
if heads is None or heads.returncode != 0:
    unread = "Dependabot target branches could not be checked: origin could not be read"
    if os.environ.get("CI"):
        failures.append(unread)
    else:
        print(f"skipped: {unread}")
else:
    existing = {line.split("refs/heads/", 1)[1] for line in heads.stdout.splitlines()}
    configuration = (root / ".github/dependabot.yml").read_text(encoding="utf-8")
    for branch in sorted(set(re.findall(r"^\s*target-branch:\s*(\S+)", configuration, re.M))):
        if branch not in existing:
            failures.append(
                f".github/dependabot.yml: `target-branch: {branch}` is not a branch of origin; "
                "retarget it (see docs/releasing.md)"
            )

if failures:
    print("\n".join(failures))
    sys.exit(1)
print("every published crate has the metadata and README crates.io needs")
