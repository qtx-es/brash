#!/usr/bin/env python3
"""How fast brash reacts, on a real terminal (a pty), in milliseconds.

    scripts/latency.py target/release/brash            what it takes
    scripts/latency.py --check target/debug/brash      fails if something takes longer than its limit

The limits are wide (a busy machine, a debug build): they are there for what waits for a clock instead of for
what happens, like the 50 ms that a turn of the main loop once added to all that a program printed. What goes
over its limit is measured again, and only fails if it does so every time.
"""
import fcntl, multiprocessing, os, pty, random, re, select, shutil, signal, statistics, struct, sys, tempfile, termios, time

# the median of each, at most
LIMITS = {
    "a key on the line": 25,
    "Enter to the output": 40,
    "Enter to the result": 45,
    "a program prints to it is seen": 25,
    "a key in a program that runs": 25,
    "a key in a full-screen program": 25,
    "Tab, a file": 25,
    "Tab, asked to another program": 45,
}
ANSWERS = ((b"\x1b[6n", b"\x1b[38;1R"), (b"\x1b[>0c", b"\x1b[>41;388;0c"), (b"\x1b[c", b"\x1b[?62;4;22c"))
FULL_SCREEN = """import os, tty
tty.setraw(0); os.write(1, b"\\x1b[?1049hREADY")
while (c := os.read(0, 1)) != b"q": os.write(1, b"<" + c + b">")
os.write(1, b"\\x1b[?1049l")
"""


class Brash:
    """brash in a terminal of its own, with a home of its own."""

    def __init__(self, binary, persistent):
        self.home = tempfile.mkdtemp(prefix="brash-latency-")
        os.makedirs(f"{self.home}/cfg/brash")
        with open(f"{self.home}/cfg/brash/brash.conf", "w") as f:
            f.write(f"[style]\nshow_banner = 0\nanimations = 0\ncompletion_from = fish\ncompletion_keep = 0\n[system]\npersistent_shell = {persistent}\n")
        with open(f"{self.home}/full.py", "w") as f:
            f.write(FULL_SCREEN)
        # (a program to complete, and a fish that answers at once)
        for name, text in ("zunique", ""), ("bin/fish", "echo Zanswer"):
            os.makedirs(f"{self.home}/bin", exist_ok=True)
            with open(f"{self.home}/{name}", "w") as f:
                f.write(f"#!/bin/sh\n{text}\n")
            os.chmod(f"{self.home}/{name}", 0o755)
        env = {"PATH": f"{self.home}/bin:{os.environ['PATH']}", "HOME": self.home, "XDG_CONFIG_HOME": f"{self.home}/cfg", "XDG_RUNTIME_DIR": self.home,
               "SHELL": "/bin/bash", "TERM": "xterm-256color", "BRASH_NO_UPGRADE": "1"}
        self.seen = b""
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(self.home)
            os.execve(binary, [binary], env)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
        self.wait(rb"\x1b\[\?2026l")
        self.send(b"echo UP$((20+22))\r")
        self.wait(rb"UP42")
        self.quiet(1)

    def pump(self, seconds):
        if select.select([self.fd], [], [], seconds)[0]:
            data = os.read(self.fd, 65536)
            for question, answer in ANSWERS:
                for _ in range(data.count(question)):
                    os.write(self.fd, answer)
            self.seen += data

    def wait(self, what):
        """Milliseconds until `what` is on the terminal, and the match."""
        start = time.perf_counter()
        while not (m := re.search(what, self.seen, re.S)):
            if time.perf_counter() - start > 15:
                sys.exit(f"{what!r} never came: {self.seen[-600:]!r}")
            self.pump(0.5)
        return (time.perf_counter() - start) * 1000, m

    def quiet(self, seconds):
        end = time.perf_counter() + seconds
        while (left := end - time.perf_counter()) > 0:
            self.pump(left)

    def send(self, data):
        self.seen = b""
        os.write(self.fd, data)

    def moment(self):
        """A pause that is never the same, so as not to go in step with a clock of brash."""
        self.quiet(0.12 + random.random() * 0.06)

    def end(self):
        os.kill(self.pid, signal.SIGKILL)
        os.waitpid(self.pid, 0)
        os.close(self.fd)
        shutil.rmtree(self.home, ignore_errors=True)


def measure(binary, persistent, times=11):
    b, took = Brash(binary, persistent), {name: [] for name in LIMITS}
    result = "✓|✗".encode()
    try:
        for _ in range(times):
            b.moment(); b.send(b"Q")
            took["a key on the line"].append(b.wait(rb"Q")[0])
        b.send(b"\x15")
        for i in range(times):
            b.moment(); os.write(b.fd, b" echo K%d$((%d+1))" % (i, 1000)); b.quiet(0.1); b.send(b"\r")
            out = b.wait(rb"K%d1001" % i)[0]
            took["Enter to the output"].append(out)
            took["Enter to the result"].append(out + b.wait(result)[0])
        for _ in range(times):
            b.moment(); os.write(b.fd, b" sleep .2; date +T%s%N"); b.quiet(0.1); b.send(b"\r")
            at = b.wait(rb"T(\d{19})")[1].group(1)
            took["a program prints to it is seen"].append(time.time() * 1000 - int(at) / 1e6)
            b.wait(result)
        b.moment(); b.send(b" cat\r"); b.quiet(0.5)
        for c in b"abcdefghijk"[:times]:
            b.moment(); b.send(bytes([c]))
            took["a key in a program that runs"].append(b.wait(bytes([c]))[0])
        b.send(b"\x03"); b.quiet(0.4)
        b.send(b" python3 ~/full.py\r"); b.wait(rb"READY")
        for _ in range(times):
            b.moment(); b.send(b"x")
            took["a key in a full-screen program"].append(b.wait(rb"<x>")[0])
        b.send(b"q"); b.quiet(0.5)
        for _ in range(times):
            os.write(b.fd, b"\x15"); b.quiet(0.2); os.write(b.fd, b"./zuni"); b.quiet(0.25); b.send(b"\t")
            took["Tab, a file"].append(b.wait(rb"que")[0])
        for i in range(times):
            # (another line each time: the last answers are remembered)
            os.write(b.fd, b"\x1b\x15"); b.quiet(0.2); os.write(b.fd, b"cat Z%d Z" % i); b.quiet(0.25); b.send(b"\t")
            took["Tab, asked to another program"].append(b.wait(rb"answer")[0])
    finally:
        b.end()
    return {name: statistics.median(ms) for name, ms in took.items()}


def main():
    args = [a for a in sys.argv[1:] if a != "--check"]
    if len(args) != 1:
        sys.exit(__doc__)
    binary, check, slow = os.path.abspath(args[0]), "--check" in sys.argv, []
    with multiprocessing.Pool(2) as pool:
        both = pool.starmap(measure, [(binary, 0), (binary, 1)])
    for persistent, took in enumerate(both):
        for _ in range(2 if check else 0):
            if all(took[n] <= LIMITS[n] for n in LIMITS):
                break
            again = measure(binary, persistent)
            took = {n: min(took[n], again[n]) for n in LIMITS}
        print(f"persistent_shell = {persistent}")
        for name, ms in took.items():
            over = ms > LIMITS[name]
            print(f"  {name:<32}{ms:7.1f} ms{f'   over the limit ({LIMITS[name]})' if over else ''}")
            if over:
                slow.append(name)
    if check and slow:
        sys.exit("too slow: " + ", ".join(slow))


if __name__ == "__main__":
    main()
