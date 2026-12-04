# mmgadget

[한국어 (Korean)](README.ko.md)

A multi-gadget monorepo for Mediocre Maker's physical mechanisms and devices (parametric CAD, automated tolerance/assembly verification, 3D-printing artifacts) alongside interactive web gadgets and experimental tools.
Browser-ready demos are published on [mediocremaker.org](https://mediocremaker.org), while design, simulation, optimization, and physical printing workflows and results are shared on Mediocre Maker YouTube.

## Public Ecosystem & Digital Twin Linkage

- **[`Mediocre-Maker/mmcad`](https://github.com/Mediocre-Maker/mmcad)**: Headless parametric CAD pipeline for `.3mf` / `.step` export and automated clearance, assembly, and DFM gating.
- **`Mediocre-Maker/mmgadget`** (this repository): Physical mechanisms and devices (parametric CAD builds, part manifests, 3D-printing artifacts) and interactive web gadgets organized under `gadgets/`.
- **[`Mediocre-Maker/mmsim`](https://github.com/Mediocre-Maker/mmsim)**: Physical simulation and **Digital Twin** environments where physical mechanisms operate and are validated.
- **End-to-end linkage**: Dimensions, parameters, manifests, and CAD mesh outputs produced for `mmgadget` mechanisms are structured so [`mmsim`](https://github.com/Mediocre-Maker/mmsim) can load them directly for kinematics and physics validation before physical printing.
  ```text
  Parametric CAD & DFM gate (mmcad) → Mechanism assemblies, manifests & meshes (mmgadget) → 3D/physics digital twin validation (mmsim) → Physical 3D printing
  ```
- **Publishing channels**: Interactive browser demos are hosted on [mediocremaker.org](https://mediocremaker.org), and build, simulation, optimization, and physical printing logs are published on Mediocre Maker YouTube.

## Hardware / CAD & 3D-Printing Workflow

- **CAD, Verification & Artifact Export**: Parametric CAD modeling, automated clearance/assembly and DFM checks (via [`mmcad`](https://github.com/Mediocre-Maker/mmcad)), and `.3mf` / `.step` / `.stl` export are kept reproducible in code.
- **Slicing & Physical Printing**: Generated `.3mf` / `.stl` files are inspected in a slicer (e.g., Bambu Studio) to verify orientation, supports, and filament/AMS settings before printing.
- **Public Model Distribution (Optional)**: Finished 3D-printable models may also be shared via platforms such as MakerWorld.

## Repository Structure

```text
mmgadget/
├── LICENSE
├── CONTRIBUTING.md
├── README.md
├── README.ko.md
└── gadgets/
    └── voice-clone/   # Gadget #1: Zero-shot TTS voice cloning from prompt recordings (Rust/Burn + WebGPU/CPU)
        ├── DESIGN.md
        └── ROADMAP.md
```

## Principles

- **Web-First (Local In-Browser Execution)**: Web gadgets prioritize running directly in the browser via WebGPU (with CPU fallback), even when slower than native execution.
- **Two-Tier License Policy**: Browser demos deployed to [mediocremaker.org](https://mediocremaker.org) only include open-license models without commercial or redistribution issues (e.g., Apache 2.0 / MIT). Models with restrictive licenses are used strictly for local experiments and video comparison demos.
- **Parametric CAD, DFM & Digital Twin Reuse**: Physical mechanism gadgets rely on reproducible parametric CAD and automated clearance/assembly/DFM verification (`mmcad`) so dimensions, parameters, manifests, and CAD meshes can be reused directly across both [`mmsim`](https://github.com/Mediocre-Maker/mmsim) simulations and physical 3D printing.

## Contributing

Bug reports, ideas, and feedback are welcome via **GitHub Issues**.
To keep maintenance simple and focused, **external Pull Requests are not accepted**. See [CONTRIBUTING.md](./CONTRIBUTING.md) for details.

## License

Source code and documentation in this repository are licensed under the [MIT License](./LICENSE).
External AI/TTS model weights and third-party assets referenced by web gadgets remain subject to their respective upstream licenses.
