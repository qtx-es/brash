#!/usr/bin/env python3
"""How fast brash reacts, on a real terminal (a pty), in milliseconds.

    scripts/latency.py target/release/brash            what it takes
    scripts/latency.py --check target/debug/brash      fails if something takes longer than its limit

The limits are wide (a busy machine, a debug build): they are there for what waits for a clock instead of for
what happens, like the 50 ms that a turn of the main loop once added to all that a program printed. What goes
over its limit is measured again, and only fails if it does so every time.
"""
import fcntl, multiprocessing, os, pty, random, re, select, shutil, signal, statistics, struct, subprocess, sys, tempfile, termios, time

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
    "a key after a paste of 10 KB": 60,
    "a line of 200 KB": 1500,
    "Ctrl+C in a line without an end": 3000,
}
# with a disk that takes SLOW ms to say what there is at a path (Linux, with a C compiler)
SLOW = 10
LIMITS_SLOW = {
    "a key on the line, slow disk": 60,
    "100 lines of output, slow disk": 300,
}
SLOW_DISK = """#define _GNU_SOURCE
#include <dlfcn.h>
#include <string.h>
#include <unistd.h>
#include <sys/stat.h>
int statx(int d, const char *p, int f, unsigned m, struct statx *b) {
    static int (*real)(int, const char *, int, unsigned, struct statx *);
    if (!real) real = dlsym(RTLD_NEXT, "statx");
    if (p && strstr(p, "/slowdisk/")) usleep(%d);
    return real(d, p, f, m, b);
}
""" % (SLOW * 1000)
ANSWERS = ((b"\x1b[6n", b"\x1b[38;1R"), (b"\x1b[>0c", b"\x1b[>41;388;0c"), (b"\x1b[c", b"\x1b[?62;4;22c"))
FULL_SCREEN = """import os, termios, tty
was = termios.tcgetattr(0)
tty.setraw(0); os.write(1, b"\\x1b[?1049hREADY")
while (c := os.read(0, 1)) != b"q": os.write(1, b"<" + c + b">")
os.write(1, b"\\x1b[?1049l")
termios.tcsetattr(0, termios.TCSANOW, was)
"""


class Brash:
    """brash in a terminal of its own, with a home of its own."""

    def __init__(self, binary, persistent, slow_disk=False):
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
        os.makedirs(f"{self.home}/slowdisk")
        with open(f"{self.home}/line", "w") as f:
            f.write('{"key": "value", "n": 1234}, ' * 7200)
        if slow_disk:
            with open(f"{self.home}/slow.c", "w") as f:
                f.write(SLOW_DISK)
            subprocess.run(["cc", "-shared", "-fPIC", "-o", f"{self.home}/slow.so", f"{self.home}/slow.c", "-ldl"], check=True)
            env["LD_PRELOAD"] = f"{self.home}/slow.so"
        self.seen = b""
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(f"{self.home}/slowdisk" if slow_disk else self.home)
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
                raise TimeoutError(f"{what!r} never came: {self.seen[-600:]!r}")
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
        os.write(b.fd, b"\x1b\x15"); b.quiet(0.2)
        os.write(b.fd, b"\x1b[200~" + b"echo word " * 1000 + b"\x1b[201~"); b.quiet(1.5)
        # (it is taller than the screen: what is typed is seen at its beginning)
        b.send(b"\x01"); b.quiet(0.5)
        for c in b"QXZJKQXZJKQ"[:times]:
            b.moment(); b.send(bytes([c]))
            took["a key after a paste of 10 KB"].append(b.wait(bytes([c]))[0])
        b.send(b"\x05\x15"); b.quiet(0.5)
        for i in range(3):
            os.write(b.fd, b" cat ~/line; echo; echo L$((%d+1000))" % i); b.quiet(0.2); b.send(b"\r")
            took["a line of 200 KB"].append(b.wait(rb"L%d" % (1000 + i))[0])
            b.wait(result); b.quiet(0.3)
        for i in range(3):
            b.send(b" yes some words that go on | tr -d '\\n'\r"); b.quiet(0.2); b.send(b"\x03")
            took["Ctrl+C in a line without an end"].append(b.wait(result)[0])
            b.quiet(0.4)
    finally:
        b.end()
    return {name: statistics.median(ms) for name, ms in took.items()}


def measure_slow_disk(binary, times=11):
    b, took = Brash(binary, 1, slow_disk=True), {name: [] for name in LIMITS_SLOW}
    try:
        b.send(b"cp a b c d e f g "); b.quiet(1)
        for c in b"QXZJKQXZJKQ"[:times]:
            b.moment(); b.send(bytes([c]))
            took["a key on the line, slow disk"].append(b.wait(bytes([c]))[0])
        b.send(b"\x15")
        for i in range(5):
            os.write(b.fd, b" for i in $(seq 100); do echo a%d$i b%d$i c%d$i d%d$i; done; echo S$((%d+1000))" % (i, i, i, i, i)); b.quiet(0.4); b.send(b"\r")
            took["100 lines of output, slow disk"].append(b.wait(rb"S%d" % (1000 + i))[0])
            b.quiet(0.4)
    finally:
        b.end()
    return {name: statistics.median(ms) for name, ms in took.items()}


def main():
    args = [a for a in sys.argv[1:] if a != "--check"]
    if len(args) != 1:
        sys.exit(__doc__)
    binary, check, slow = os.path.abspath(args[0]), "--check" in sys.argv, []
    runs = [("persistent_shell = 0", LIMITS, measure, (binary, 0)), ("persistent_shell = 1", LIMITS, measure, (binary, 1))]
    if sys.platform == "linux" and shutil.which("cc"):
        runs.append((f"a disk that takes {SLOW} ms", LIMITS_SLOW, measure_slow_disk, (binary,)))
    else:
        print("(no slow disk: that needs Linux and a C compiler)")
    with multiprocessing.Pool(len(runs)) as pool:
        first = [pool.apply_async(how, what) for _, _, how, what in runs]
        first = [f.get() for f in first]
    for (title, limits, how, what), took in zip(runs, first):
        for _ in range(2 if check else 0):
            if all(took[n] <= limits[n] for n in limits):
                break
            again = how(*what)
            took = {n: min(took[n], again[n]) for n in limits}
        print(title)
        for name, ms in took.items():
            over = ms > limits[name]
            print(f"  {name:<34}{ms:7.1f} ms{f'   over the limit ({limits[name]})' if over else ''}")
            if over:
                slow.append(name)
    if check and slow:
        sys.exit("too slow: " + ", ".join(slow))


if __name__ == "__main__":
    main()
