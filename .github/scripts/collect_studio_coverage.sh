#!/usr/bin/env bash
set -euo pipefail
PYTHON=${PYTHON:-python}
validator=${1:?Specify the locked meridian-hull-tool binary}

mkdir -p coverage
work=$(mktemp -d "$PWD/coverage/studio-python.XXXXXXXX")
cat > "$work/coveragerc" <<'CFG'
[run]
source = tools/hull_studio
relative_files = True
parallel = True
patch = subprocess
sigterm = True
CFG

# The smoke driver starts a real Studio subprocess and terminates it after HTTP requests.
COVERAGE_FILE="$work/.coverage" "$PYTHON" -B -m coverage run --rcfile="$work/coveragerc" \
  tools/hull_studio/smoke.py --validator "$validator" | tee coverage/studio-smoke.log
COVERAGE_FILE="$work/.coverage" "$PYTHON" -B -m coverage combine --rcfile="$work/coveragerc" "$work"
COVERAGE_FILE="$work/.coverage" "$PYTHON" -B - "$work/.coverage" <<'PY' | tee coverage/studio-http-coverage.txt
import ast
from pathlib import Path
import sys
from coverage import CoverageData

source = Path("tools/hull_studio/studio.py")
data = CoverageData(basename=sys.argv[1])
data.read()
lines = set(data.lines(source.as_posix()) or ())
module = ast.parse(source.read_text(encoding="utf-8"))
handler = next(node for node in module.body if isinstance(node, ast.ClassDef) and node.name == "StudioRequest")
required = {"do_GET", "do_POST", "build"}
executed = {
    node.name
    for node in (*handler.body, *module.body)
    if isinstance(node, ast.FunctionDef) and node.name in required
    and any(isinstance(statement, ast.stmt) and statement is not node and statement.lineno in lines
            for statement in ast.walk(node))
}
missing = required - executed
if missing:
    raise SystemExit(f"Studio subprocess coverage missing: {', '.join(sorted(missing))}")
print(f"Studio subprocess executed {len(lines)} lines, including do_GET, do_POST and build")
PY

COVERAGE_FILE="$work/.coverage" "$PYTHON" -B -m coverage xml --rcfile="$work/coveragerc" \
  -o coverage/studio-smoke.xml
mv "$work/.coverage" "${COVERAGE_FILE:-.coverage}.studio"
