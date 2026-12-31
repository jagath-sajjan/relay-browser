"""Build a local release archive with native runtime requirements and licenses."""

import argparse
import hashlib
import json
import os
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
import zipfile
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
SDK_HASH = "56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db"


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def licenses(packages, target, folder):
    tree = output("cargo", "tree", "--locked", "--target", target, "--edges", "normal",
                  "--prefix", "none", "--format", "{p}")
    selected = {tuple(line.split()[:2]) for line in tree.splitlines()}
    texts = defaultdict(list)
    notices = [(ROOT / "assets/NOTICE.txt").read_text(encoding="utf8")]
    for package in packages:
        name, version = package["name"], package["version"]
        if not package["source"] or (name, "v" + version) not in selected:
            continue
        crate = f"{name} {version}"
        notices.append(f"{crate}   {package['license']}\nhttps://crates.io/crates/{name}/{version}")
        path = Path(package["manifest_path"]).parent
        files = [f for f in sorted(path.iterdir()) if f.is_file()
                 and f.name.upper().startswith(("LICENSE", "LICENCE", "NOTICE", "COPYING"))]
        if not files and not name.startswith(("block2", "objc2", "dispatch2", "webview2-com", "dlopen2")):
            raise ValueError(f"Review missing license for {crate}")
        for file in files:
            texts[file.read_text(encoding="utf8").strip()].append(crate)
    for text, names in texts.items():
        notices.append(", ".join(names) + "\n\n" + text)
    sysroot = Path(output(os.environ.get("RUSTC", "rustc"), "--print", "sysroot"))
    rust = sysroot / "share/doc/rust/COPYRIGHT-library.html"
    if rust.exists():
        shutil.copyfile(rust, folder / rust.name)
    else:
        notices.append((sysroot / "LICENSE-MIT").read_text(encoding="utf8"))
    (folder / "THIRD_PARTY.txt").write_text("\n\n".join(notices), encoding="utf8")
    for source in ["LICENSE", "assets/OFL.txt"]:
        shutil.copy(ROOT / source, folder)


def macos(parent, binary, version):
    app = parent / "RELAY.app"
    contents = app / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True)
    (contents / "MacOS").mkdir()
    shutil.copy(binary, contents / "MacOS/relay")
    metadata = {
        "CFBundleName": "RELAY", "CFBundleExecutable": "relay",
        "CFBundleIdentifier": "io.github.jagath-sajjan.relay",
        "CFBundlePackageType": "APPL", "CFBundleIconFile": "relay.icns",
        "CFBundleVersion": version, "CFBundleShortVersionString": version,
        "LSMinimumSystemVersion": "13.3", "NSHighResolutionCapable": True,
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(metadata))
    icons = parent.parent / "relay.iconset"
    icons.mkdir()
    for size in (16, 32, 128, 256, 512):
        for factor in (1, 2):
            suffix = "@2x" if factor == 2 else ""
            path = icons / f"icon_{size}x{size}{suffix}.png"
            output("sips", "-s", "format", "png", "-Z", str(size * factor),
                   ROOT / "assets/relay.svg", "--out", path)
    subprocess.run(["iconutil", "-c", "icns", icons, "-o", resources / "relay.icns"], check=True)
    return resources


def windows(parent, binary, target, packages, sdk):
    shutil.copy(binary, parent)
    if not sdk or hashlib.sha256(sdk.read_bytes()).hexdigest() != SDK_HASH:
        raise ValueError("Provide the official Microsoft.Web.WebView2 1.0.3800.47 nupkg via --sdk")
    arch = {"x86_64": "x64", "aarch64": "arm64"}[target.split("-")[0]]
    crate = next(p for p in packages if p["name"] == "webview2-com-sys")
    source = Path(crate["manifest_path"]).parent / arch / "WebView2Loader.dll"
    with zipfile.ZipFile(sdk) as archive:
        if source.read_bytes() != archive.read(f"build/native/{arch}/WebView2Loader.dll"):
            raise ValueError("Review loader version before distribution")
        if not target.endswith("msvc"):
            shutil.copy(source, parent)
        for name in ("LICENSE.txt", "NOTICE.txt"):
            (parent / ("WebView2." + name)).write_bytes(archive.read(name))
    return parent


def main():
    os.chdir(ROOT)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target")
    parser.add_argument("--sdk", type=Path)
    args = parser.parse_args()
    target = args.target or output("rustc", "-vV").split("host: ")[1].splitlines()[0]
    platform = next(name for name in ("darwin", "windows", "linux") if name in target)
    arch = target.split("-")[0].replace("aarch64", "arm64")
    build = ["cargo", "build", "--locked", "--release"]
    if args.target:
        build += ["--target", target]
    subprocess.run(build, check=True)
    metadata = json.loads(output("cargo", "metadata", "--format-version", "1", "--locked",
                                 "--filter-platform", target))
    packages = metadata["packages"]
    version = next(p["version"] for p in packages if p["name"] == "relay-browser")
    release = Path(metadata["target_directory"]) / (args.target or "") / "release"
    binary = release / ("relay.exe" if platform == "windows" else "relay")
    name = f"RELAY-{version}-{platform.replace('darwin', 'macos')}-{arch}"
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as staging:
        folder = Path(staging) / "RELAY"
        folder.mkdir()
        if platform == "darwin":
            resources = macos(folder, binary, version)
        elif platform == "windows":
            resources = windows(folder, binary, target, packages, args.sdk)
        else:
            shutil.copy(binary, folder)
            resources = folder
        licenses(packages, target, resources)
        for entry in (
            "README.md", "CONTRIBUTING.md", "fixtures/express.relay", "docs/session.md",
            "docs/images/replay.png", "docs/images/session-preview.png",
        ):
            target_path = folder / entry
            target_path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / entry, target_path)
        if platform == "linux":
            dest = Path(staging) / (name + ".tar.gz")
            with tarfile.open(dest, "w:gz") as archive:
                archive.add(folder, arcname="RELAY")
        else:
            dest = Path(staging) / (name + ".zip")
            if platform == "darwin":
                app = folder / "RELAY.app"
                subprocess.run(["codesign", "--sign", "-", "--options", "runtime", app], check=True)
                subprocess.run(["codesign", "--verify", "--strict", app], check=True)
                subprocess.run(["ditto", "-c", "-k", "--keepParent", "--norsrc", folder, dest], check=True)
            else:
                with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED) as archive:
                    for file in folder.rglob("*"):
                        if file.is_file():
                            archive.write(file, file.relative_to(staging))
        print(hashlib.sha256(dest.read_bytes()).hexdigest(), dest.name)
        dest.replace(DIST / dest.name)


if __name__ == "__main__":
    main()
