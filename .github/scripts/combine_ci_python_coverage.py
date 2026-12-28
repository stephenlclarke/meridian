"""Combine CI Python data while requiring each producer's measured lines."""

from pathlib import Path
import sys

from coverage import CoverageData


def combine(output, inputs):
    combined = CoverageData(no_disk=True)
    for source in inputs:
        data = CoverageData(str(source))
        data.read()
        contribution = {path: set(data.lines(path) or ()) for path in data.measured_files()}
        if not any(contribution.values()):
            raise ValueError(f"No measured Python lines in {source}")
        combined.update(data)
        for path, lines in contribution.items():
            if not lines.issubset(combined.lines(path) or ()):
                raise ValueError(f"Missing measured contribution from {source} for {path}")

    result = CoverageData(str(output))
    result.erase()
    result.update(combined)
    result.write()


if __name__ == "__main__":
    output, *inputs = map(Path, sys.argv[1:])
    combine(output, inputs)
