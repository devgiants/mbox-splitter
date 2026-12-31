"""Public CLI acceptance tests. Run with cargo test."""
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
import tempfile
import unittest

CLI = Path(sys.argv.pop(1)).resolve()
SECRET = b"private-token"


def msg(size):
    assert size >= 6
    return b"From " + b"x" * (size - 6) + b"\n"


class Cli(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.src = self.root / "source"
        self.out = self.root / "out"
        self.src.write_bytes(b"From " + SECRET)

    def invoke(self, *args, error=False, raw=False, **kwargs):
        before = self.src.read_bytes()
        paths = [] if raw else [self.src, self.out]
        p = subprocess.run([CLI, *paths, *map(str, args)], capture_output=True,
                           timeout=10, **kwargs)
        self.assertEqual(self.src.read_bytes(), before)
        self.assertNotIn(SECRET, p.stdout + p.stderr)
        if error:
            self.assertGreater(p.returncode, 0)
            self.assertTrue(p.stderr.strip())
            self.assertNotIn(b"panicked", p.stderr)
            self.assertFalse(p.stdout)
        else:
            self.assertEqual(p.returncode, 0, p.stderr)
        return p

    def files(self, expected, prefix="temp_mbox_"):
        self.assertEqual({f.name: f.read_bytes() for f in self.out.iterdir()},
                         {f"{prefix}{i}.mbox": v for i, v in enumerate(expected)})

    def test_help(self):
        p = self.invoke("--help", raw=True)
        for word in (b"source", b"destination", b"--max-size", b"--prefix", b"40000000", b"temp_mbox_"):
            self.assertIn(word, p.stdout)

    def test_arguments(self):
        for args in [[], [self.src]]:
            self.invoke(*args, raw=True, error=True)
        for opt, values in [("--max-size", ["0", "-1", "abc", 2**64]),
                            ("--prefix", ["", "../escape", "/absolute", "sub/file"])]:
            self.invoke(opt, error=True)
            for value in values:
                self.invoke(opt, value, error=True)
        self.assertFalse((self.root / "escape0.mbox").exists())

    def test_empty(self):
        self.src.write_bytes(b"")
        self.assertEqual(self.invoke().stdout.strip(), b"messages=0 files=0 bytes=0")
        self.files([])

    def test_invalid_source(self):
        for data in (b"From", b"\nFrom a", b"bad" + SECRET):
            self.src.write_bytes(data)
            self.invoke(error=True)
            self.assertFalse(list(self.out.glob("*.mbox")))
        for path in (self.root, self.root / "missing"):
            self.invoke(path, self.out, raw=True, error=True)


    def check_split(self, groups, count, *args, prefix="temp_mbox_"):
        source = b"".join(groups)
        self.src.write_bytes(source)
        p = self.invoke(*args)
        self.files(groups, prefix)
        self.assertEqual(p.stdout.strip(),
                         f"messages={count} files={len(groups)} bytes={len(source)}".encode())

    def test_default(self):
        self.check_split([msg(10) + msg(20)], 2)

    def test_greedy(self):
        self.check_split([msg(15)+msg(20), msg(10)+msg(25)], 4,
                         "--max-size", 40, "--prefix", "box", prefix="box")

    def test_exact(self):
        self.check_split([msg(15)+msg(25), msg(10)], 3, "--max-size", 40)

    def test_binary(self):
        groups = [b"From a\r\n>From b\n\xff\0 From c\n", b"From last\n" + SECRET]
        self.check_split(groups, 2, "--max-size", max(map(len, groups)))

    def test_boundaries(self):
        self.check_split([msg(8190)] + [msg(8192)] * 11, 12, "--max-size", 8192)

    def test_oversize(self):
        for count in (0, 1, 3):
            self.out = self.root / str(count)
            self.src.write_bytes(msg(20)*count + msg(21))
            p = self.invoke("--max-size", 20, error=True)
            self.assertIn(f"message {count+1}".encode(), p.stderr)
            self.assertIn(b"exceeds", p.stderr)
            for i, f in enumerate(sorted(self.out.glob("*.mbox"))):
                self.assertEqual(f.read_bytes(), msg(20))
                self.assertLess(i, count)


    def test_collisions(self):
        self.out.mkdir()
        target = self.out / "temp_mbox_0.mbox"
        target.write_bytes(b"old")
        self.invoke(error=True)
        self.assertEqual(target.read_bytes(), b"old")
        target.unlink()
        for other in (self.src, self.root / "absent"):
            target.symlink_to(other)
            self.invoke(error=True)
            self.assertEqual(target.readlink(), other)
            target.unlink()
        self.assertFalse(other.exists())
        self.src.rename(target)
        self.src = target
        self.invoke(error=True)

    def test_unwritable(self):
        self.out.mkdir(mode=0o500)
        try:
            if os.getuid() == 0:
                self.out = Path("/proc")
            self.invoke(error=True)
        finally:
            (self.root / "out").chmod(0o700)

    def test_late_write_failure(self):
        def restrict():
            signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
            resource.setrlimit(resource.RLIMIT_FSIZE, (32, 32))
        self.src.write_bytes(msg(20) + b"From " + SECRET + b"x"*22)
        p = self.invoke("--max-size", 40, error=True, preexec_fn=restrict)
        self.assertIn(b"File too large", p.stderr)
        self.files([msg(20)])

    def test_private_files(self):
        self.invoke(umask=0)
        self.assertEqual((self.out / "temp_mbox_0.mbox").stat().st_mode & 0o077, 0)


    def test_late_collision(self):
        self.src.write_bytes(msg(20)*3)
        self.out.mkdir()
        (self.out / "temp_mbox_1.mbox").write_bytes(b"old")
        self.invoke("--max-size", 20, error=True)
        self.files([msg(20), b"old"])

    def test_fifo(self):
        fifo = self.root / "fifo"
        os.mkfifo(fifo)
        self.invoke(fifo, self.out, raw=True, error=True)

    def test_oversize_after_publication(self):
        self.src.write_bytes(msg(10)*2 + msg(11))
        self.invoke("--max-size", 10, error=True)
        self.files([msg(10)])


if __name__ == "__main__":
    unittest.main()
