#!/usr/bin/env python3
"""Sign the auto-update manifest without writing the signing key into the checkout."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

MANIFEST = "sand-engine-update-v1.json"
ED25519_SPKI_PREFIX = bytes.fromhex("302a300506032b6570032100")
MAX_BINARY_SIZE = 32 * 1024 * 1024
REPO = Path(__file__).resolve().parents[2]


def sign(inputs, tag, public_key, signing_pem):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag, flags=re.ASCII):
        raise SystemExit("Expected a stable version tag")
    if not re.fullmatch(r"[a-f0-9]{64}", public_key, flags=re.ASCII) or not signing_pem:
        raise SystemExit("Signed updates require both public and private Ed25519 keys")

    expected = {}
    manifest = {
        "schema": 1, "product": "ralphschuler/sand-engine",
        "version": tag[1:], "artifacts": {},
    }
    for target in json.loads((REPO / ".github/release/targets.json").read_text()):
        platform = target["name"]
        executable = "sand-host.exe" if platform.startswith("windows-") else "sand-host"
        name = f"sand-engine-{tag}-{platform}-{executable}"
        expected[name] = platform
    if {p.name for p in inputs.iterdir()} != set(expected):
        raise SystemExit("Expected exactly one binary for each release target")
    for name, platform in expected.items():
        path = inputs / name
        size = path.stat().st_size
        if not path.is_file() or path.is_symlink() or not 0 < size <= MAX_BINARY_SIZE:
            raise SystemExit(f"Invalid staged executable: {name}")
        manifest["artifacts"][platform] = {
            "size": size, "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        }

    with tempfile.TemporaryDirectory(prefix="sand-release-signing-") as temp:
        key = Path(temp, "signing.pem")
        key.touch(mode=0o600)
        key.write_text(signing_pem, encoding="utf-8")
        actual_key = subprocess.check_output(
            ["openssl", "pkey", "-in", str(key), "-pubout", "-outform", "DER"]
        )
        if actual_key != ED25519_SPKI_PREFIX + bytes.fromhex(public_key):
            raise SystemExit("Signing key does not match the pinned public key")
        pending = Path(temp, MANIFEST)
        pending.write_text(json.dumps(manifest, separators=(",", ":"), sort_keys=True), encoding="utf-8")
        signature = pending.with_suffix(".json.sig")
        subprocess.run(
            ["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", str(key),
             "-in", str(pending), "-out", str(signature)],
            check=True,
        )
        data = signature.read_bytes()
        if len(data) != 64:
            raise SystemExit("Invalid Ed25519 signature size")
        (inputs / MANIFEST).write_bytes(pending.read_bytes())
        (inputs / signature.name).write_bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs", type=Path, required=True)
    parser.add_argument("--tag", required=True)
    args = parser.parse_args()
    sign(args.inputs, args.tag, os.environ.get("UPDATE_PUBLIC_KEY", ""),
         os.environ.get("UPDATE_PRIVATE_KEY", ""))


if __name__ == "__main__":
    main()
