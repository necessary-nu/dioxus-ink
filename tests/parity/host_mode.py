"""Launch the same app with independent stdin, stdout and CI settings."""

import json
import os
import pty
import select
import subprocess
import sys
import termios

from terminal import resize


def run_case(command, input_tty, output_tty, override, **ci):
    env = {k: v for k, v in os.environ.items() if k not in ("CI", "CONTINUOUS_INTEGRATION")}
    env.update(ci)
    master, slave = pty.openpty()
    try:
        resize(slave, 40)
        before = termios.tcgetattr(slave)
        result = subprocess.run(
            [*command, override],
            stdin=slave if input_tty else subprocess.PIPE,
            stdout=slave if output_tty else subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            timeout=5,
        )
        # Darwin may set PENDIN when restoring a TTY before the first read.
        after = termios.tcgetattr(slave)
        for settings in (before, after):
            settings[3] &= ~getattr(termios, "PENDIN", 0)
        if result.returncode or after != before:
            raise RuntimeError(f"{command} {override} {ci}: {result.returncode} {result.stderr!r}")
        data = bytearray(result.stdout or b"")
        while select.select([master], [], [], 0)[0]:
            data.extend(os.read(master, 65536))
        return data.decode()
    finally:
        os.close(slave)
        os.close(master)


def capture(command):
    return {
        "tty": run_case(command, True, True, "auto"),
        "pipe": run_case(command, False, False, "auto"),
        "input-pipe": run_case(command, False, True, "auto"),
        "output-pipe": run_case(command, True, False, "auto"),
        "ci": run_case(command, True, True, "auto", CI="true"),
        "ci-false": run_case(command, True, True, "auto", CI="false"),
        "ci-zero": run_case(command, True, True, "auto", CI="0"),
        "ci-empty": run_case(command, True, True, "auto", CI=""),
        "ci-secondary": run_case(command, True, True, "auto", CI="false", CONTINUOUS_INTEGRATION="1"),
        "force-on": run_case(command, True, True, "on", CI="true"),
        "force-off": run_case(command, True, True, "off"),
        "force-pipe": run_case(command, False, False, "on"),
    }


if __name__ == "__main__":
    print(json.dumps(capture(sys.argv[1:])))
