#!/usr/bin/env python3
"""Build a read-only macOS app and test an isolated drag-to-Applications install."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile

from package import REPO, digest_file


MAC_SOURCES = Path(__file__).parent / "macos"
APP = "Sand Engine.app"
LAUNCHER = "SandEngine"
APP_ID = "com.ralphschuler.sand-engine"
ARCHES = {"macos-arm64": "arm64", "macos-x64": "x86_64"}


def run(*args, **kwargs):
    return subprocess.run([str(x) for x in args], check=True, **kwargs)


def plist_contents(version):
    return {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "Sand Engine",
        "CFBundleExecutable": LAUNCHER,
        "CFBundleIconFile": "SandEngine.icns",
        "CFBundleIdentifier": APP_ID,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Sand Engine",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "11.0",
        "NSHighResolutionCapable": True,
    }


def require_arch(path, expected):
    actual = run("xcrun", "lipo", path, "-archs", capture_output=True, text=True).stdout.split()
    if actual != [expected]:
        raise RuntimeError(f"Unexpected architectures in {path.name}: {actual}, expected {expected}")


def build_app(root, binary, arch, version):
    app = root / APP
    contents = app / "Contents"
    macos = contents / "MacOS"
    resource = contents / "Resources"
    macos.mkdir(parents=True)
    resource.mkdir()
    for executable in ("sand-host", "sand-update"):
        source = binary.with_name(executable)
        require_arch(source, arch)
        shutil.copy2(source, macos / executable)
    run("xcrun", "swiftc", "-O", "-target", f"{arch}-apple-macos11.0",
        "-framework", "AppKit", "-o", macos / LAUNCHER, MAC_SOURCES / "Launcher.swift")
    require_arch(macos / LAUNCHER, arch)
    run(sys.executable, MAC_SOURCES / "make_icon.py", resource / "SandEngine.icns")
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist_contents(version)))
    run("plutil", "-lint", contents / "Info.plist")

    demo = resource / "DemoMod"
    shutil.copytree(REPO / "packages/app/testdata/reference-home/core", demo / "core")
    (demo / "mod.json").write_text(json.dumps({
        "schema_version": 1, "id": "sand-engine-demo",
        "title": "Sand Engine Demo", "mod_version": "1.0.0",
    }), encoding="utf-8")
    shutil.copy2(REPO / "LICENSE", resource / "LICENSE")
    # Sign the controlled nested host before sealing the surrounding app.
    for executable in ("sand-host", "sand-update"):
        run("codesign", "--force", "--sign", "-", "--timestamp=none",
            "--identifier", f"{APP_ID}.{executable}", macos / executable)
    run("codesign", "--force", "--sign", "-", "--timestamp=none", app)
    run("codesign", "--verify", "--deep", "--strict", app)


def validate_app(app, version, home):
    home.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith(("SANDCLOCK_", "DYLD_"))}
    env["HOME"] = str(home)
    run("codesign", "--verify", "--deep", "--strict", app)
    launcher = app / "Contents" / "MacOS" / LAUNCHER
    checked = run(launcher, "--verify-bundle", capture_output=True, timeout=30, env=env)
    text = checked.stdout.decode().strip()
    if text != f"Sand Engine {version} launcher and bundled demo OK":
        raise RuntimeError(f"Launcher validation did not pass: {text}")
    updater = app / "Contents" / "MacOS" / "sand-update"
    run(updater, "--help", capture_output=True, timeout=15, env=env)
    blocked = subprocess.run([str(updater)], capture_output=True, timeout=15, check=False, env=env)
    if blocked.returncode == 0 or b"Refusing to replace anything inside Sand Engine.app" not in blocked.stderr:
        raise RuntimeError("Bundled updater exposed a self-replacement path")
    resources = app / "Contents" / "Resources"
    render = run(
        app / "Contents" / "MacOS" / "sand-host", "--home", resources / "DemoMod",
        "--offline", "--frames", "--cpu", "--still", capture_output=True, timeout=60, env=env,
    )
    if len(render.stdout) != 1280 * 400 * 4 or not any(render.stdout):
        raise RuntimeError("Bundled host did not render a non-empty demo frame")
    if (home / "Library/Application Support/Sand Engine Verified Host").exists():
        raise RuntimeError("Default offline launch created an update cache")
    print(text, flush=True)


def build_image(binary, arch, version, out):
    with tempfile.TemporaryDirectory(prefix="sand-engine-dmg-") as directory:
        root = Path(directory)
        payload = root / "payload"
        payload.mkdir()
        build_app(payload, binary, arch, version)
        (payload / "Applications").symlink_to("/Applications", target_is_directory=True)
        (payload / "Install Sand Engine.txt").write_text(
            "Drag Sand Engine.app onto the Applications shortcut, then open it in Applications.\n"
            "Choose Open Demo or choose a separate JSON mod folder like Sandclock.\n"
            "The application is ad-hoc signed, not Apple-notarized.\n",
            encoding="utf-8",
        )
        image = root / out.name
        run("hdiutil", "create", "-volname", "Sand Engine", "-fs", "HFS+", "-format", "UDZO",
            "-srcfolder", payload, image)
        run("hdiutil", "verify", image)
        mount = root / "mounted"
        mount.mkdir()
        run("hdiutil", "attach", image, "-readonly", "-nobrowse", "-noautoopen", "-mountpoint", mount)
        try:
            if (mount / "Applications").readlink().as_posix() != "/Applications":
                raise RuntimeError("Missing or incorrect Applications shortcut")
            mock_applications = root / "Test Applications"
            mock_applications.mkdir()
            destination = mock_applications / APP
            run("ditto", mount / APP, destination)
            validate_app(destination, version, root / "Test Home")
        finally:
            run("hdiutil", "detach", mount)
        shutil.copyfile(image, out)
    checksum = out.with_name(out.name + ".sha256")
    checksum.write_text(f"{digest_file(out)}  {out.name}\n", encoding="ascii", newline="\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--release", required=True)
    parser.add_argument("--target", choices=ARCHES, required=True)
    parser.add_argument("--expected-version", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"[a-z0-9][a-z0-9.-]*", args.release):
        parser.error("invalid release label")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.expected_version):
        parser.error("invalid app bundle version")
    if args.binary.name != "sand-host" or not args.binary.is_file() or args.binary.stat().st_mode & 0o111 == 0:
        parser.error("expected a built executable sand-host")
    args.out.mkdir(parents=True, exist_ok=True)
    image = args.out / f"sand-engine-{args.release}-{args.target}.dmg"
    build_image(args.binary, ARCHES[args.target], args.expected_version, image)
    print(f"Packaged and smoke-tested {image.name}")


if __name__ == "__main__":
    main()
