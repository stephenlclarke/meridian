# Toad Drug Factory stock inspection

Toad Drug Factory (SH164) is a catalogue station. The station Showroom displays 4,108 detailed faces with the original palette and material assignments. The native mesh matches the original L337 archive in its complete vertex, triangle and appearance tables. The original physical record gives a scale of 60000000/887723 metres per source unit. The stock package applies that scale once to the original positions.

The stock registry uses the schema-2 inspection loader. The 940-face original exceeds the 512-face flight limit. Studio refuses flight export and the archive declares no engineering or flight specification. The original engineering record remains with the sources.

## Reproduce

```sh
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- inspection integration/sh164-toad-drug-factory/SOURCE.json --check
```

The source manifest records the immutable L337 revision and individual input hashes. The imported MIT notice is in the source folder. [Original inputs](../assets/fleet/sh164) · [Inspection package](../integration/sh164-toad-drug-factory/ORIGINAL-INSPECTION.json)
