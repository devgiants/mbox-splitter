"""Measure one Linux CLI run with a drained, fixed-size terminal on stderr."""
import errno
import os
import pty
import subprocess
import sys
import termios
import time

state, *cmd = sys.argv[1:]
master, slave = pty.openpty()
termios.tcsetwinsize(slave, (24, 100))
os.environ["TERM"] = "xterm"
os.environ.pop("NO_COLOR", None)
if state == "OFF":
    cmd.append("--no-progress")
cmd = ["/usr/bin/time", "-o", "usage", "-f", "%U,%S,%M", *cmd]
start = time.perf_counter_ns()
child = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=slave)
os.close(slave)
frames = bytearray()
while True:
    try:
        block = os.read(master, 8192)
    except OSError as err:
        if err.errno != errno.EIO:
            raise
        break
    if not block:
        break
    frames.extend(block)
status = child.wait()
seconds = (time.perf_counter_ns() - start) / 1e9
os.close(master)
if status or ((b"Complete" in frames and b"\x1b[32m" in frames) != (state == "ON")):
    raise RuntimeError((status, frames[-512:]))
with open("usage", encoding="ascii") as usage:
    print(f"{seconds:.9f},{usage.read().strip()}", file=sys.stderr)
print(child.stdout.read().decode("ascii"), end="")
