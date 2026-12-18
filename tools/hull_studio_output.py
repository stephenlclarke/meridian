"""Choose a safe output for a canonical or scratch Hull Studio definition."""
import argparse
import json
from pathlib import Path

from atomic_asset_output import checked_directory, checked_file, replace_output, temporary_path


def studio_definition_path(selected, canonical, repository):
    """Allow the canonical definition or a regular scratch JSON file."""
    if '..' in selected.parts or selected.suffix != '.json':
        raise ValueError('Invalid Studio definition filename')
    path = selected.absolute()
    if path != canonical:
        path, scratch = temporary_path(path)
        if path != canonical and (not path.is_relative_to(scratch) or path.is_relative_to(repository)):
            raise ValueError('Choose the canonical Studio definition or a temporary JSON file')
    checked_directory(path.parent)
    return checked_file(path)


def run_definition_cli(description, canonical, repository, build, argv):
    """Check or write the exact bytes produced by a Hull Studio generator."""
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument('--output', type=Path, default=canonical,
                        help='canonical definition or a temporary JSON file')
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args(argv)
    output = studio_definition_path(args.output, canonical, repository)
    if args.check and not output.is_file():
        raise ValueError('Studio check requires an existing definition')
    data = (json.dumps(build(), allow_nan=False, separators=(',', ':')) + '\n').encode()
    if args.check:
        if output.read_bytes() != data:
            raise ValueError('Changed Hull Studio definition: ' + output.name)
    else:
        replace_output(output, data)
