# Original station inspections

Select the catalogue ID in the station Showroom to inspect its installed L337 artwork.
The registered detailed mesh supplies the visible triangles, materials and corner UVs.
The read-only package also contains the installed native mesh. Studio refuses flight
export. Inspection groups follow connected source vertices with 2 cm rounding.

Each source receipt identifies the installed resource, original design, showroom
archive and the scale used for inspection. Reproduce any row by running
`cargo run --locked --manifest-path tools/xtask/Cargo.toml -- inspection integration/sh028-lion-citadel/SOURCE.json --check`
from the repository root.

| ID | Catalogue name | Detailed faces | Installed native faces | Archived native matches installed | Source receipt |
| --- | --- | ---: | ---: | --- | --- |
| SH028 | Lion Citadel | 10,056 | 488 | No | [Source](../integration/sh028-lion-citadel/SOURCE.json) |
| SH034 | Frog Station | 6,328 | 512 | No | [Source](../integration/sh034-frog-station/SOURCE.json) |
| SH102 | Dhole Haven | 6,336 | 512 | No | [Source](../integration/sh102-dhole-haven/SOURCE.json) |

Lion Citadel uses 488 registered native faces. The [earlier 2,408-face archive](../assets/fleet/sh028/archived-native.json) remains available under the digest in the source receipt.

Frog Station uses 512 registered native faces. The [earlier 1,624-face archive](../assets/fleet/sh034/archived-native.json) remains available under the digest in the source receipt.

Dhole Haven uses 512 registered native faces. The [earlier 1,624-face archive](../assets/fleet/sh102/archived-native.json) remains available under the digest in the source receipt.
