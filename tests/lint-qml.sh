#!/usr/bin/env bash
# QML checks that matter, without drowning in qmllint's import noise.
#
# Two rules are enforced hard:
#   1. no colour / font-size / spacing literal in QML (AGENTS.md) — tokens only
#   2. no QtQuick.Controls import on the startup path (style engine + weight)
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
UI="$(cd "$HERE/../ui" && pwd)"
FAIL=0

echo "== token discipline (no literals in QML) =="
# Hex colours, named colours in a colour property, px font sizes, raw pixel
# margins. Tokens.qml is the one file allowed to define values.
while IFS= read -r hit; do
  echo "  LITERAL: $hit"
  FAIL=1
done < <(
  grep -nE '(color|border\.color)\s*:\s*"#[0-9a-fA-F]{3,8}"' "$UI"/*.qml \
    | grep -v '^\S*Tokens.qml'
  grep -nE 'font\.pixelSize\s*:\s*[0-9]+' "$UI"/*.qml \
    | grep -v '^\S*Tokens.qml'
  grep -nE '(anchors\.[a-zA-Z]*[Mm]argin|spacing)\s*:\s*[0-9]+(\s|$)' "$UI"/*.qml \
    | grep -vE '^\S*Tokens.qml' \
    | grep -vE ':\s*0(\s|$)'
)
[[ "$FAIL" == 0 ]] && echo "  ok: no colour/font/spacing literals"

echo
echo "== no QtQuick.Controls on the startup path =="
if grep -rn "^import QtQuick.Controls" "$UI"/*.qml; then
  echo "  FAIL: Controls pulls in a style engine that fights the theme tokens"
  FAIL=1
else
  echo "  ok: plain QtQuick only"
fi

echo
echo "== qmllint (syntax and resolvable references) =="
for f in "$UI"/*.qml; do
  out="$(/usr/lib/qt6/bin/qmllint "$f" 2>&1 \
        | grep -vE "was not found|Failed to import|Warnings occurred|^\s*$|import com.gust.app|Member \".*\" not found on type \"Tokens\"|Tokens is used but it is not resolved|unknown grouped property scope Accessible|Type .*(Tokens|DirModel|ThemeTokens|QaWriter).* not resolved" \
        | grep -E "^(Error|.*\.qml:[0-9]+:[0-9]+: (error|Error))" )"
  if [[ -n "$out" ]]; then
    echo "  $(basename "$f"):"
    echo "$out" | sed 's/^/    /'
    FAIL=1
  fi
done
[[ "$FAIL" == 0 ]] && echo "  ok: no QML syntax errors"

echo
echo "== brace balance =="
# qmllint gives up on a file whose imports it cannot resolve, and then
# reports success on syntactically broken QML. A mismatched brace once
# survived a PASS, so check the structure directly: this needs no imports
# and cannot be fooled by them.
for f in "$UI"/*.qml; do
  python3 - "$f" <<'PY' || FAIL=1
import re, sys
src = open(sys.argv[1]).read()
# Ignore braces inside strings and comments, in ONE left-to-right pass.
# Stripping comments first with a regex ate everything after the `//` in
# "file://" and reported four phantom unclosed braces in QuickLook.qml.
src = re.sub(r'"(?:[^"\\\n]|\\.)*"|\'(?:[^\'\\\n]|\\.)*\'|`(?:[^`\\]|\\.)*`|//[^\n]*|/\*.*?\*/',
             lambda m: '""' if m.group()[0] in '"\'`' else '', src, flags=re.S)
depth = 0
for ch in src:
    if ch == '{':
        depth += 1
    elif ch == '}':
        depth -= 1
        if depth < 0:
            print(f"    {sys.argv[1]}: closing brace with nothing open")
            sys.exit(1)
if depth != 0:
    print(f"    {sys.argv[1]}: {depth} unclosed brace(s)")
    sys.exit(1)
PY
done
[[ "$FAIL" == 0 ]] && echo "  ok: every file's braces balance"


# ---------------------------------------------------------------------------
# A property binding written over a FUNCTION CALL evaluates once and never
# again — silently, with no warning and no log line. This has cost this
# project two multi-hour debugging sessions (DESIGN §6.6.1): a pane rendered
# an empty list, a tab strip never appeared, a label stayed at its first
# value. QML tracks properties, not function results.
#
# Flags `<prop>: <something>(...)` on a declarative binding line. Signal
# handlers (on*:) and known-safe constructs are excluded.
# ---------------------------------------------------------------------------
echo "checking for bindings over function calls..."
if ! python3 - ui/*.qml <<'PYBIND'
import re, sys

# A declarative binding over a function call evaluates ONCE and never again.
# Object keys inside a function body look identical to a line-based grep, so
# track brace depth relative to the nearest `function` to tell them apart.
SAFE = re.compile(r':\s*(Qt|Math|JSON|String|Number|Boolean|parseInt|parseFloat|qsTr)\b')
# Component-scoped helpers that the window refreshes explicitly, and geometry
# helpers Qt itself re-evaluates on layout.
# indexOf/includes are Array methods on a notifying property (the binding is
# re-run when the array is reassigned); valueOf (SettingsPanel) only reads
# root.s, a QObject whose properties notify, so QML records the dependency.
# iconLook (Tokens) reads tokens.icons_rev first, a notifying property bumped
# when the MIME database finishes loading; the families arrive after the
# first paint, and qa §31 proves the bindings pick them up.
# wrapName (Tokens) is pure: its only input is the argument, a model role the
# binding reads (and so tracks) while evaluating the call.
# clock (QuickLook) is pure too: it formats the seconds it is given.
# split is a String method on a delegate role (Breadcrumbs' "path\tlabel"):
# the role is the binding's dependency, so it re-runs when the role changes.
# px and mix (Tokens) read the theme's own notifying properties, as withAlpha
# does; character (Icons) only looks a name up.
ALLOW = re.compile(r'\b(px|pad|mix|character|columns|pageStep|currentView|withAlpha|color|metric|scaled|indexOf|includes|valueOf|iconLook|wrapName|clock|split)\s*\(')
BIND = re.compile(r'^\s*(readonly\s+)?(property\s+[\w<>.]+\s+)?(?!on[A-Z])[a-z][\w.]*\s*:\s+[A-Za-z_][\w.]*\s*\(')

bad = []
for path in sys.argv[1:]:
    if path.endswith('Tokens.qml'):
        continue            # reads a QObject that emits change signals
    in_func = 0
    depth = 0
    for n, line in enumerate(open(path), 1):
        stripped = line.strip()
        if re.match(r'(function\s+\w+|on[A-Z]\w*\s*:\s*(function)?\s*\{|\w+\s*:\s*function)', stripped):
            in_func = depth + 1
        if BIND.match(line) and not SAFE.search(line) and not ALLOW.search(line):
            if in_func == 0:
                bad.append((path, n, stripped))
        depth += line.count('{') - line.count('}')
        if in_func and depth < in_func:
            in_func = 0

for path, n, text in bad:
    print("    %s:%d: %s" % (path, n, text[:100]))
sys.exit(1 if bad else 0)
PYBIND
then
  echo "    ^ these evaluate ONCE. Use a plain property refreshed explicitly,"
  echo "      or bind to a notifying property instead (DESIGN §6.6.1)."
  FAIL=1
else
  echo "  ok: no bindings over function calls"
fi

echo
echo "== every Text says how to read its text =="
# A Text with the default format reads markup in its text as markup, so a
# file named 'invoice.pdf<font size=1>.sh</font>' showed as 'invoice.pdf' in
# the list AND in the Run…? confirmation. Every Text must say textFormat:
# PlainText for names and messages, StyledText only where Gust built the
# markup itself (and escaped everything else).
if ! python3 - "$UI"/*.qml <<'PYFMT'
import re, sys
bad = []
for path in sys.argv[1:]:
    lines = open(path).read().split('\n')
    for s, l in enumerate(lines):
        if not re.match(r'^\s*Text\s*\{\s*(//.*)?$', l):
            continue
        depth, has = 0, False
        for j in range(s, len(lines)):
            t = re.sub(r'"([^"\\]|\\.)*"', '""', lines[j]).split('//')[0]
            if j > s and depth == 1 and re.match(r'^\s*textFormat\s*:', lines[j]):
                has = True
            depth += t.count('{') - t.count('}')
            if depth <= 0:
                break
        if not has:
            bad.append("%s:%d" % (path, s + 1))
for b in bad:
    print("    no textFormat: " + b)
sys.exit(1 if bad else 0)
PYFMT
then
  echo "    ^ add textFormat: Text.PlainText (names, paths and messages are never markup)"
  FAIL=1
else
  echo "  ok: every Text declares its format"
fi

echo
echo "== every QML file ships =="
# A file build.rs does not list loads in the tests, which read ui/ directly,
# and leaves the built app without a window.
UNLISTED=0
for f in "$UI"/*.qml; do
  if ! grep -qF "\"ui/$(basename "$f")\"" "$UI/../crates/app/build.rs"; then
    echo "    not in crates/app/build.rs: ui/$(basename "$f")"
    UNLISTED=1; FAIL=1
  fi
done
[[ "$UNLISTED" == 0 ]] && echo "  ok: build.rs lists every file"

echo
if [[ "$FAIL" == 0 ]]; then
  echo "QML lint: PASS"
else
  echo "QML lint: FAIL"
fi
exit "$FAIL"
