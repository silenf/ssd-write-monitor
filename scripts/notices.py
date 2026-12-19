"""Collect release notices from the bundled fonts and Cargo.lock using cargo-about."""
from pathlib import Path
import subprocess
import tempfile


root = Path(__file__).resolve().parents[1]
parts = [
    (root / path).read_text(encoding="utf-8")
    for path in ("NOTICE", "LICENSE", "assets/OFL-Inter.txt", "assets/OFL-JetBrainsMono.txt")
]
with tempfile.TemporaryDirectory() as tmp:
    licenses = Path(tmp) / "rust.txt"
    subprocess.run(
        ["cargo", "about", "generate", "--locked", "--fail", "-o", licenses, "scripts/notices.hbs"],
        cwd=root,
        check=True,
    )
    parts.append(licenses.read_text(encoding="utf-8"))
output = root / "docs" / "THIRD-PARTY-NOTICES.txt"
text = "\n\n".join(part.strip() for part in parts)
output.write_text("\n".join(line.rstrip() for line in text.splitlines()) + "\n",
                  encoding="utf-8", newline="\n")
