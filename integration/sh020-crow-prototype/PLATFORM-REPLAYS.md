# Crow Prototype surface-fit replays

The Linux and Windows x86-64 replays use the same 68 pieces and reproduce both certified
hull bounds. Some exposure samples differ from the original reference. The test checks each
piece against the pinned platform report and both aggregate bounds against the original report.

Both diagnostic runs used source commit `c4922b6be91d0a4e167c281f79c81ac68f472f51` and
the pinned Python dependencies. Each diagnostic ran the audit twice with identical measurements.

- [Ubuntu diagnostic](https://github.com/stephenlclarke/meridian/actions/runs/50119524581)
  recorded `SURFACE-FIT-LINUX-X86_64.json` with SHA-256
  `a447e2f0c55b9d4412f1fcf55bcd54734bdc260bb193584c7f775a580d3250de`.
- [Windows diagnostic](https://github.com/stephenlclarke/meridian/actions/runs/50116967701)
  recorded `SURFACE-FIT-WINDOWS-X86_64.json` with SHA-256
  `e87fdfb51cacc07461a41f6520c4dd39463cfe86717508bf1cefc494957173f5`.
