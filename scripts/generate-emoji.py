"""Generate the phone's emoji list from Unicode's emoji-test.txt.

The core embeds the result (core/src/emoji/emoji.txt) and serves it to both phones. Kept: fully-qualified emoji in
Unicode's order, without the skin-tone and hair variants (as desktop) and without the Component group, each with its
group, name and Emoji version. The source is Unicode data under the Unicode License v3; the notice is in
assets/licenses/UNICODE-LICENSE.txt, which both apps ship.

    python3 scripts/generate-emoji.py                        # download the pinned source and write the file
    python3 scripts/generate-emoji.py --source emoji-test.txt  # the same from a local copy of the source
    python3 scripts/generate-emoji.py --check                # no network: fail if the file was edited by hand
    python3 scripts/generate-emoji.py --check --source F     # fail unless F regenerates the file exactly

CI has no network, so the generated file is committed and the plain --check only proves it is what this script wrote
(the digest in its header matches its body). The check tests itself on a changed copy before trusting a pass.
"""

import argparse
import hashlib
import re
import sys
import urllib.request
from pathlib import Path

VERSION = "15.1"
SOURCE_URL = f"https://www.unicode.org/Public/emoji/{VERSION}/emoji-test.txt"
SOURCE_SHA256 = "d876ee249aa28eaa76cfa6dfaa702847a8d13b062aa488d465d0395ee8137ed9"
root = Path(__file__).resolve().parents[1]
OUT = root / "core/src/emoji/emoji.txt"
LICENSE = root / "assets/licenses/UNICODE-LICENSE.txt"

# Unicode's group name -> (id, title). Component holds the bare skin tones and hair parts and is left out.
GROUPS = {
    "Smileys & Emotion": ("smileys", "Smileys & emotion"),
    "People & Body": ("people", "People & body"),
    "Animals & Nature": ("animals", "Animals & nature"),
    "Food & Drink": ("food", "Food & drink"),
    "Travel & Places": ("travel", "Travel & places"),
    "Activities": ("activities", "Activities"),
    "Objects": ("objects", "Objects"),
    "Symbols": ("symbols", "Symbols"),
    "Flags": ("flags", "Flags"),
}
SKIN_TONES = range(0x1F3FB, 0x1F400)
HAIR = range(0x1F9B0, 0x1F9B4)
LINE = re.compile(r"^([0-9A-F ]+?)\s*;\s*([a-z-]+)\s*#\s*(\S+)\s+E(\d+\.\d+)\s+(.+)$")


def read_source(path: str | None) -> str:
    if path:
        data = Path(path).read_bytes()
    else:
        with urllib.request.urlopen(SOURCE_URL, timeout=60) as response:
            data = response.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != SOURCE_SHA256:
        raise SystemExit(f"emoji-test.txt {VERSION} should have sha256 {SOURCE_SHA256}, got {digest}")
    return data.decode("utf-8")


def build(source: str) -> str:
    groups: list[tuple[str, str, list[str]]] = []
    group = None
    for line in source.splitlines():
        if line.startswith("# group:"):
            name = line.split(":", 1)[1].strip()
            if name == "Component":
                group = None
                continue
            if name not in GROUPS:
                raise SystemExit(f"Unknown emoji group {name!r}")
            group = (*GROUPS[name], [])
            groups.append(group)
            continue
        match = LINE.match(line)
        if not match or group is None:
            continue
        points, status, emoji, version, name = match.groups()
        if status != "fully-qualified":
            continue
        codes = [int(p, 16) for p in points.split()]
        if "".join(map(chr, codes)) != emoji:
            raise SystemExit(f"Code points and emoji disagree: {line}")
        if any(c in SKIN_TONES or c in HAIR for c in codes):
            continue
        if "\t" in name or "\n" in name:
            raise SystemExit(f"Bad name: {line}")
        group[2].append(f"{emoji}\t{version}\t{name}")
    if [g[0] for g in groups] != [v[0] for v in GROUPS.values()]:
        raise SystemExit("Groups missing or out of order")
    body = "".join(f"@{gid}\t{title}\n" + "".join(f"{row}\n" for row in rows) for gid, title, rows in groups)
    return header(body) + body


def header(body: str) -> str:
    digest = hashlib.sha256(body.encode("utf-8")).hexdigest()
    return (
        f"# Emoji {VERSION} from Unicode's emoji-test.txt (sha256 {SOURCE_SHA256}).\n"
        "# Made by scripts/generate-emoji.py; do not edit. Unicode data under the Unicode License v3:\n"
        "# see assets/licenses/UNICODE-LICENSE.txt, which both apps ship.\n"
        "# Lines: @<group id>\\t<title>, then <emoji>\\t<Emoji version>\\t<name>.\n"
        f"# body-sha256 {digest}\n"
    )


def edited(text: str) -> str | None:
    """Why the file is not what this script wrote, else None."""
    # Comment lines start with "# "; the keycap emoji #️⃣ starts with "#" too, so the space counts.
    lines = text.split("\n")
    count = next(i for i, line in enumerate(lines) if not line.startswith("# "))
    head = "".join(f"{line}\n" for line in lines[:count])
    body = "\n".join(lines[count:])
    if head != header(body):
        return "its header and body disagree (edited by hand?)"
    return None


def check(source: str | None) -> None:
    text = OUT.read_text(encoding="utf-8")
    # Must-fail control: a copy with one name changed has to be caught, or the check proves nothing.
    tampered = text.rstrip("\n") + "!\n"
    if tampered == text or edited(tampered) is None:
        raise SystemExit("The check missed a changed copy; it cannot be trusted")
    problem = edited(text)
    if problem:
        raise SystemExit(f"{OUT.relative_to(root)}: {problem}. Run scripts/generate-emoji.py.")
    if source is not None and build(source) != text:
        raise SystemExit(f"{OUT.relative_to(root)} is stale. Run scripts/generate-emoji.py --source <file>.")
    if "UNICODE LICENSE V3" not in LICENSE.read_text(encoding="utf-8"):
        raise SystemExit(f"{LICENSE.relative_to(root)} must carry the Unicode License v3 notice")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--source", help="a local copy of emoji-test.txt instead of downloading it")
    parser.add_argument("--check", action="store_true", help="check the committed file instead of writing it")
    args = parser.parse_args()
    if args.check:
        check(read_source(args.source) if args.source else None)
        return
    text = build(read_source(args.source))
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(text, encoding="utf-8", newline="\n")
    rows = sum(1 for line in text.split("\n") if line and not line.startswith(("# ", "@")))
    print(f"Wrote {OUT.relative_to(root)}: {rows} emoji, {len(text.encode('utf-8'))} bytes")


if __name__ == "__main__":
    sys.exit(main())
