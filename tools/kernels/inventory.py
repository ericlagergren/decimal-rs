"""Export inherent method signatures from stable rustdoc's public type pages."""
import csv
import html
import re
import sys
from pathlib import Path


def collect(directory, features):
    for page in sorted(Path(directory).rglob("struct.*.html")):
        name = page.name.split(".")[1]
        source = page.read_text()
        for method, sig in re.findall(
            r'<section id="method\.([^"]+)"[^>]*>.*?<h4 class="code-header">(.*?)</h4>',
            source, re.S
        ):
            text = " ".join(html.unescape(re.sub(r"<[^>]+>", "", sig)).split())
            if text.startswith("pub "):
                yield features, name, method, "const fn" in text, text


if __name__ == "__main__":
    writer = csv.writer(sys.stdout)
    writer.writerow(["build", "type", "method", "const", "signature"])
    for directory, features in zip(sys.argv[1:], ["core", "alloc"]):
        rows = list(collect(directory, features))
        required = {"Bid128", "Dpd256", "Fixed32", "Scaled96", "Compact64", "Numeric",
                    "Rational256", "ExactDot"}
        if features == "alloc":
            required.update(["Decimal", "Rational"])
        missing = required.difference(r[1] for r in rows)
        if missing:
            raise ValueError(f"missing type pages: {missing}")
        writer.writerows(rows)
