# Crow Prototype surface fit on Windows

The Windows x86-64 replay uses the same 68 pieces and reproduces both certified hull bounds.
Some per-piece exposure samples differ from the original reference. The Windows test checks
each piece against the pinned Windows report and still checks both aggregate bounds against
the original report.

The [Windows diagnostic run](https://github.com/stephenlclarke/meridian/actions/runs/50116967701)
used source commit `c4922b6be91d0a4e167c281f79c81ac68f472f51` and the pinned Python
dependencies. Two runs produced the same measurements. The archived report,
`SURFACE-FIT-WINDOWS-X86_64.json`, has SHA-256
`e87fdfb51cacc07461a41f6520c4dd39463cfe86717508bf1cefc494957173f5`.
