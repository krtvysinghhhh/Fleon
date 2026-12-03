"""Create reproducible Fleon source, SBOM, provenance, and checksums."""
import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]


def git(*arguments):
    return subprocess.check_output(["git", *arguments], cwd=ROOT).decode().strip()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    package = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
    version = package["version"]
    prefix = f"Fleon-{version}/"
    commit = git("rev-parse", "HEAD")
    epoch = int(git("show", "-s", "--format=%ct", "HEAD"))
    paths = sorted(filter(None, git("ls-files", "-z").split("\0")))
    files = [
        (path, subprocess.check_output(["git", "show", f"HEAD:{path}"], cwd=ROOT))
        for path in paths
    ]

    archive = args.output / f"Fleon-{version}.tar.gz"
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tar:
        for path, data in files:
            info = tarfile.TarInfo(prefix + path)
            info.size = len(data)
            info.mtime = epoch
            info.mode = 0o755 if path.endswith((".py", ".mjs")) else 0o644
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            tar.addfile(info, io.BytesIO(data))
    with archive.open("wb") as stream, gzip.GzipFile(
        filename="", fileobj=stream, mode="wb", mtime=0
    ) as zipped:
        zipped.write(raw.getvalue())

    sbom = args.output / f"Fleon-{version}.sbom.json"
    sbom.write_text(json.dumps({
        "format": "Fleon source inventory 1",
        "package": {"name": package["name"], "version": version, "license": package["license"]},
        "source_commit": commit,
        "files": [{"path": path, "sha256": digest(data), "size": len(data)} for path, data in files],
        "rust_dependencies": [],
    }, sort_keys=True, indent=2) + "\n")
    provenance = args.output / f"Fleon-{version}.provenance.json"
    provenance.write_text(json.dumps({
        "format": "Fleon source provenance 1",
        "source_commit": commit,
        "source_date_epoch": epoch,
        "builder": "release/build.py",
        "archive_sha256": digest(archive.read_bytes()),
    }, sort_keys=True, indent=2) + "\n")
    artifacts = [archive, sbom, provenance]
    checksums = args.output / "SHA256SUMS"
    checksums.write_text("".join(f"{digest(path.read_bytes())}  {path.name}\n" for path in artifacts))
    print(f"created {len(artifacts)} artifacts and SHA256SUMS for {commit}")


if __name__ == "__main__":
    main()
