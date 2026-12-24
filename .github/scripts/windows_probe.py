"""Run what a Claude Desktop user reaches, and record it (#1673).

    windows_probe.py <yidam binary> <output directory>

It asserts nothing and exits 0. Every command's exit code and output go into `transcript.txt`,
and each corpus it leaves goes into `trees/`, so a Windows run can be compared with a Linux one
byte for byte. `scan.txt` lists each file with a CR or a backslash in it.

The child's PATH holds git and the system directories only. A Claude Desktop user has no Git
Bash on PATH, and a runner does, so an inherited PATH would hide every use of `sh`.
"""

import hashlib
import json
import os
import pathlib
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor

WIN = os.name == "nt"
BIN = str(pathlib.Path(sys.argv[1]).resolve())
OUT = pathlib.Path(sys.argv[2]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
TMP = pathlib.Path(tempfile.mkdtemp(prefix="yidam probe "))  # a space, as `C:\Users\A B` has
MCP_WAIT = 15

env = dict(os.environ)
if WIN:
    root = os.environ["SYSTEMROOT"]
    env["PATH"] = ";".join([r"C:\Program Files\Git\cmd", root + r"\System32", root])
for k in list(env):
    if k.startswith(("GITHUB_", "RUNNER_", "CI")) or k in ("AWS_PROFILE",):
        del env[k]
home = TMP / "home"
home.mkdir()
env["HOME"] = env["USERPROFILE"] = str(home)
if WIN:
    del env["HOME"]  # Windows sets USERPROFILE and not HOME; the runner's bash adds it
local = threading.local()  # each group of sections: its log, its summary, its git config


def gitconf(autocrlf):
    path = home / ("gitconfig-" + autocrlf)
    local.gitconfig = str(path)
    if path.exists():
        return
    path.write_text(
        "[user]\n\tname = Probe\n\temail = probe@example.invalid\n[init]\n\tdefaultBranch = main\n"
        "[core]\n\tautocrlf = %s\n" % autocrlf,
        encoding="utf-8",
    )


def say(s):
    local.log.append(s)


def child_env():
    return {**env, "GIT_CONFIG_GLOBAL": local.gitconfig}


def run(args, cwd, stdin=None, extra=None, name=None):
    shown = " ".join(str(a) for a in args)
    try:
        p = subprocess.run(
            [str(a) for a in args], cwd=cwd, input=stdin, capture_output=True, timeout=60,
            env={**child_env(), **(extra or {})},
        )
        code, o, e = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        code, o, e = "TIMEOUT", b"", b""
    except OSError as x:
        code, o, e = "NOT RUN", b"", str(x).encode()
    o, e = o.decode("utf-8", "replace"), e.decode("utf-8", "replace")
    say("\n$ %s   [%s]" % (shown.replace(BIN, "yidam"), code))
    if "\r" in o:
        say("  !! stdout holds CR")
    say(o[:6000])
    if e.strip():
        say("--- stderr\n" + e[:4000])
    local.summary.append((name or shown.replace(BIN, "yidam"), code))
    return code, o, e


def y(cwd, *args, **kw):
    return run([BIN, *args], cwd, **kw)


def g(cwd, *args):
    return run(["git", *args], cwd)


def section(s):
    say("\n\n######## " + s)
    local.summary.append(("## " + s, ""))


def keep(repo, name):
    dest = OUT / "trees" / name
    shutil.copytree(repo, dest, ignore=shutil.ignore_patterns(".git"), dirs_exist_ok=True)


READS = [
    ["graph-check"], ["lint"], ["lint", "--format", "json"], ["lint", "--staged"],
    ["lint", "--commits"], ["regen", "--check"], ["status"], ["status", "--format", "json"],
    ["query", "reach -measured-by-> gage"], ["retrieve", "low flow in the canyon"],
    ["graph", "--format", "json"], ["neighbors", "reach/tailwater"], ["open-questions"],
    ["due"], ["catalog", "audit"], ["phases"], ["doctor"], ["export", "--format", "llms"],
    ["schema"], ["claims"], ["vocabulary", "--check", "revise: a probe"],
]


def pump(pipe, q):
    for line in iter(pipe.readline, b""):
        q.put(line)
    q.put(None)  # the server has gone, which is known at once and not waited for


def mcp(rootarg, cwd, label):
    """One stdio session, as Claude Desktop holds it: started elsewhere, corpus by --root."""
    section("mcp over stdio: " + label)
    args = [BIN, "serve", "--mcp", "--root", rootarg]
    p = subprocess.Popen(args, cwd=cwd, env=child_env(), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE)
    q = queue.Queue()
    threading.Thread(target=pump, args=(p.stdout, q), daemon=True).start()
    errs = []
    threading.Thread(target=lambda: errs.extend(iter(p.stderr.readline, b"")), daemon=True).start()
    n = [0]

    class Silent(OSError):
        pass

    def ask(method, params, note=None):
        n[0] += 1
        p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n[0], "method": method,
                                  "params": params}).encode() + b"\n")
        p.stdin.flush()
        what = "mcp %s" % (note or method)
        try:
            line = q.get(timeout=MCP_WAIT)
        except queue.Empty:
            local.summary.append((what, "NO REPLY"))
            raise Silent("no reply to %s" % what)  # one silence ends the session
        if line is None:
            local.summary.append((what, "SERVER EXITED"))
            raise Silent("the server exited before answering %s" % what)
        r = json.loads(line)
        if "result" in r and "instructions" in r["result"]:
            r["result"]["instructions"] = "<%d>" % len(r["result"]["instructions"])
        text = json.dumps(r, ensure_ascii=False)
        say("\n> %s%s%s\n%s" % (what, "  !! CRLF framing" if line.endswith(b"\r\n") else "",
                                "  !! backslash" if "\\\\" in text else "", text[:3000]))
        bad = "error" in r or r.get("result", {}).get("isError")
        local.summary.append((what, "ERROR" if bad else 0))
        return r

    try:
        ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                           "clientInfo": {"name": "probe", "version": "0"}})
        p.stdin.write(b'{"jsonrpc":"2.0","method":"notifications/initialized"}\n')
        tools = ask("tools/list", {})
        have = [t["name"] for t in (tools or {}).get("result", {}).get("tools", [])]
        say("tools: " + ", ".join(have))
        for name, a in [
            ("retrieve", {"query": "low flow"}), ("get_node", {"id": "concept/low-flow"}),
            ("get_node", {"id": "reach/lower-canyon.yml"}), ("list_nodes", {}),
            ("open_questions", {}), ("claims", {}), ("claim_tags", {}),
            ("neighbors", {"id": "concept/low-flow", "depth": 2}),
            ("query", {"query": "reach -measured-by-> gage"}),
            ("paths", {"from": "reach/lower-canyon", "to": "concept/low-flow"}),
            ("pack", {"query": "low flow", "budget": 2000}), ("licensed_edges", {"class": "reach"}),
        ]:
            if name in have:
                ask("tools/call", {"name": name, "arguments": a}, "%s %s" % (name, json.dumps(a)))
        ask("resources/list", {})
    except OSError as x:
        say("session ended: %s" % x)
        local.summary.append(("mcp session", "BROKEN PIPE"))
    try:
        p.stdin.close()
        p.wait(20)
        say("exit on EOF: %s" % p.returncode)
        local.summary.append(("mcp exit on EOF", p.returncode))
    except (OSError, subprocess.TimeoutExpired):
        p.kill()
        local.summary.append(("mcp exit on EOF", "DID NOT EXIT"))
    say("--- stderr\n" + b"".join(errs).decode("utf-8", "replace")[:3000])


def lf(elsewhere):
    gitconf("false")
    y(elsewhere, "--version")

    section("bare init, LF")
    bare = TMP / "bare"
    bare.mkdir()
    g(bare, "init", "-q")
    y(bare, "init")
    y(bare, "graph-check")
    y(bare, "lint")
    keep(bare, "bare")

    section("init --example, LF")
    ex = TMP / "streamflow"
    ex.mkdir()
    g(ex, "init", "-q")
    y(ex, "init", "--example", "streamflow")
    g(ex, "log", "--format=%H %T %s")
    for a in READS:
        y(ex, *a)
    y(ex, "regen")
    g(ex, "status", "--porcelain")
    keep(ex, "streamflow-regen")

    section("writes, LF")
    y(ex, "rename", "reach/tailwater", "reach/below-the-dam")
    g(ex, "status", "--porcelain")
    g(ex, "log", "-3", "--format=%T %s")
    y(ex, "lint")
    y(ex, "graph-check")
    y(ex, "regen")
    y(ex, "lint", "--init-baseline")
    y(ex, "lint", "--bless")
    y(ex, "export", "--format", "web", "--out", "site")
    y(ex, "export", "--format", "bundle", "--out", "b.tar.gz")
    y(ex, "decisions-log")
    y(ex, "agents-index")
    g(ex, "status", "--porcelain")
    keep(ex, "streamflow-written")

    for s, label in [
        (str(bare), "native path, bare corpus"),
        (str(ex), "native path"),
        (ex.as_posix(), "forward slashes"),
        (str(ex) + os.sep, "trailing separator"),
        (str(ex / ".yidam" / "corpus"), "a directory inside the corpus"),
    ]:
        mcp(s, elsewhere, label)
    if WIN:
        s = str(ex)
        mcp(s[0].lower() + s[1:], elsewhere, "lower-case drive")
        mcp("\\\\?\\" + s, elsewhere, "verbatim path")

    section("things that start a shell or read a mode")
    y(ex, "run", "--help")
    y(ex, "run", "travel-tier")
    if WIN:  # the same step with Git Bash's `sh` on PATH, as a developer may have it
        y(ex, "run", "travel-tier", extra={"PATH": env["PATH"] + r";C:\Program Files\Git\usr\bin"})
    y(ex, "vault", "status")
    note = ex / "note.txt"
    note.write_bytes(b"kept bytes\n")
    y(ex, "vault", "put", "note.txt")
    store = TMP / "store"
    store.mkdir()
    conf = ex / ".yidam" / "config.toml"
    before = conf.read_text(encoding="utf-8") if conf.exists() else ""
    urls = ["file:vault", "file://" + str(store), "file:///" + store.as_posix().lstrip("/")]
    for url in urls:
        conf.write_text(before + "\n[vault.default]\nurl = '%s'\naudience = 'a probe'\n" % url, encoding="utf-8", newline="\n")
        cache = {"YIDAM_CACHE_DIR": str(TMP / "cache")}
        y(ex, "vault", "list", extra=cache, name="vault list, url " + url.replace(str(TMP), "<tmp>").replace(TMP.as_posix(), "<tmp>"))
        y(ex, "vault", "push", extra=cache, name="vault push, same url")
    conf.write_text(before, encoding="utf-8", newline="\n") if before else conf.unlink()


def crlf_checkout(elsewhere):
    section("autocrlf=true: init, then a fresh clone")
    gitconf("true")
    src = TMP / "src"
    src.mkdir()
    g(src, "init", "-q")
    y(src, "init", "--example", "streamflow")
    g(src, "status", "--porcelain")
    # A clone of a local path runs `git-upload-pack` through `sh`, which this PATH leaves out.
    run(["git", "clone", "-q", "src", "crlf"], TMP,
        extra={"PATH": env["PATH"] + r";C:\Program Files\Git\usr\bin"} if WIN else None)
    crlf = TMP / "crlf"
    g(crlf, "ls-files", "--eol")
    for a in READS:
        y(crlf, *a)
    y(crlf, "regen")
    g(crlf, "status", "--porcelain")
    g(crlf, "diff", "--stat")
    keep(crlf, "crlf-regen")
    y(crlf, "rename", "reach/tailwater", "reach/below-the-dam")
    g(crlf, "log", "-2", "--format=%T %s")
    y(crlf, "lint")
    y(crlf, "graph-check")
    keep(crlf, "crlf-written")
    mcp(str(crlf), elsewhere, "a CRLF checkout")


def example(name):
    def f(_):
        section("init --example " + name)
        gitconf("false")
        d = TMP / "examples" / name
        d.mkdir(parents=True)
        g(d, "init", "-q")
        y(d, "init", "--example", name)
        g(d, "rev-parse", "HEAD^{tree}")
        for a in (["graph-check"], ["lint"], ["regen", "--check"]):
            y(d, *a)
    return f


EXAMPLES = ["property", "journalism", "incidents", "genealogy", "rulebook", "obligations",
            "cloud-inventory", "fleet-controls", "language-documentation", "site-controls"]


def main():
    elsewhere = TMP / "elsewhere"
    elsewhere.mkdir()

    def group(f):
        local.log, local.summary = [], []
        try:
            f(elsewhere)
        except Exception as x:  # a broken section is a result, not the end of the others
            say("section ended: %r" % x)
            local.summary.append(("section", repr(x)))
        return local.log, local.summary

    with ThreadPoolExecutor(4) as pool:
        done = list(pool.map(group, [lf, crlf_checkout, *map(example, EXAMPLES)]))
    summary = [row for _, rows in done for row in rows]
    with open(OUT / "transcript.txt", "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(line for lines, _ in done for line in lines))
    trees = OUT / "trees"
    with open(OUT / "scan.txt", "w", encoding="utf-8", newline="\n") as f:
        for p in sorted(trees.rglob("*")):
            if p.is_file():
                b = p.read_bytes()
                f.write("%s %s cr=%d bs=%d\n" % (
                    hashlib.sha256(b).hexdigest()[:12], p.relative_to(trees).as_posix(),
                    b.count(b"\r"), b.count(b"\\")))

    width = max(len(str(n)) for n, _ in summary)
    with open(OUT / "summary.txt", "w", encoding="utf-8", newline="\n") as f:
        for n, c in summary:
            f.write("%-*s %s\n" % (width, n, c))
    print((OUT / "summary.txt").read_text(encoding="utf-8"))


main()
