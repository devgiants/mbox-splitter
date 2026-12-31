"""AC-012. Run after cargo build --release on Linux."""
from pathlib import Path
import os
import platform
import tempfile

MIB = 1024**2
CLI = Path("target/release/mbox-splitter").resolve()


def qualify(count, size, limit):
    with tempfile.TemporaryDirectory() as tmp:
        src = Path(tmp) / "in"
        dest = Path(tmp) / "out"
        with src.open("wb") as stream:
            if size > MIB:
                for _ in range(count):
                    stream.write(b"From " + b"x"*(MIB-5))
                    for _ in range(size//MIB - 2):
                        stream.write(b"x"*MIB)
                    stream.write(b"x"*(MIB-1) + b"\n")
            else:
                block = (b"From " + b"x"*(size-6) + b"\n") * 10000
                for _ in range(count//10000):
                    stream.write(block)
        assert src.stat().st_size == count * size
        args = [str(CLI), str(src), str(dest)]
        if limit != 40_000_000:
            args.extend(["--max-size", str(limit)])
        print(count, "x", size, args, flush=True)
        pid = os.posix_spawn(args[0], args, os.environ)
        _, status, usage = os.wait4(pid, 0)
        assert status == 0
        remaining = count
        index = 0
        with src.open("rb") as source:
            while remaining:
                n = min(remaining, limit//size)
                path = dest / f"temp_mbox_{index}.mbox"
                assert path.stat().st_size == n*size <= limit
                with path.open("rb") as part:
                    while block := part.read(MIB):
                        assert source.read(len(block)) == block
                remaining -= n
                index += 1
            assert not source.read(1)
        assert len(list(dest.iterdir())) == index
        print(index, "files verified, max RSS", usage.ru_maxrss, "KiB")
        assert usage.ru_maxrss <= 65536


if __name__ == "__main__":
    if not __debug__ or platform.system() != "Linux":
        raise SystemExit("Use Linux and enable Python assertions")
    print(platform.platform())
    qualify(8, 128*MIB, 256*MIB)
    qualify(4_000_000, 64, 40_000_000)
