# mmgadget

[한국어 (Korean)](README.ko.md)

A multi-gadget monorepo for Mediocre Maker's **physical hardware prototypes, mechanical CAD assemblies, and 3D-printable gadgets** — combining parametric CAD/DFM verification (`mmcad`), physical simulation and digital twins (`mmsim`), and reproducible slicer bundles (`mmgadget pack`).
Design, simulation, optimization, and physical 3D-printing workflows and results are shared on Mediocre Maker YouTube.

> **Looking for software, AI, or web-only tools (including `voice-clone`)?** Those projects have moved to [`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools).

## Public Ecosystem & Digital Twin Linkage

- **[`Mediocre-Maker/mmcad`](https://github.com/Mediocre-Maker/mmcad)**: Headless parametric CAD pipeline for `.3mf` / `.step` / `.stl` / `.glb` export and automated clearance, assembly, and DFM gating.
- **`Mediocre-Maker/mmgadget`** (this repository): Physical hardware prototypes, mechanical CAD assemblies, declarative `gadget.toml` manifests, and 3D-printable slicer bundles organized under `gadgets/`.
- **[`Mediocre-Maker/mmsim`](https://github.com/Mediocre-Maker/mmsim)**: Physical simulation and **Digital Twin** environments where physical mechanisms operate and are validated before printing.
- **[`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools)**: Software, AI, and web-only tools (including `voice-clone`).
- **End-to-end linkage**: Dimensions, parameters, manifests, and CAD mesh outputs produced for `mmgadget` mechanisms are structured so [`mmsim`](https://github.com/Mediocre-Maker/mmsim) can load them directly for kinematics and physics validation before physical printing.
  ```text
  Parametric CAD & DFM gate (mmcad) → Mechanism assemblies, manifests & meshes (mmgadget) → 3D/physics digital twin validation (mmsim) → Slicer bundle & physical 3D printing
  ```

## `mmgadget` Agent-First CLI & `gadget.toml` Manifest

`mmgadget` ships a pure-Rust, zero-external-crate CLI (`crates/mmgadget-cli`) aligned with the shared Mediocre Maker Agent-First CLI contract (`mmcad` ↔ `mmgadget` ↔ `mmsim`).

### Build & Quick Start

```bash
cargo build --release
./target/release/mmgadget schema --json
./target/release/mmgadget list --json
./target/release/mmgadget new demo-bracket --sim rubber-band --json
./target/release/mmgadget info demo-bracket --json
./target/release/mmgadget verify demo-bracket --json
```

### Subcommands & Deterministic Exit Codes

- **`mmgadget list [--json]`**: Discover physical gadget directories under `gadgets/` and summarize manifest, CAD, and simulation targets.
- **`mmgadget info <name> [--json]`**: Validate `gadgets/<name>/gadget.toml` and inspect resolved documentation, CAD/DFM settings, simulation parameters, and pack targets.
- **`mmgadget new <name> [--summary "..."] [--cad|--no-cad] [--sim <target>] [--force] [--json]`**: Scaffold `gadgets/<name>/gadget.toml`, `README.md`, and an optional Forma-Pipe `cad/part.forma` stub.
- **`mmgadget schema [--json]`**: Emit the machine-readable CLI and `gadget.toml` JSON schema (`schema_version: "1.0.0"`).
- **`mmgadget verify <name> [--skip-cad] [--skip-sim] [--mmcad-bin PATH] [--mmsim-bin PATH] [--json]`**: Execute deterministic three-stage verification:
  1. `manifest`: schema validation, directory ID equality, safe relative path checks, and declared file existence.
  2. `cad` (when `[cad]` is configured): runs `mmcad check --json` for `.forma`/`.fdsl` scripts or `mmcad inspect --print-check --strict --json` for `.glb`/`.stl`/`.obj`/`.3mf` meshes.
  3. `sim` (when `[sim]` is configured): runs `mmsim verify <target> --json`, forwarding `preset`, `scenario`, `duration_s`, `sample_rate_hz`, `[sim.params]`, and piping CAD JSON output via `--params-json -` when `pipe_cad_geometry = true`.
- **`mmgadget pack <name> --out <dir> [--skip-verify] [--skip-cad] [--skip-sim] [--mmcad-bin PATH] [--mmsim-bin PATH] [--json]`**: Run `verify` (unless `--skip-verify`), copy manifest/docs/includes, export CAD artifacts (`.3mf`, `.stl`, `.step`, `.glb`, PNG render, SVG blueprint) via `mmcad eval`, generate `sim/telemetry.json` (plus WAV when supported) via `mmsim run`, and emit `bundle-manifest.json` + pure-Rust `SHA256SUMS.txt`.
- **`mmgadget version [--json]`**: Emit CLI version and MIT license metadata.

**Shared Agent-First Contract (`--json` & Exit Codes)**:
- `--json` emits **exactly one compact JSON object** on `stdout` (for success, verification failures, and errors), routing subprocess/diagnostic logs strictly to `stderr`.
- Tool discovery checks `--mmcad-bin` / `--mmsim-bin`, `MMCAD_BIN` / `MMSIM_BIN`, `PATH`, and sibling build directories (`../mmcad/target/release/mmcad`, `../mmsim/target/release/mmsim`).
- Exit codes: `0` (pass), `1` (usage/CLI error, unknown gadget, invalid `gadget.toml`, missing tool binary, I/O/runtime error), `2` (manifest integrity failure, CAD/DFM gate failure, or `mmsim` physics verification failure).

### Declarative `gadgets/<name>/gadget.toml` Format

```toml
[gadget]
id = "elastic-ring"
name = "Elastic Ring"
version = "0.1.0"
summary = "Printable elastic ring with digital-twin acoustic verification"
status = "prototype" # concept | prototype | verified | released
license = "MIT"
tags = ["mechanism", "3d-print", "digital-twin"]
docs = ["README.md"]

[cad]
tool = "mmcad"
source = "cad/part.forma"
dialect = "pipe"     # pipe | compact
unit = "mm"          # mm | cm | m | in
scene = false
strict = true
print_check = true
min_wall_mm = 0.8
max_overhang_deg = 45.0
bed_mm = "256x256x256"
exports = ["3mf", "stl", "step", "glb"]
render_png = "cad/preview.png"
draw_svg = "cad/blueprint.svg"

[sim]
tool = "mmsim"
target = "rubber-band"
preset = "thin_stationery"
scenario = "pluck"
duration_s = 0.25
sample_rate_hz = 48000
pipe_cad_geometry = true

[sim.params]
damping = 0.015

[pack]
include = ["README.md"]
slicer_profile = "bambu-x1c-0.2mm"
checksums = true
```

## Hardware / CAD & 3D-Printing Workflow

- **CAD, Verification & Artifact Export**: Parametric CAD modeling, automated clearance/assembly and DFM checks (via [`mmcad`](https://github.com/Mediocre-Maker/mmcad)), and `.3mf` / `.step` / `.stl` / `.glb` export are kept reproducible in code and gated via `mmgadget verify`.
- **Physical Simulation & Digital Twin Validation**: Mechanisms declare `[sim]` targets so [`mmsim`](https://github.com/Mediocre-Maker/mmsim) validates physical and acoustic behavior before printing, optionally piping CAD geometry JSON via `pipe_cad_geometry = true`.
- **Slicer Bundles & Windows Bambu Studio Workflow**: `mmgadget pack <name> --out <dir>` assembles verified `.3mf` / `.stl` / `.step` / `.glb` exports, preview renders, blueprints, simulation telemetry, `bundle-manifest.json`, and `SHA256SUMS.txt`. Generated `.3mf` / `.stl` files are opened in **Bambu Studio on Windows** to review orientation, supports, and filament/AMS settings before physical printing.
- **Public Model Distribution (Optional)**: Finished 3D-printable models may also be shared via platforms such as MakerWorld.

## Repository Structure

```text
mmgadget/
├── Cargo.toml
├── Cargo.lock
├── LICENSE
├── CONTRIBUTING.md
├── CLAUDE.md
├── README.md
├── README.ko.md
├── crates/
│   └── mmgadget-cli/  # Pure-Rust, 0-external-crate Agent-First CLI (`mmgadget`)
└── gadgets/
    └── README.md      # Physical hardware & 3D-printable gadgets (`gadgets/<name>/gadget.toml`)
```

## Principles

- **Physical Hardware Focus**: `mmgadget` is dedicated strictly to physical hardware prototypes, mechanical CAD assemblies, and 3D-printable gadgets. Software, AI, and web-only tools (including `voice-clone`) live in [`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools).
- **Parametric CAD, DFM & Digital Twin Reuse**: Every mechanism relies on reproducible parametric CAD and automated clearance/assembly/DFM verification (`mmcad`) so dimensions, parameters, manifests, and CAD meshes can be reused directly across both [`mmsim`](https://github.com/Mediocre-Maker/mmsim) simulations and physical 3D printing.
- **Agent-First Reproducibility**: Declarative `gadget.toml` manifests, deterministic exit codes, compact `--json` output, and pure-Rust SHA-256 bundle verification keep every hardware build auditable and repeatable.

## Contributing

Bug reports, ideas, and feedback are welcome via **GitHub Issues**.
To keep maintenance simple and focused, **external Pull Requests are not accepted**. See [CONTRIBUTING.md](./CONTRIBUTING.md) for details.

## License

Source code and documentation in this repository are licensed under the [MIT License](./LICENSE).
