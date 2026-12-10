#!/usr/bin/env bash
set -euo pipefail

# Batch DFM verification across all 20 vendored SO-101 STLs using mmcad inspect.
# Evaluates both Bambu Lab X2D single-nozzle (256x256x260 mm) and dual-nozzle
# support-interface (235.5x256x256 mm) build volumes and prints a compact JSON summary.
#
# Usage:
#   MMCAD_BIN=/path/to/mmcad ./gadgets/so101-lerobot/scripts/verify_stl_dfm.sh
#   ./gadgets/so101-lerobot/scripts/verify_stl_dfm.sh --out /tmp/so101-dfm.json

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GADGET_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
MANIFEST_PATH="${GADGET_DIR}/cad/upstream-manifest.json"
OUT_JSON=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --out)
      OUT_JSON="$2"
      shift 2
      ;;
    --mmcad-bin)
      MMCAD_BIN="$2"
      shift 2
      ;;
    -h|--help)
      echo "Usage: [MMCAD_BIN=<path>] $0 [--mmcad-bin <path>] [--out <summary.json>]" >&2
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

resolve_mmcad() {
  if [[ -n "${MMCAD_BIN:-}" ]]; then
    if [[ -x "${MMCAD_BIN}" ]]; then
      echo "${MMCAD_BIN}"
      return 0
    fi
    echo "Error: MMCAD_BIN='${MMCAD_BIN}' is not executable" >&2
    return 1
  fi
  if command -v mmcad >/dev/null 2>&1; then
    command -v mmcad
    return 0
  fi
  local repo_parent
  repo_parent="$(cd "${GADGET_DIR}/../../.." && pwd)"
  for candidate in \
    "${repo_parent}/mmcad/target/release/mmcad" \
    "${repo_parent}/mmcad/target/debug/mmcad"; do
    if [[ -x "${candidate}" ]]; then
      echo "${candidate}"
      return 0
    fi
  done
  echo "Error: could not locate mmcad binary. Set MMCAD_BIN or add mmcad to PATH." >&2
  return 1
}

MMCAD_EXEC="$(resolve_mmcad)"

python3 - "${MMCAD_EXEC}" "${GADGET_DIR}" "${MANIFEST_PATH}" "${OUT_JSON}" <<'PY'
import json
import pathlib
import subprocess
import sys

mmcad_bin = sys.argv[1]
gadget_dir = pathlib.Path(sys.argv[2])
manifest_path = pathlib.Path(sys.argv[3])
out_json_path = sys.argv[4]

manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
files = manifest["files"]
beds = ["256x256x260", "235.5x256x256"]

summary = {
    "schema_version": "1.0.0",
    "gadget": "so101-lerobot",
    "upstream_commit": manifest["upstream"]["commit"],
    "stl_count": len(files),
    "beds": {},
}

all_watertight = True
all_manifold = True
all_bed_fit = True
all_positive_volume = True

for bed in beds:
    bed_results = []
    strict_pass_count = 0
    watertight_count = 0
    manifold_count = 0
    bed_fit_count = 0
    for entry in files:
        rel = entry["local_path"]
        stl_path = gadget_dir / rel
        cmd = [
            mmcad_bin,
            "inspect",
            str(stl_path),
            "--unit", "mm",
            "--strict",
            "--print-check",
            "--min-wall", "0.8",
            "--max-overhang", "45",
            "--bed", bed,
            "--json",
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode not in (0, 2):
            sys.stderr.write(f"mmcad runtime error on {rel} ({bed}): exit={proc.returncode}\n{proc.stderr}\n")
            sys.exit(1)
        data = json.loads(proc.stdout)
        dfm = data.get("dfm", {})
        wt = bool(data.get("watertight", False))
        mf = bool(data.get("manifold", False))
        pv = bool(data.get("positive_volume", False))
        bf = bool(dfm.get("bed_fit", False))
        strict_pass = bool(proc.returncode == 0 and dfm.get("pass", False))

        all_watertight &= wt
        all_manifold &= mf
        all_bed_fit &= bf
        all_positive_volume &= pv
        if wt:
            watertight_count += 1
        if mf:
            manifold_count += 1
        if bf:
            bed_fit_count += 1
        if strict_pass:
            strict_pass_count += 1

        bed_results.append({
            "file": rel,
            "group": entry["group"],
            "tris": data.get("tris"),
            "size_mm": [round(x, 2) for x in data.get("size_mm", [])],
            "volume_cm3": round(float(data.get("volume_mm3", 0.0)) / 1000.0, 2),
            "watertight": wt,
            "manifold": mf,
            "positive_volume": pv,
            "bed_fit": bf,
            "min_wall_mm": round(float(dfm.get("min_wall_mm", 0.0)), 3),
            "overhang_area_pct": round(float(dfm.get("overhang_area_pct", 0.0)), 1),
            "strict_dfm_pass": strict_pass,
            "error_codes": [e.get("code") for e in dfm.get("errors", [])],
            "warning_codes": [w.get("code") for w in dfm.get("warnings", [])],
        })

    summary["beds"][bed] = {
        "total": len(files),
        "watertight_count": watertight_count,
        "manifold_count": manifold_count,
        "bed_fit_count": bed_fit_count,
        "strict_dfm_pass_count": strict_pass_count,
        "parts": bed_results,
    }

summary["mesh_integrity_ok"] = bool(
    all_watertight and all_manifold and all_bed_fit and all_positive_volume
)

# Also verify Bambu Lab X2D plated 3MF deliverables & previews when present
plates_verifier = gadget_dir / "scripts" / "verify_x2d_plates.py"
plates_dir = gadget_dir / "cad" / "plates"
plated_ok = True
if plates_verifier.is_file() and plates_dir.is_dir():
    vproc = subprocess.run(
        [
            sys.executable,
            str(plates_verifier),
            "--gadget-dir",
            str(gadget_dir),
            "--mmcad-bin",
            mmcad_bin,
            "--json",
        ],
        capture_output=True,
        text=True,
    )
    if vproc.returncode not in (0, 2):
        sys.stderr.write(f"verify_x2d_plates.py runtime error: exit={vproc.returncode}\n{vproc.stderr}\n")
        sys.exit(1)
    vdata = json.loads(vproc.stdout)
    plated_ok = bool(vproc.returncode == 0 and vdata.get("pass", False))
    summary["plated_3mf_ok"] = plated_ok
    summary["plated_3mf"] = {
        "pass": plated_ok,
        "plate_count": vdata.get("plate_count"),
        "total_part_instances": vdata.get("total_part_instances"),
        "violation_count": vdata.get("violation_count"),
        "combined_3mf": vdata.get("combined_3mf"),
        "plates": [
            {
                "filename": p["filename"],
                "pass": p["pass"],
                "part_count": p["part_count"],
                "min_z_mm": p["min_z_mm"],
                "max_z_mm": p["max_z_mm"],
                "span_mm": p["span_mm"],
                "min_inter_part_xy_clearance_mm": p["min_inter_part_xy_clearance_mm"],
                "mmcad_inspect": p["mmcad_inspect"],
            }
            for p in vdata.get("plates", [])
        ],
    }

out_text = json.dumps(summary, indent=2) + "\n"
if out_json_path:
    pathlib.Path(out_json_path).write_text(out_text, encoding="utf-8")
sys.stdout.write(out_text)
sys.exit(0 if (summary["mesh_integrity_ok"] and plated_ok) else 2)
PY
