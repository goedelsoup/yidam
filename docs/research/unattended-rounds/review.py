#!/usr/bin/env python3
"""Rule on an audited sheet in the browser, one claim at a time. See AUDIT.md, step 3.

Serves `review.html` to this machine only. Each ruling is saved at once to the folder's `sheet.md`, and the
timing and notes to `rulings.json`. The agent's verdict is not sent to the page until you have ruled, or have
asked to see it. Never reads `key.json`.
"""

import argparse
import http.server
import itertools
import json
import os
import pathlib
import re
import secrets
import sys
import webbrowser

VERDICTS = ["held", "overstated", "wrong", "unsupported", "unreadable", "not-a-claim"]
HERE = pathlib.Path(__file__).resolve().parent
LINK = re.compile(r"\[([^\]\n]+)\]\(([^)\s]+)\)")


def field(block, name):
    return (re.findall(rf"(?m)^{name}:[ \t]*(.*)$", block) or [""])[-1].strip()


def write(path, text):
    """Replace a file in one step, so a crash cannot leave half a sheet."""
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(text)
    os.replace(tmp, path)


class Sources:
    """Names and addresses from the corpus's catalog. Without a corpus, only the names in the node."""

    def __init__(self, repo):
        self.root = pathlib.Path(repo).resolve() / ".yidam" if repo else None

    def entry(self, slug):
        found = {"id": slug, "name": slug, "links": []}
        path = self.root / "catalog" / f"{slug}.md" if self.root else None
        if not path or not path.is_file():
            return found
        head = path.read_text().split("\n---", 1)[0]
        name = re.search(r"(?m)^name:\s*(.+)$", head)
        if name:
            found["name"] = name.group(1).strip().strip("\"'")
        for value in re.findall(r"(?m)^\s*(?:- )?value:\s*(.+)$", head):
            value = value.strip().strip("\"'")
            if value.startswith("doi:"):
                value = "https://doi.org/" + value[4:]
            elif value.startswith("pmc:"):
                value = f"https://pmc.ncbi.nlm.nih.gov/articles/{value[4:]}/"
            if re.match(r"https?://", value) and value not in found["links"]:
                found["links"].append(value)
        return found

    def shared(self, slug, claim):
        """How much of the claim's names and numbers the source's catalog entry also has, from 0 to 1."""
        path = self.root / "catalog" / f"{slug}.md" if self.root else None
        words = set(re.findall(r"\d+(?:[.,]\d+)*|\b[A-Z][\w-]{2,}", claim)) - {"The", "One", "Two", "For", "With", "Without"}
        if not words or not path or not path.is_file():
            return 0
        entry = path.read_text()
        return sum(bool(re.search(rf"(?<![\w.]){re.escape(w)}(?!\w|\.\d)", entry)) for w in words) / len(words)

    def behind(self, node, target):
        """The sources cited by another node that `node` links to."""
        if not self.root:
            return []
        corpus = self.root / "corpus"
        path = (corpus / node).parent.joinpath(target).resolve()
        if not path.is_relative_to(corpus) or path.suffix != ".yml" or not path.is_file():
            return []
        return slugs(path.read_text())


def slugs(text):
    return list(dict.fromkeys(re.findall(r"catalog/([\w.-]+?)\.md", text)))


def unwrap(node):
    """The node's prose with wrapped lines joined and its `links:` list left out. One line per paragraph."""
    paragraphs, fresh = [], True
    for line in re.split(r"(?m)^links:", node)[0].splitlines():
        text = line.strip()
        if not text:
            fresh = True
            continue
        if re.fullmatch(r"[\w-]+:(\s*[|>]-?)?", text):
            if text.split(":")[0] not in ("description", "properties"):
                paragraphs.append(text.split(":")[0] + ":")
            fresh = True
            continue
        if fresh or re.match(r"\*\*|- |\||[\w-]+:(\s|$)", text):
            paragraphs.append(text)
        else:
            paragraphs[-1] += " " + text
        fresh = False
    return "\n".join(paragraphs)


def plain(text):
    """`text` without Markdown marks, and where each link was: (start, end, target)."""
    out, links, at, length = [], [], 0, 0
    for m in [*LINK.finditer(text), None]:
        piece = re.sub(r"\*\*|`", "", text[at : m.start() if m else len(text)])
        out.append(piece)
        length += len(piece)
        if m:
            words = re.sub(r"\*\*|`", "", m.group(1))
            links.append((length, length + len(words), m.group(2)))
            out.append(words)
            length += len(words)
            at = m.end()
    return "".join(out), links


def locate(text, claim):
    """Where `claim` stands in `text`, or None. Any run of spaces or line breaks matches any other."""
    words = [re.escape(w) for w in plain(claim)[0].split()]
    m = re.search(r"\s+".join(words), text) if words else None
    return m.span() if m else None


def context(node_name, node, claim, edge, sources):
    """The node's paragraphs cut into marked pieces, and its sources with the likeliest first."""
    text, links = plain(unwrap(node))
    span = locate(text, claim)
    tags = [m.span() for m in re.finditer(r"\[(verified|inference|open)\]", text)]
    first = {}

    def href(target):
        ids = slugs(target)
        if not ids:
            return None
        if ids[0] not in first:
            first[ids[0]] = (sources.entry(ids[0])["links"] or [None])[0]
        return first[ids[0]]

    cuts = {0, len(text)} | {i for i, c in enumerate(text) if c == "\n"} | {i + 1 for i, c in enumerate(text) if c == "\n"}
    for start, end in [*tags, *([span] if span else []), *((s, e) for s, e, _ in links)]:
        cuts |= {start, end}
    paragraphs, cuts = [[]], sorted(cuts)
    for start, end in zip(cuts, cuts[1:]):
        if text[start:end] == "\n":
            paragraphs.append([])
            continue
        piece = {"text": text[start:end]}
        if span and span[0] <= start and end <= span[1]:
            piece["claim"] = True
        if (start, end) in tags:
            piece["tag"] = text[start + 1 : end - 1]
        target = next((t for s, e, t in links if s <= start and end <= e), None)
        if target and href(target):
            piece["href"] = href(target)
        paragraphs[-1].append(piece)

    # A citation usually follows its claim. So: the next one after it, then the last before it, and so on outwards.
    # For a claim that is a link, the linked node comes first.
    # One whose entry shares the claim's names and numbers moves up, by up to twelve places.
    middle = span[1] if span else 0
    after = [t for s, _, t in links if s >= middle - 1]
    before = [t for s, _, t in reversed(links) if s < middle - 1]
    inside = [t for s, _, t in links if span and span[0] <= s < span[1]]
    outwards = [t for pair in itertools.zip_longest(after, before) for t in pair if t]
    order = []
    for target in [*re.findall(r"\S+\.(?:yml|md)", edge), *inside, *outwards]:
        for slug in slugs(target) or sources.behind(node_name, target):
            order.append((slug, None if slugs(target) else pathlib.PurePath(target).stem))
    order += [(slug, None) for slug in slugs(node)]
    seen, listed = set(), []
    for slug, via in order:
        if slug not in seen:
            seen.add(slug)
            listed.append({**sources.entry(slug), "via": via})
    ranks = {s["id"]: i - 12 * sources.shared(s["id"], claim) for i, s in enumerate(listed)}
    listed.sort(key=lambda s: ranks[s["id"]])
    return {"found": bool(span), "paragraphs": [p for p in paragraphs if p], "sources": listed}


class Review:
    def __init__(self, folder, repo):
        self.folder = pathlib.Path(folder).resolve()
        self.sheet = self.folder / "sheet.md"
        self.log_path = self.folder / "rulings.json"
        self.sources = Sources(repo)
        self.log = json.loads(self.log_path.read_text()) if self.log_path.exists() else {}
        blocks = self.blocks()
        blank = [n for n, b in blocks.items() if field(b, "verdict") not in VERDICTS]
        if blank:
            sys.exit(f"the agent has not finished: claim(s) {', '.join(blank)} have no verdict. See AUDIT.md, step 2.")
        self.todo = [n for n, b in blocks.items() if "(check)" in b.splitlines()[0] or field(b, "verdict") != "held"]

    def blocks(self):
        parts = re.split(r"(?m)^(?=## \d+)", self.sheet.read_text())[1:]
        return {re.match(r"## (\d+)", p).group(1): p for p in parts}

    def agent(self, number, block):
        """What the agent said, once it may be seen."""
        entry = self.log.get(number, {})
        if not (field(block, "ruling") or entry.get("peeked")):
            return None
        return {"verdict": field(block, "verdict"), "passage": field(block, "passage"), "check": "(check)" in block.splitlines()[0]}

    def state(self):
        blocks, claims = self.blocks(), []
        for number in self.todo:
            entry = self.log.get(number, {})
            claims.append(
                {
                    "number": number,
                    "ruling": field(blocks[number], "ruling"),
                    "first": entry.get("first", ""),
                    "note": entry.get("note", ""),
                    "peeked": entry.get("peeked", False),
                    "seconds": entry.get("seconds", 0),
                    "agent": self.agent(number, blocks[number]),
                }
            )
        return {"claims": claims, "folder": str(self.folder), "total": len(blocks)}

    def claim(self, number):
        if number not in self.todo:
            return None
        block = self.blocks()[number]
        name = re.search(r"(?m)^- node: ([^\s,]+)", block).group(1)
        text = re.search(r"(?m)^> (.*)$", block).group(1)
        edge = re.search(r"(?m)^- edge: (.*)$", block)
        node = (self.folder / "nodes" / f"{number}.yml").read_text()
        label = re.search(r"(?m)^label:\s*(.+)$", node)
        results = self.folder / "results" / number
        return {
            "number": number,
            "node": name,
            "label": plain(label.group(1).strip().strip("\"'"))[0] if label else name,
            "claim": plain(text)[0],
            "edge": edge.group(1) if edge else None,
            "results": [{"name": f.name, "text": f.read_text()} for f in sorted(results.glob("*"))] if results.is_dir() else [],
            **context(name, node, text, edge.group(1) if edge else "", self.sources),
        }

    def save(self, number, change):
        if number not in self.todo:
            return None
        entry = self.log.setdefault(number, {})
        entry["seconds"] = max(0, round(float(change.get("seconds", entry.get("seconds", 0)))))
        if "note" in change:
            entry["note"] = str(change["note"])[:4000]
        if change.get("peek") and not entry.get("first"):
            entry["peeked"] = True
        ruling = change.get("ruling")
        if ruling in VERDICTS:
            entry.setdefault("first", ruling)
            entry["final"] = ruling
            text = self.sheet.read_text()
            block = self.blocks()[number]
            if not re.search(r"(?m)^ruling:", block):
                raise ValueError(f"claim {number} has no ruling line")
            write(self.sheet, text.replace(block, re.sub(r"(?m)^ruling:.*$", f"ruling: {ruling}", block), 1))
        write(self.log_path, json.dumps(self.log, indent=1, ensure_ascii=False) + "\n")
        return next(c for c in self.state()["claims"] if c["number"] == number)


def handler(review, token):
    class Handler(http.server.BaseHTTPRequestHandler):
        def reply(self, status, body, kind="application/json"):
            data = body if isinstance(body, bytes) else json.dumps(body).encode()
            self.send_response(status)
            self.send_header("Content-Type", f"{kind}; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("Referrer-Policy", "no-referrer")
            self.end_headers()
            self.wfile.write(data)

        def path_parts(self):
            """The path after the token. Another site cannot know the token, so it can read and change nothing."""
            parts = self.path.split("?")[0].strip("/").split("/")
            return parts[1:] if secrets.compare_digest(parts[0].encode(), token.encode()) else None

        def do_GET(self):
            parts = self.path_parts()
            if parts == []:
                return self.reply(200, (HERE / "review.html").read_bytes(), "text/html")
            if parts == ["state"]:
                return self.reply(200, review.state())
            if parts and len(parts) == 2 and parts[0] == "claim":
                claim = review.claim(parts[1])
                if claim:
                    return self.reply(200, claim)
            self.reply(404, {"error": "not found"})

        def do_POST(self):
            parts = self.path_parts()
            if parts and len(parts) == 2 and parts[0] == "claim":
                try:
                    change = json.loads(self.rfile.read(min(int(self.headers["Content-Length"]), 65536)))
                    saved = review.save(parts[1], change)
                except (ValueError, TypeError, OSError) as e:
                    return self.reply(400, {"error": str(e)})
                if saved:
                    return self.reply(200, saved)
            self.reply(404, {"error": "not found"})

        def log_message(self, *args):
            pass

    return Handler


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("folder", help="the folder with the audited sheet.md")
    p.add_argument("--repo", help="the corpus, read only for the addresses of its sources")
    p.add_argument("--port", type=int, default=0, help="default: any free port")
    p.add_argument("--no-open", action="store_true", help="print the address and do not open a browser")
    a = p.parse_args()
    review, token = Review(a.folder, a.repo), secrets.token_urlsafe(16)
    if not review.todo:
        sys.exit("no claim in this sheet needs a ruling")
    server = http.server.HTTPServer(("127.0.0.1", a.port), handler(review, token))
    url = f"http://127.0.0.1:{server.server_port}/{token}/"
    print(f"{len(review.todo)} claims to rule on. Open {url}\nEvery ruling is saved as you make it. Press Ctrl-C to stop.", flush=True)
    if not a.no_open:
        webbrowser.open(url)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print()


if __name__ == "__main__":
    main()
