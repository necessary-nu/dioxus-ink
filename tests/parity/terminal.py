"""Drive one terminal app through a fixed sequence of PTY events."""
import fcntl
import json
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import termios
import time


def resize(slave, columns):
    size = struct.pack("HHHH", 10, columns, 0, 0)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, size)


def read_until(master, marker):
    data = bytearray()
    deadline = time.monotonic() + 5
    while marker not in data:
        if not select.select([master], [], [], max(0, deadline - time.monotonic()))[0]:
            raise RuntimeError(f"Expected {marker!r}, received {data!r}")
        data.extend(os.read(master, 65536))
    while select.select([master], [], [], 0.06)[0]:
        data.extend(os.read(master, 65536))
    return data.decode()


def exercise():
    master, slave = pty.openpty()
    resize(slave, 40)
    before = termios.tcgetattr(slave)
    child = subprocess.Popen(sys.argv[1:], stdin=slave, stdout=slave, stderr=slave)
    try:
        chunks = [read_until(master, b"ready-40")]
        if "\x1b[?2004h" not in chunks[0]:
            chunks[0] += read_until(master, b"\x1b[?2004h")
        raw = not (termios.tcgetattr(slave)[3] & termios.ICANON)
        os.write(master, b"\r")
        chunks.append(read_until(master, b"enter-40"))
        for kind, marker in [(2, b"repeat-40"), (3, b"release-40")]:
            os.write(master, f"\x1b[97;5:{kind}u".encode())
            chunks.append(read_until(master, marker))
        os.write(master, b"\x1b[200~PASTE\x1b[201~")
        chunks.append(read_until(master, b"PASTE-40"))
        resize(slave, 32)
        child.send_signal(signal.SIGWINCH)
        chunks.append(read_until(master, b"PASTE-32"))
        os.write(master, b"\x03")
        status = child.wait(5)
        end = bytearray()
        while select.select([master], [], [], 0)[0]:
            end.extend(os.read(master, 65536))
        chunks.append(end.decode())
        restored = termios.tcgetattr(slave) == before
        if status != 0 or not restored or not raw:
            raise RuntimeError(f"PTY status {status}, raw {raw}, restored {restored}")
        print(json.dumps(chunks))
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
        os.close(slave)
        os.close(master)


if __name__ == "__main__":
    exercise()
