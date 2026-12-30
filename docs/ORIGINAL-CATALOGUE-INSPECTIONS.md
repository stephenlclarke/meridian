# Original catalogue inspections

Select the catalogue ID in the station Showroom to inspect its installed L337 artwork.
The registered detailed mesh supplies the visible triangles, materials and corner UVs.
The read-only package also contains the installed native mesh. Studio refuses flight
export. Inspection groups follow connected source vertices with 2 cm rounding.

Each source receipt identifies the installed resource, original design, showroom
archive and the scale used for inspection. Reproduce any row by running
`cargo run --locked --manifest-path tools/xtask/Cargo.toml -- inspection integration/<ship-folder>/SOURCE.json --check`
from the repository root. The producer accepts the registered receipt paths in
the table below.

| ID | Catalogue name | Detailed faces | Installed native faces | Archived native matches installed | Source receipt |
| --- | --- | ---: | ---: | --- | --- |
| SH002 | Gyrfalcon Assault | 4,600 | 340 | Yes | [Source](../integration/sh002-gyrfalcon-assault/SOURCE.json) |
| SH003 | Gyrfalcon Command | 7,480 | 364 | Yes | [Source](../integration/sh003-gyrfalcon-command/SOURCE.json) |
| SH004 | Gyrfalcon Patrol | 3,640 | 252 | Yes | [Source](../integration/sh004-gyrfalcon-patrol/SOURCE.json) |
| SH005 | Bison | 2,212 | 492 | No | [Source](../integration/sh005-bison/SOURCE.json) |
| SH006 | Bison Mk II | 2,212 | 492 | No | [Source](../integration/sh006-bison-mk-ii/SOURCE.json) |
| SH007 | Impala Voyager | 5,044 | 264 | Yes | [Source](../integration/sh007-impala-voyager/SOURCE.json) |
| SH011 | Goshawk Scout | 3,532 | 1,012 | Yes | [Source](../integration/sh011-goshawk-scout/SOURCE.json) |
| SH024 | Peregrine Mk IV | 3,484 | 964 | Yes | [Source](../integration/sh024-peregrine-mk-iv/SOURCE.json) |

Bison uses the 492-face native mesh from the registered ship resource. The [earlier 876-face native archive](../assets/fleet/sh005/archived-native.json) is retained for comparison. Its digest is recorded in the Bison source receipt.

Bison Mk II uses 492 registered native faces. The [earlier 876-face archive](../assets/fleet/sh006/archived-native.json) remains available under the digest in the source receipt.
