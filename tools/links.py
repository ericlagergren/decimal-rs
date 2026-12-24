"""Check that relative links in the tracked Markdown files resolve.

Run from the repository root. A target must be a tracked file or directory,
and a fragment must match a heading as GitHub derives its anchor. Line
anchors such as #L10 are not checked.
"""
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path
from posixpath import dirname, join, normpath

LINK = re.compile(r'\]\(\s*<?([^)\s>]+)>?[^)]*\)|^ {0,3}\[[^\]]+\]:\s+<?([^\s>]+)', re.M)
# An external URL or a path to a Rust item in the rustdoc pages.
SKIP = re.compile(r'[a-z][a-z0-9+.-]*:|.*::', re.I)


def prose(text):
    """Blank out fenced blocks, keeping the line numbers."""
    fence, lines = None, []
    for line in text.split('\n'):
        mark = re.match(r' {0,3}(`{3,}|~{3,})', line)
        if fence:
            if mark and mark[1].startswith(fence) and not line.strip(' `~'):
                fence = None
            line = ''
        elif mark:
            fence, line = mark[1], ''
        lines.append(line)
    return '\n'.join(lines)


def anchors(text):
    seen, found = Counter(), set()
    for title in re.findall(r'^ {0,3}#{1,6}\s+(.+?)\s*#*\s*$', prose(text), re.M):
        title = re.sub(r'!?\[([^\]]*)\]\([^)]*\)', r'\1', title)
        slug = re.sub(r'[^\w\- ]', '', title.lower()).replace(' ', '-')
        found.add(f'{slug}-{seen[slug]}' if seen[slug] else slug)
        seen[slug] += 1
    return found


def main():
    files = set(subprocess.check_output(['git', 'ls-files'], text=True).splitlines())
    known = files | {str(d) for f in files for d in Path(f).parents}
    pages = {f: Path(f).read_text() for f in sorted(files) if f.endswith('.md')}
    count = errors = 0
    for page, text in pages.items():
        text = prose(text)
        # Code spans can hold text shaped like a link.
        text = re.sub(r'(?<!`)`[^`\n]+`(?!`)', lambda m: '`' * len(m[0]), text)
        for m in LINK.finditer(text):
            target = m[1] or m[2]
            if SKIP.match(target):
                continue
            count += 1
            path, _, fragment = target.partition('#')
            path = normpath(join(dirname(page), path)) if path else page
            if path not in known:
                problem = 'no such file'
            elif (fragment and path in pages and not re.match(r'L\d', fragment)
                    and fragment not in anchors(pages[path])):
                problem = 'no such heading'
            else:
                continue
            errors += 1
            print(f'{page}:{text.count(chr(10), 0, m.start()) + 1}: {target}: {problem}')
    print(f'Checked {count} links in {len(pages)} files, {errors} broken')
    return errors > 0


if __name__ == '__main__':
    sys.exit(main())
