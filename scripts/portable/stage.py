"""Refresh only the four generated Windows files in the Git checkout."""
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGET = "x86_64-pc-windows-gnu"
SERVER = ROOT / ".runtime/win/server/bin/llama-server.exe"
APP = ROOT / "target" / TARGET / "release/rust-chat2.exe"
UPSTREAM = ROOT / ".runtime/llama.cpp-tachyon"


def notices():
    # Group identical licence texts in the notices file.
    texts = {}
    def add(name, path):
        content = path.read_text(encoding="utf-8", errors="replace").strip()
        texts.setdefault(content, []).append(name)

    def dependency(name, folder):
        if not folder.is_dir():
            return
        for p in sorted(folder.iterdir()):
            if p.is_file() and re.fullmatch(r"(licen[cs]e|notice)([-.][\w.-]+)?", p.name, re.I):
                add(name, p)

    add("llama.cpp 26c4f74 / ggml, modified for Tachyon Mobile", UPSTREAM / "LICENSE")
    add("nlohmann/json", UPSTREAM / "licenses/LICENSE-jsonhpp")
    for lib in ("cpp-httplib", "hash/xxhash", "hash/rotate-bits", "hash/sha256", "wuffs"):
        dependency(lib, UPSTREAM / "vendor" / lib)
    meta = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--features", "portable",
         "--filter-platform", TARGET, "--format-version", "1"], cwd=ROOT)
    for pkg in json.loads(meta)["packages"]:
        if pkg["source"]:
            dependency(f'{pkg["name"]} {pkg["version"]}', Path(pkg["manifest_path"]).parent)
    for lib, pkg in json.loads((ROOT / "package-lock.json").read_text())["packages"].items():
        if not lib.startswith("node_modules/") or pkg.get("dev") or pkg.get("link"):
            continue
        folder = ROOT / lib
        if folder.resolve().is_relative_to((ROOT / "node_modules").resolve()):
            dependency(f'{lib.split("node_modules/")[-1]} {pkg["version"]}', folder)
    return "\n\n".join("\n".join(names) + "\n\n" + text for text, names in texts.items())


def windows_text(text):
    return text.replace("\r\n", "\n").replace("\n", "\r\n").encode("utf-8-sig")


def main(server=SERVER):
    app_bytes = APP.read_bytes()
    server_bytes = server.read_bytes()
    if not app_bytes.startswith(b"MZ") or not server_bytes.startswith(b"MZ"):
        raise ValueError("Expected Windows executables")
    if b"Tachyon: one-token MTP, full vocabulary, reuse committed draft KV" not in server_bytes:
        raise ValueError("Expected the CPU-optimized Tachyon server")
    readme = (ROOT / "README.txt").read_text(encoding="utf-8-sig")
    legacy = readme.replace("\n", "\r\n").encode("cp932")
    if legacy.decode("cp932").replace("\r\n", "\n") != readme:
        raise ValueError("README.txt must round-trip in CP932")

    files = {
        "rust-chat2.exe": app_bytes,
        "bin/llama-server.exe": server_bytes,
        "THIRD_PARTY.txt": windows_text(notices()),
        "README-CP932.txt": legacy,
    }
    changed = [name for name, data in files.items() if (ROOT / name).read_bytes() != data]
    if not changed:
        return
    # Protect local changes, including the index. Leave commits to the maintainer.
    if subprocess.check_output(["git", "status", "--porcelain", "--", *changed], cwd=ROOT):
        raise SystemExit("Review local changes to generated Windows files before rebuilding")
    for name in changed:
        (ROOT / name).write_bytes(files[name])
        print("Updated", name)


if __name__ == "__main__":
    main()
