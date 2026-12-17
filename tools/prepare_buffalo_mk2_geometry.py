"""Authenticate and prepare Buffalo Mk II's corrected SH014 source and detailed visual."""
import buffalo_source_geometry as geometry


HULL = 'SH014'
FOLDER = geometry.ROOT / 'assets/fleet' / HULL.lower()
PINS = {
    'resource.toml': '0d5b91041b4e8afc4d9ca851ffc2575f4eda41b5458fec03099930aeb119b7c5',
    'pre-correction-native-export.json': '8b7a13e0914b53fddfe92a0ba333976d6ed6b15d0851e23380e2be8521adf995',
    'contract.toml': '17f2bcd6a0b854eb3c3f05714e6eca1fe2abb6935d79137dd4e222b78ec103e7',
    'LICENSE': '033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766',
}


def prepare(folder):
    return geometry.prepare(
        folder, PINS, hull=HULL, label='Buffalo Mk II', calibration=33.212560386473434, length=110.00000000000001,
        source_magic=b'MSH014V1', visual_magic=b'BM2LVIZ1', include_native_visual=True,
    )


if __name__ == '__main__':
    geometry.run_cli(__doc__, FOLDER, HULL, prepare)
