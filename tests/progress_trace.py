"""Linux AC-032–038. Run with Python 3 and strace, outside benchmarks."""
import pathlib
import re
import subprocess
import sys
import tempfile

base, candidate = [pathlib.Path(p).resolve() for p in sys.argv[1:]]
source = b"From abc\nFrom a\nFrom xxx"


def trace(root, binary, workers, mode, *extra):
    out = root / mode
    log = root / (mode + ".trace")
    args = ["strace", "-f", "-qq", "-ttt", "-s", "512", "-o", log,
            "-e", "trace=clone,clone3,copy_file_range,fsync,link,linkat,unlink,unlinkat,write",
            *extra, binary, root / "tiny", out, "--max-size", "8",
            "--workers", str(workers)]
    if mode == "OFF":
        args.append("--no-progress")
    result = subprocess.run(args, capture_output=True, check=True)
    assert result.stdout == b"messages=3 files=3 bytes=24 oversized=1\n"
    assert result.stderr.endswith(b"warning: isolated files exceed --max-size (8 bytes)\n")
    assert b"".join(p.read_bytes() for p in sorted(out.iterdir())) == source
    calls = log.read_text()
    threads = len(re.findall(r" clone3?\(.*CLONE_THREAD", calls))
    assert threads == workers - 1 + (mode not in ("F003", "OFF"))
    for pattern in ["copy_file_range", "fsync", "link(?:at)?", "unlink(?:at)?"]:
        assert len(re.findall(r" " + pattern + r"\(", calls)) == 3, calls
    return calls, result.stderr.decode()


with tempfile.TemporaryDirectory() as tmp:
    for workers in (1, 4, 8):
        root = pathlib.Path(tmp) / str(workers)
        root.mkdir()
        (root / "tiny").write_bytes(source)
        for mode in ("F003", "OFF", "ON"):
            trace(root, base if mode == "F003" else candidate, workers, mode)
        print(workers, "workers: threads, copy, sync, publication and bytes OK")

    # Hold the first oversized output before publication for three periods.
    calls, progress = trace(root, candidate, 1, "held", "-e",
                            "inject=fsync:delay_enter=1650ms:when=1")
    samples = [line for line in progress.splitlines() if "Running" in line]
    assert len(samples) >= 3
    assert all("Publication 0.0% 0/24 B" in line and "Files published 0" in line
               for line in samples)
    assert "Scan 14/24 B" in samples[-1] and "1 messages detected" in samples[-1]
    times = [float(line.split()[1]) for line in calls.splitlines()
             if "write(2," in line and "Running" in line]
    assert len(times) == len(samples)
    intervals = [b - a for a, b in zip(times, times[1:])]
    assert all(t >= 0.499 for t in intervals), intervals
    assert "Complete | Scan 24/24 B | Publication 100.0%" in progress
    print("Intervals (s)", intervals)

    # Discover the second scanner read without assuming loader syscall counts.
    mailbox = root / "scan"
    mailbox.write_bytes(b"From abc\n" * 4096)
    reads = root / "reads"
    cmd = ["strace", "-qq", "-yy", "-s", "0", "-e", "trace=read", "-o", reads]
    for workers in ("1", "4"):
        args = [candidate, mailbox, root / ("scan" + workers), "--workers", workers]
        subprocess.run(cmd + args, check=True, capture_output=True)
        index = [i for i, line in enumerate(reads.read_text().splitlines(), 1)
                 if str(mailbox) in line][1]
        failed = subprocess.run(cmd + ["-e", f"inject=read:error=EIO:when={index}"]
                                + args, capture_output=True, timeout=5)
        assert any(str(mailbox) in line and "EIO" in line for line in reads.read_text().splitlines())
        assert failed.returncode == 1 and not failed.stdout
        assert b"Failed" in failed.stderr and b"Complete" not in failed.stderr
        assert failed.stderr.splitlines()[-1].startswith(b"mbox-splitter:")
        print(workers, "workers: scanner read failure OK")
