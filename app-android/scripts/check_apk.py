"""Checks a release APK: only arm64-v8a, 16 KB native libraries, no preview data, no build leftovers."""
import struct
import sys
import zipfile
from pathlib import Path

PAGE = 0x4000
REQUIRED = {"libdrive_ffi.so", "libjnidispatch.so"}
# Names used only by the debug preview adapter.
PREVIEW = [b"sample_one_bot", b"PreviewGateway"]
LEFTOVERS = (".kt", ".java", ".rs", ".map", ".jks", ".p12", ".keystore", ".pem", ".key", ".log")


def load_aligns(data: bytes) -> list[int]:
    if data[:5] != b"\x7fELF\x02":
        sys.exit("not a 64-bit ELF file")
    offset, = struct.unpack_from("<Q", data, 32)
    size, count = struct.unpack_from("<HH", data, 54)
    headers = [struct.unpack_from("<IIQQQQQQ", data, offset + i * size) for i in range(count)]
    return [h[7] for h in headers if h[0] == 1]


def main() -> None:
    path = Path(sys.argv[1])
    problems = []
    libraries = {}
    with zipfile.ZipFile(path) as apk:
        for info in apk.infolist():
            name = info.filename
            if name.endswith(LEFTOVERS):
                problems.append(f"unexpected file {name}")
            if name.startswith("lib/"):
                _, abi, library = name.split("/", 2)
                if abi != "arm64-v8a":
                    problems.append(f"unexpected ABI {name}")
                    continue
                aligns = load_aligns(apk.read(info))
                libraries[library] = info.file_size
                print(f"{library}: {info.file_size} bytes, LOAD align {', '.join(hex(a) for a in aligns)}")
                if not aligns or min(aligns) < PAGE:
                    problems.append(f"{library} is not 16 KB aligned")
            if name.endswith((".dex", ".arsc")) or name.startswith("assets/"):
                data = apk.read(info)
                problems += [f"{name} contains {text.decode()}" for text in PREVIEW if text in data]
        files = len(apk.infolist())
    problems += [f"missing {name}" for name in REQUIRED - set(libraries)]
    print(f"{path.name}: {path.stat().st_size} bytes, {files} files, {len(libraries)} native libraries, ABI arm64-v8a only")
    if problems:
        sys.exit("\n".join(problems))


main()
