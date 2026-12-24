"""Check a lesson: every file link must exist and every quoted line must be near a link above it
or the first one below it.

Usage: check_links.py lesson.md
"""
import re
import sys
from pathlib import Path

# A box of a diagram opens its code with a line such as: click A "/shop/upload.go:31"
CLICK = re.compile(r'^\s*click \S+ "(/[^"]+?):(\d+)(?:-\d+)?"')
LINK = re.compile(r"\]\((/[^)\s]+?):(\d+)(?:-\d+)?\)")
NEAR = 40


def problems(text):
    recent, code, drawing, found, counts = [], False, False, [], [0, 0]
    rows = text.splitlines()
    for index, row in enumerate(rows):
        if row.strip().startswith("```"):
            code = not code
            drawing = code and row.strip() == "```mermaid"
            continue
        if drawing or not code:
            links = [(Path(p), int(n)) for p, n in (CLICK if drawing else LINK).findall(row)]
            for path, number in links:
                counts[0] += 1
                if not path.is_file() or number > len(path.read_text().splitlines()):
                    found.append(f"bad link {path}:{number}")
            recent = (recent + [l for l in links if l[0].is_file()])[-3:]
            continue
        line = " ".join(row.split())
        if not line or "..." in line:
            continue
        below = [(Path(p), int(n)) for later in rows[index:] for p, n in LINK.findall(later)][:1]
        counts[1] += 1
        if not any(line in " ".join(real.split()) for path, number in recent + [l for l in below if l[0].is_file()]
                   for real in path.read_text().splitlines()[max(0, number - 6):number + NEAR]):
            found.append(f"not at the link: {line}")
    return found, counts


if __name__ == "__main__":
    found, (links, quoted) = problems(Path(sys.argv[1]).read_text())
    print(f"{links} links, {quoted} quoted lines, {len(found)} problems")
    print("\n".join(found))
    sys.exit(bool(found))
