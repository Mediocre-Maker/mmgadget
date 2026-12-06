# mmgadget

Physical hardware monorepo for Mediocre Maker (`Mediocre-Maker/mmgadget`). Strictly focused on **physical hardware prototypes, mechanical CAD assemblies, and 3D-printable gadgets**, organized per gadget under `gadgets/<name>/gadget.toml`.

> Software, AI, and web-only tools (including `voice-clone`) have moved to [`Mediocre-Maker/mmtools`](https://github.com/Mediocre-Maker/mmtools).

## Public Documentation Policy

- **English primary, supplementary Korean when helpful**: Maintain primary public documentation in English (`README.md`, `gadgets/README.md`, technical `DESIGN.md`/`ROADMAP.md`, and `CLAUDE.md`), with concise supplementary Korean counterparts where useful (`README.ko.md` linked from `README.md`, and an English-first bilingual `CONTRIBUTING.md`).

## Public Ecosystem Linkage (`mmcad` ↔ `mmgadget` ↔ `mmsim`)

- **`Mediocre-Maker/mmcad`**: Headless parametric CAD engine, `.3mf` / `.step` / `.stl` / `.glb` export, and automated clearance/assembly & DFM gate.
- **`Mediocre-Maker/mmgadget`** (this repository): Physical hardware prototypes, mechanical CAD assemblies, declarative `gadget.toml` manifests, and slicer-ready 3D-printing bundles under `gadgets/`.
- **`Mediocre-Maker/mmsim`**: Physical simulation and Digital Twin environments that validate mechanism kinematics, physics, and acoustics.
- **`Mediocre-Maker/mmtools`**: Software, AI, and web-only tools (including `voice-clone`).
- **Digital twin linkage**: Keep mechanism part dimensions, parameters, manifests, and CAD mesh outputs directly consumable by `mmsim` (`mmcad` CAD/DFM gate → `mmgadget` assemblies/manifests/meshes → `mmsim` 3D/physics validation → slicer bundle & physical 3D printing).
- **Publishing channels**: Design, simulation, optimization, and physical 3D-printing logs connect to Mediocre Maker YouTube content (with optional public 3D-printable model sharing on MakerWorld).

## 3D-Printing & Hardware Workflow

- Keep parametric CAD design, automated clearance/assembly and DFM verification (via `mmcad`), and `.3mf` / `.step` / `.stl` / `.glb` export reproducible in code and gated with `mmgadget verify`.
- Use `mmgadget pack <name> --out <dir>` to assemble verified slicer bundles (exported meshes, preview PNG, SVG blueprint, `mmsim` telemetry, `bundle-manifest.json`, and `SHA256SUMS.txt`).
- Inspect generated `.3mf` / `.stl` artifacts in **Bambu Studio on Windows** for orientation, supports, and filament/AMS settings before physical printing (optional public model release on MakerWorld).

## `mmgadget` CLI & `gadget.toml` Standard

- **CLI crate (`crates/mmgadget-cli`)**: Pure-Rust `mmgadget` binary under MIT with **zero external crates.io dependencies** (`std`-only TOML subset parser, RFC 8259 JSON parser/serializer, FIPS 180-4 SHA-256, and `std::process::Command` orchestration for `mmcad` and `mmsim`).
- **Declarative manifest (`gadgets/<name>/gadget.toml`)**: Every gadget under `gadgets/` must live in its own directory with a `gadget.toml` declaring `[gadget]` metadata (`id` matching directory name, `status` in `concept | prototype | verified | released`, `docs`, `tags`) and optional `[cad]`, `[sim]` / `[sim.params]`, and `[pack]` sections. Scaffold new gadgets with `mmgadget new <name>`.
- **Shared Agent-First CLI contract**:
  - Subcommands: `list`, `info <name>`, `new <name>`, `schema`, `verify <name>`, `pack <name> --out <dir>`, `version`.
  - `--json` emits exactly one compact JSON object on `stdout`; diagnostics and child `stderr` go strictly to `stderr`.
  - Deterministic exit codes: `0` (pass), `1` (usage, unknown gadget, invalid manifest, missing external binary, I/O/runtime error), `2` (manifest path/integrity failure, CAD/DFM gate failure, or `mmsim` verification failure).
  - Verify before committing: `RUSTFLAGS="-D warnings" cargo test --release` and `cargo tree --format "{p} ({l})"`.

## Working Rules

- **Physical-hardware-only scope**: Keep `mmgadget` strictly focused on physical hardware prototypes, mechanical CAD assemblies, and 3D-printable gadgets. Do not add software-only, AI, or web-only tools here — those live in `Mediocre-Maker/mmtools`.
- **Multi-gadget layout**: Add each gadget as a self-contained directory under `gadgets/<gadget-name>/` with `gadget.toml`, documentation, and CAD/assembly sources (scaffold with `mmgadget new <name>`).
- **Open-source & contribution policy**: Public repository under the MIT License (`LICENSE`); accept bug reports, ideas, and feedback via GitHub Issues only, and do not accept external Pull Requests (`CONTRIBUTING.md`).
- **Clean public repository hygiene**: Never include personal information (real names, personal emails), local absolute paths, machine hostnames, secrets/tokens, or private/internal repository or operational details in code, documentation, or commit metadata.
