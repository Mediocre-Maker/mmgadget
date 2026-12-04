# mmgadget

Multi-gadget monorepo for Mediocre Maker (`Mediocre-Maker/mmgadget`). Physical mechanisms and devices (parametric CAD assemblies, automated verification, 3D-printing artifacts) and interactive web gadgets are organized per gadget under `gadgets/` (currently Gadget #1: `gadgets/voice-clone/`).

## Public Documentation Policy

- **English primary, supplementary Korean when helpful**: Maintain primary public documentation in English (`README.md`, technical `DESIGN.md`/`ROADMAP.md`, and `CLAUDE.md`), with concise supplementary Korean counterparts where useful (`README.ko.md` linked from `README.md`, and an English-first bilingual `CONTRIBUTING.md`).

## Public Ecosystem Linkage (`mmcad` ↔ `mmgadget` ↔ `mmsim`)

- **`Mediocre-Maker/mmcad`**: Headless parametric CAD engine, `.3mf` / `.step` export, and automated clearance/assembly & DFM gate.
- **`Mediocre-Maker/mmgadget`**: Physical mechanism/device builds (parametric CAD assemblies, manifests, 3D-printing artifacts) and interactive web gadgets under `gadgets/`.
- **`Mediocre-Maker/mmsim`**: Physical simulation and Digital Twin environments that validate mechanism operation.
- **Digital twin linkage**: Keep mechanism part dimensions, parameters, manifests, and CAD mesh outputs directly consumable by `mmsim` (`mmcad` CAD/DFM gate → `mmgadget` assemblies/manifests/meshes → `mmsim` 3D/physics validation → physical 3D printing).
- **Publishing channels**: Interactive browser demos go to `mediocremaker.org`; design, simulation, optimization, and physical printing logs connect to Mediocre Maker YouTube content.

## 3D-Printing & Hardware Workflow

- Keep parametric CAD design, automated clearance/assembly and DFM verification (via `mmcad`), and `.3mf` / `.step` / `.stl` export reproducible in code.
- Inspect generated `.3mf` / `.stl` artifacts in a slicer (e.g., Bambu Studio) for orientation, supports, and filament/AMS settings before physical printing (optional public model release on MakerWorld).

## `mmgadget` CLI & `gadget.toml` Standard

- **CLI crate (`crates/mmgadget-cli`)**: Pure-Rust `mmgadget` binary under MIT with **zero external crates.io dependencies** (`std`-only TOML subset parser, RFC 8259 JSON parser/serializer, FIPS 180-4 SHA-256, and `std::process::Command` orchestration for `mmcad` and `mmsim`).
- **Declarative manifest (`gadgets/<name>/gadget.toml`)**: Every gadget under `gadgets/` must include a `gadget.toml` declaring `[gadget]` metadata (`id` matching directory name, `status` in `concept | prototype | verified | released`, `docs`, `tags`) and optional `[cad]`, `[sim]` / `[sim.params]`, and `[pack]` sections.
- **Shared Agent-First CLI contract**:
  - Subcommands: `list`, `info <name>`, `new <name>`, `schema`, `verify <name>`, `pack <name> --out <dir>`, `version`.
  - `--json` emits exactly one compact JSON object on `stdout`; diagnostics and child `stderr` go strictly to `stderr`.
  - Deterministic exit codes: `0` (pass), `1` (usage, unknown gadget, invalid manifest, missing external binary, I/O/runtime error), `2` (manifest path/integrity failure, CAD/DFM gate failure, or `mmsim` verification failure).
  - Verify before committing: `RUSTFLAGS="-D warnings" cargo test --release` and `cargo tree --format "{p} ({l})"`.

## Working Rules

- **Multi-gadget layout**: Add each gadget as a self-contained directory under `gadgets/<gadget-name>/` with its own design/roadmap docs and code.
- **Web gadget & two-tier license policy**: Target local browser execution via WebGPU (with CPU fallback) first, and strictly enforce the two-tier license split — only permissive open-license models without commercial/redistribution issues (e.g., Apache 2.0 / MIT) may be deployed to `mediocremaker.org`; license-restricted models are strictly for local experiments and video comparison demos.
- **Open-source & contribution policy**: Public repository under the MIT License (`LICENSE`); accept bug reports, ideas, and feedback via GitHub Issues only, and do not accept external Pull Requests (`CONTRIBUTING.md`).
- **Clean public repository hygiene**: Never include personal information (real names, personal emails), local absolute paths, machine hostnames, secrets/tokens, or private/internal repository or operational details in code, documentation, or commit metadata.
