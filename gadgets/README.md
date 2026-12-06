# Gadgets

Physical hardware prototypes, mechanical CAD assemblies, and 3D-printable gadget projects live in this directory.

Each gadget is stored in its own subdirectory under `gadgets/<name>/` with a declarative `gadget.toml` manifest for [`mmcad`](https://github.com/Mediocre-Maker/mmcad) CAD/DFM verification, [`mmsim`](https://github.com/Mediocre-Maker/mmsim) physical simulation / digital-twin checks, and slicer-ready bundle packaging (`mmgadget pack`).

## Creating a New Gadget

Scaffold a new gadget cleanly using the `mmgadget` CLI:

```bash
mmgadget new <name>
# Example with a digital-twin simulation target:
mmgadget new demo-bracket --sim rubber-band --json
```

This generates `gadgets/<name>/gadget.toml`, `gadgets/<name>/README.md`, and a starter `gadgets/<name>/cad/part.forma` file.

## Software, AI & Web-Only Tools

Software, AI, and web-only tools (including `voice-clone`) have moved to [`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools).
