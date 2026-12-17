"""Authenticate and prepare Buffalo's corrected SH013 source and detailed visual."""
import buffalo_source_geometry as geometry


HULL = 'SH013'
FOLDER = geometry.ROOT / 'assets/fleet' / HULL.lower()
PINS = {
    'resource.toml': '44fd4d58e0368443bf82e6f4701e63e11132feb4a8687da38cb72df8081603d7',
    'pre-correction-native-export.json': '8928c74d6e117ce65b1bdccc31ed075a3c3777a86706f4e6296faf25975a071a',
    'contract.toml': '84abd93c7ee81072ef52d70a95e7054bf30d778e988fd05452cb6bf959a37271',
    'LICENSE': '033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766',
}


def prepare(folder):
    return geometry.prepare(
        folder, PINS, hull=HULL, label='Buffalo', calibration=23.75, length=76.0,
        source_magic=b'MSH013V1', visual_magic=b'BUFLVIZ1',
    )


if __name__ == '__main__':
    geometry.run_cli(__doc__, FOLDER, HULL, prepare)
