#!/usr/bin/env python3
"""Archive sand-host and verify that the packaged executable can run a mod."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import zipfile


REPO = Path(__file__).resolve().parents[2]


def digest_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


def archive_binary(binary, release, target, out):
    if not re.fullmatch(r"[a-z0-9][a-z0-9.-]*", release):
        raise SystemExit("Invalid release ID")
    if not re.fullmatch(r"(macos|windows|linux)-(arm64|x64|armv7)", target):
        raise SystemExit("Invalid release platform")
    windows = target.startswith("windows-")
    executable = "sand-host.exe" if windows else "sand-host"
    updater = "sand-update.exe" if windows else "sand-update"
    updater_path = binary.with_name(updater)
    if not updater_path.is_file():
        raise SystemExit(f"Expected a built {updater}: {updater_path}")
    if not windows and not updater_path.stat().st_mode & 0o111:
        raise SystemExit(f"Updater is not executable: {updater_path}")
    if binary.name != executable or not binary.is_file():
        raise SystemExit(f"Expected a built {executable}: {binary}")
    if not windows and not binary.stat().st_mode & 0o111:
        raise SystemExit(f"Binary is not executable: {binary}")
    out.mkdir(parents=True, exist_ok=True)
    name = f"sand-engine-{release}-{target}"
    files = {
        executable: binary, updater: updater_path,
        "INSTALL.md": REPO / "INSTALL.md", "LICENSE": REPO / "LICENSE",
    }
    if windows:
        path = out / (name + ".zip")
        with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as bundle:
            for dest, source in files.items():
                bundle.write(source, arcname=f"{name}/{dest}")
    else:
        path = out / (name + ".tar.gz")
        with tarfile.open(path, "w:gz") as bundle:
            for dest, source in files.items():
                bundle.add(source, arcname=f"{name}/{dest}", recursive=False)
    path.with_name(path.name + ".sha256").write_text(
        f"{digest_file(path)}  {path.name}\n", encoding="ascii", newline="\n"
    )
    return path, f"{name}/{executable}"


def extract_executable(archive, member, directory):
    dest = directory / Path(member).name
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as bundle:
            dest.write_bytes(bundle.read(member))
    else:
        with tarfile.open(archive, "r:gz") as bundle:
            info = bundle.getmember(member)
            stream = bundle.extractfile(info)
            if not stream or not info.mode & 0o111:
                raise SystemExit(f"Archive lacks executable {member}")
            with stream:
                dest.write_bytes(stream.read())
            dest.chmod(info.mode & 0o777)
    return dest


def smoke(archive, member, runner, expected_version):
    with tempfile.TemporaryDirectory() as temp:
        dest = extract_executable(archive, member, Path(temp))
        updater_name = dest.name.replace("sand-host", "sand-update")
        updater_path = f"{member.rsplit('/', 1)[0]}/{updater_name}"
        updater = extract_executable(archive, updater_path, Path(temp))
        help_text = subprocess.run(
            [*runner, str(updater), "--help"], check=True, capture_output=True, timeout=30
        ).stdout
        if b"sand-update" not in help_text:
            raise SystemExit("Packaged updater failed preflight")
        command = [*runner, str(dest)]
        version = subprocess.run(
            command + ["--version"], check=True, capture_output=True, timeout=30
        ).stdout.decode().strip()
        if version != f"sand-host {expected_version}":
            raise SystemExit(f"Unexpected binary version: {version}")
        # Exercise the OS-specific local clock and ensure it returns a valid minute.
        minute = int(subprocess.run(
            command + ["--local-minute"], check=True, capture_output=True, timeout=30
        ).stdout)
        if not 0 <= minute <= 1439:
            raise SystemExit(f"Invalid local minute: {minute}")
        config = command + [
            "--home", str(REPO / "packages/app/testdata/reference-home"), "--offline"
        ]
        check = subprocess.run(config + ["--check"], check=True, capture_output=True, timeout=30)
        if b"OK " not in check.stderr:
            raise SystemExit(f"No mod validation reported: {check.stderr!r}")
        frame = subprocess.run(
            config + ["--headless", "--cpu", "--frames", "--still"],
            check=True, capture_output=True, timeout=90,
        ).stdout
        if len(frame) != 1280 * 400 * 4 or not any(frame):
            raise SystemExit(f"Expected one non-empty 1280 x 400 BGR0 frame, got {len(frame)} bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--release", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--updates-out", type=Path)
    parser.add_argument("--expected-version", required=True)
    parser.add_argument("--emulate-armv7", action="store_true")
    args = parser.parse_args()
    archive, member = archive_binary(args.binary, args.release, args.target, args.out)
    runner = ["qemu-arm", "-L", "/usr/arm-linux-gnueabihf"] if args.emulate_armv7 else []
    smoke(archive, member, runner, args.expected_version)
    if args.updates_out:
        args.updates_out.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(
            args.binary,
            args.updates_out / f"sand-engine-{args.release}-{args.target}-{args.binary.name}",
        )
    print(f"Packaged and smoke-tested {archive.name}")


if __name__ == "__main__":
    main()
