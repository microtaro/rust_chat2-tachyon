"""Package explicit runtime files only. Run from the rust_chat2 workspace root."""
import hashlib
import json
import re
import subprocess
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "scripts/portable"
TARGET = "x86_64-pc-windows-gnu"
SERVER = ROOT / ".runtime/win/server/bin/llama-server.exe"
APP = ROOT / "target" / TARGET / "release/rust-chat2.exe"
UPSTREAM = ROOT / ".runtime/llama.cpp-tachyon"
DEST = ROOT / "release/rust_chat2-Tachyon-win64.zip"


def notices():
    # Group identical licence texts to keep the archive small.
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


def main():
    DEST.parent.mkdir(exist_ok=True)
    for exe in (APP, SERVER):
        with exe.open("rb") as f:
            if f.read(2) != b"MZ":
                raise ValueError(f"Not a Windows binary: {exe.name}")
    readme = (SCRIPTS / "README.txt").read_text(encoding="utf-8-sig")
    # Support Japanese Windows readers that always interpret plain text as CP932.
    legacy = readme.replace("\n", "\r\n").encode("cp932")
    if legacy.decode("cp932").replace("\r\n", "\n") != readme:
        raise ValueError("README.txt must round-trip in CP932")
    temporary = DEST.with_suffix(".zip.tmp")
    with ZipFile(temporary, "w", ZIP_DEFLATED, compresslevel=9) as z:
        for filename in ("Setup.cmd", "Start.cmd"):
            z.writestr(filename, (SCRIPTS / filename).read_text(encoding="ascii").replace("\n","\r\n"))
        z.writestr("README.txt", windows_text(readme))
        z.writestr("README-CP932.txt", legacy)
        z.writestr("THIRD_PARTY.txt", windows_text(notices()))
        z.write(APP, "rust-chat2.exe")
        z.write(SERVER, "bin/llama-server.exe")
        z.mkdir("models/")
    with ZipFile(temporary) as z:
        if z.testzip() or len(z.infolist()) != 8:
            raise ValueError("Unexpected package contents")
    temporary.replace(DEST)
    digest = hashlib.sha256(DEST.read_bytes()).hexdigest()
    DEST.with_suffix(".zip.sha256").write_text(f"{digest}  {DEST.name}\n", encoding="ascii")
    print(DEST.name, DEST.stat().st_size, digest)


if __name__ == "__main__":
    main()
