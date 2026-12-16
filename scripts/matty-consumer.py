"""Pin Matty to a gpuicn release, or test the exact local candidate before publication.

    python3 scripts/matty-consumer.py ../matty 0.15.2 [--candidate]

Run without credentials on a clean Matty checkout. The candidate pin is temporary.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import time
import tomllib
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def package(packages):
    matches = [p for p in packages if p["name"] == "gpuicn"]
    require(len(matches) == 1, "Expected exactly one gpuicn package")
    return matches[0]


def published(version):
    # A newly published version may take a moment to appear.
    url = f"https://crates.io/api/v1/crates/gpuicn/{version}"
    request = urllib.request.Request(
        url, headers={"User-Agent": "gpuicn-release (https://github.com/karyalabs/gpuicn)"}
    )
    for attempt in range(10):
        try:
            with urllib.request.urlopen(request, timeout=20) as response:
                crate = json.load(response)["version"]
            break
        except urllib.error.URLError:
            if attempt == 9:
                raise
            time.sleep(15)
    require(crate["crate"] == "gpuicn" and crate["num"] == version and not crate["yanked"],
            "Unexpected or yanked gpuicn release")
    require(re.fullmatch("[0-9a-f]{64}", crate["checksum"]), "Invalid crates.io checksum")
    return crate["checksum"], crate["created_at"][:10]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("matty", type=Path)
    parser.add_argument("version")
    parser.add_argument("--candidate", action="store_true")
    args = parser.parse_args()
    matty, version = args.matty.resolve(), args.version
    require(re.fullmatch(r"\d+\.\d+\.\d+", version), "Expected a gpuicn release version")
    require(tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"] == version,
            "Wrong gpuicn checkout")
    manifest, lock, pins = (matty / name for name in ("Cargo.toml", "Cargo.lock", "docs/PINS.md"))
    original = manifest.read_text()
    current = package(tomllib.loads(lock.read_text())["package"])
    old = current["version"]
    require(current.get("source") == REGISTRY and re.fullmatch(r"\d+\.\d+\.\d+", old),
            "Matty must pin a crates.io release")
    require(tuple(map(int, version.split("."))) >= tuple(map(int, old.split("."))),
            "Refusing to downgrade Matty")
    pin = f'gpuicn = "={old}"'
    require(original.splitlines().count(pin) == 1, "Unexpected Matty workspace pin")
    target = f'gpuicn = "={version}"'
    if args.candidate:
        path = ROOT / "crates/ui"
        target = f'gpuicn = {{ version = "={version}", path = {json.dumps(str(path))} }}'
    else:
        expected, date = published(version)
        if old == version:
            require(current.get("checksum") == expected, "Existing pin has the wrong checksum")
            return
        doc = pins.read_text()
        marker = f"| gpuicn | `={old}` (tag `v{old}`)"
        rows = [row for row in doc.splitlines() if row.startswith(marker)]
        require(len(rows) == 1, "Unexpected docs/PINS.md row")
        row = rows[0]
        updated = row.rsplit("|", 2)[0].replace(marker, marker.replace(old, version))
        pins.write_text(doc.replace(row, f"{updated}| {date}, release automation |"))

    prepare = matty / "scripts/prepare-gpui.py"
    if prepare.is_file():
        subprocess.run([sys.executable, prepare], cwd=matty, check=True)
    manifest.write_text(original.replace("\n" + pin + "\n", "\n" + target + "\n"))
    # Resolve the changed requirement, retaining the rest of Matty's lockfile.
    for attempt in range(1 if args.candidate else 5):
        try:
            metadata = subprocess.check_output(["cargo", "metadata", "--format-version", "1"], cwd=matty)
            break
        except subprocess.CalledProcessError:
            if args.candidate or attempt == 4:
                raise
            # The sparse index can lag the web API immediately after publication.
            time.sleep(20)
    resolved = package(json.loads(metadata)["packages"])
    locked = package(tomllib.loads(lock.read_text())["package"])
    require(resolved["version"] == locked["version"] == version, "Wrong gpuicn version")
    if args.candidate:
        require(resolved["source"] is None and Path(resolved["manifest_path"]).resolve() == path / "Cargo.toml",
                "Cargo did not use the local gpuicn candidate")
    else:
        require(resolved["source"] == locked.get("source") == REGISTRY and locked.get("checksum") == expected,
                "gpuicn source or checksum differs from crates.io")


if __name__ == "__main__":
    main()
