# Hull Studio

Hull Studio is a separate local ship editor. Open it with `make hull-studio`
from the Meridian checkout with the pinned Rust toolchain. It starts with
Peregrine Mk III, including both original meshes, its palette and its 69
collision pieces. The browser connects only to the loopback server. Stop the
server with Quit Studio or Ctrl+C in its terminal.

Studio uses local HTTP on `127.0.0.1` and does not serve network clients. It checks the local Host and, when sent, Origin. The server serves only its shipped editor assets and the JSON API. Browser uploads do not select paths on the server; use the local CLI to open a split definition or write to an explicit export path.

## Author a ship

1. Open a ship definition or start with the reference. Give a new ship its own
   ID and name. Save your definition to keep work in progress.
2. Set the scale in metres per model unit. Use matching group numbers on the
   detailed and native meshes to enclose those vertices in one smooth piece.
   A convex piece bridges everything between its vertices. Use separate groups
   on opposite sides of an opening you want to keep. Each triangle belongs to
   one group. Omitting the groups lets Studio group each mesh by connected
   components, with separate groups for the two meshes.
3. Add named clearance probes. Their start, end and radius are in metres in
   ship coordinates. A probe represents the space a moving sphere needs.
   Inspect the visible mesh alongside the envelope, rotate the view, and check
   each opening and each reported clearance.
4. Validate and export. Export checks the same definition with the Rust
   collision engine and produces a self-contained JSON package. Editing the
   definition invalidates the preceding result. A failed clearance blocks
   export. A package may carry null engineering data where mass or inertia is
   unknown.
5. In the standalone app, choose **Open in Showroom** to inspect your ship in
   the game. This opens a disposable commander profile and removes it when
   the game exits. In development builds the window title includes the inspected
   ship’s name and local ID. Use those to find its window when several are open.
   You can also pass a new ship to the Meridian desktop executable with
   `--hull-package PATH`. For a variant sharing a catalogue identity, use
   `--inspect-hull-package PATH` to compare it with the original in the
   Ship Showroom. This workflow adds an inspectable hull. Encounters, purchase
   eligibility and ownership are governed by the campaign.

## Inputs and measurements

Schema 1 includes identity, two indexed triangle meshes, group membership,
scale, rounding, RGB materials, optional alpha and emission, per-face materials,
optional per-corner UVs and original atlas selection, flight speed, optional
mass/centre of mass/inertia, probe routes and provenance. The original fleet
example carries its source hashes and MIT notice. Keep the attribution when
deriving a ship from those assets. The editor's mesh overlay approximates the
analytic collision surface; the runtime tests use the analytic pieces.

The fit readout measures distance to the detailed visible mesh. For the exact
Peregrine reference, the project also has a verified full upper bound. For
edited shapes the readout samples the drawn piece surfaces, including portions
where pieces overlap. The largest sample identifies a location to inspect.
It does not bound the entire envelope.

For split source files, pass `--definition path/to/ship.json` when starting
the editor. For each mesh, materials, face material list or face texture list,
the local definition can use an object such as `{"file":"models/detail.json"}`.
Paths are relative to the definition's directory. Saving from the editor or
exporting in the terminal produces inline data. To export in the terminal:

```sh
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- studio --definition ship.json --export ship.hull.json
```

Relative exports stay within the current directory. To export elsewhere, specify an absolute file path in an existing directory. Studio refuses parent traversal and symbolic links in output paths. It keeps the output directory open during validation and writes the result there only after validation passes.

On Windows, use the complete stored filename when replacing an existing export. A different case works for replacement when the filesystem resolves both spellings to the same file and Windows ordinal comparison treats the names as equal.

To select an already built validator, pass `--validator PATH`.

## Standalone desktop build

Build the validator for the host with `cargo build --release --locked -p meridian-hull-tool`.
Build `meridian-desktop` in release mode as well to include the Showroom.
Package the editor with the release build of xtask.

```sh
cargo run --release --locked --manifest-path tools/xtask/Cargo.toml -- package-studio --validator target/release/meridian-hull-tool --game target/release/meridian-desktop --dist OUTPUT
```

On Windows use `meridian-hull-tool.exe`. On macOS pass an existing Developer ID
Application identity with `--signing-identity` for a signed bundle. The output
includes the Rust validator, editor assets, original reference
definition and notices. The installed app opens the editor in the default
browser and can run without a checkout or an internet connection.

With `--game`, the macOS bundle contains a separately identifiable **Meridian
Hull Showroom** helper application. Packaging installs its Medusa icon
before signing the helper and then the outer Studio. Windows and
checkout-based development use the direct game executable. Each Studio
instance supports one Showroom at a time. Close the game normally before
inspecting another hull. The Showroom checks first-frame readiness and uses
its own disposable profile.

## Schema 1 limits

The validator accepts a JSON package up to 64 MiB. Each mesh supports up to
100,000 vertices. The detailed mesh supports 200,000 faces and the native
mesh supports 512. A package may have up to 1,024 local groups with 5,344
points per group, counting both meshes, and 256 clearance routes. Rounding
must be positive and at most 20 mm. The gap measured at concave surfaces can
exceed that rounding distance wherever a convex group bridges a recess.

## Harrier stock inspection

Search for **Harrier** or **SH026** in the Showroom and select its blueprint
fabrication row. Its stock model uses the original 8,884 detailed faces and
512 bare native faces. The earlier 2,852-face export includes preview hardware.
The source archive retains that export for comparison.

The Studio definition preserves the orange-and-black palette, the three
original maps and 180 rounded collision groups. Its four clearance probes
run through the pod channels and the empty rails. The 25,545 kg dry mass
appears only in the legacy profile.

## Archived mesh inspection

Schema 2 accepts archived low-detail artwork for local inspection. Each mesh
can hold up to 200,000 faces. The 64 MiB file limit, 100,000-point limit per
mesh and support-group limits still apply. A schema-2 package can carry native
face material indices. It carries neither a flight specification nor an
engineering qualification.

Build the archive in Studio, then choose **Open in Showroom** if you want to
see it in the disposable game session. The Studio export command refuses
schema 2. To inspect an external schema-2 file in the standalone game, use
`--inspect-hull-package`. The station Showroom can also display a bundled,
authenticated archive for a stock catalogue entry. The [Vulture Mk II archive](../integration/sh038-vulture-mk-ii/ORIGINAL-INSPECTION.json)
and [Vulture Mk III archive](../integration/sh039-vulture-mk-iii/ORIGINAL-INSPECTION.json)
retain the original detailed and native artwork and both face-material tables.
Schema 1 retains the 512-face native limit for flight export.

To check either archive against a local clone of the original L337 sources, run
the following commands from the Meridian checkout. The verifier also compares
each vertex’s group with its pinned Meridian archive. A shallow checkout can
use the committed copy of that archive. The verifier checks the same original
SHA-256 before decoding either copy.
The package argument must select one of these two bundled archive files, not an external file or redirected path. Select the root of a local L337 clone or a bare Git repository as the second argument. The verifier rejects metadata and interior directories, ignores inherited Git environment overrides, and reads fixed Git objects without replacement refs or changes to either repository.

```sh
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- verify-stock \
  integration/sh038-vulture-mk-ii/ORIGINAL-INSPECTION.json /path/to/l337
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- verify-stock \
  integration/sh039-vulture-mk-iii/ORIGINAL-INSPECTION.json /path/to/l337
```

## Serval Fighter

The [SH041 Serval Fighter](SERVAL-GAMEPLAY-ENVELOPE.md) opens in the stock Showroom with its 4,236-face detailed model. Its 224-face native model and detailed model share 23 rounded supports. The package keeps the original flight and engineering references for inspection.

## Vulture Mk I

The [SH037 Vulture Mk I](VULTURE-MK-I-GAMEPLAY-ENVELOPE.md) opens in the stock Showroom with all 8,272 original detailed faces. The Studio definition uses the 512-face proxy. The original 3,016-face native mesh remains in the source archive.

## Newt Escape Pod

The [Newt capsule](../integration/sh040-newt-escape-pod/README.md) can be selected by name or SH040 in the station Showroom. Its original native shell and internal detailed artwork form one rounded support. The capsule is permanently unavailable for purchase.

## Zebu stock inspection

Search for **SH036** or **Zebu** in the station Showroom. The stock entry opens the original long-haul trader with its detailed artwork, 192-face native mesh and three texture maps. The 64,051 kg engineering budget remains a source reference. The stock package supplies no active engineering mass. The [Zebu hull record](ZEBU-GAMEPLAY-ENVELOPE.md) gives the measured differences between the meshes and the station clearance.

## Panther Scout stock inspection

Search for **SH033** or **Panther Scout** in the station Showroom. The forest-ivory Scout retains its survey spine, paired sails and original 320-face native mesh. Its 35 rounded supports leave four passages open. The [Scout hull record](../integration/sh033-panther-scout/README.md) gives the source measurements and contact checks.

## Panther Explorer stock inspection

Search for **SH032** or **Panther Explorer** in the station Showroom. The forest-ivory Explorer has a panoramic cabin, glazed side windows and two low drive sleds. The original native mesh has 352 faces. The [Explorer geometry record](PANTHER-EXPLORER-GAMEPLAY-ENVELOPE.md) gives the arch and station clearance measurements.

## Okapi stock inspection

Search for **SH029** or **Okapi** in the station Showroom. The slate-and-orange trader retains its three pallets, raised top rails and original 120-face native mesh. Its [geometry record](OKAPI-GAMEPLAY-ENVELOPE.md) gives the measured clearances and the source of its empty-hull mass reference.

## Ibex stock inspection

Search for **SH027** or **Ibex** in the station Showroom. Its forest-and-ivory hull has two cargo keels, a cross bridge and a central trench. The [Ibex geometry record](IBEX-GAMEPLAY-ENVELOPE.md) gives the source meshes, channel clearances and station contact evidence.
