"""Choose a safe output for a canonical or scratch Hull Studio definition."""
from atomic_asset_output import checked_directory, checked_file, temporary_path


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
