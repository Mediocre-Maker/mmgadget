#!/usr/bin/env bash
set -euo pipefail

# Build host-neutral static WASM/WebGPU (+ automatic WebGL2 fallback) bundle for
# the SO-101 Digital Twin. Outputs strictly relative-path static files into
# dist/web/ with bundle-manifest.json and SHA256SUMS.txt (zero .stl or .3mf files).

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WEBAPP_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
GADGET_DIR="$(cd "${WEBAPP_DIR}/.." && pwd)"
DIST_DIR="${WEBAPP_DIR}/dist/web"
WEB_ASSETS_MESHES="${WEBAPP_DIR}/web/assets/meshes"
WEB_ASSETS_DATA="${WEBAPP_DIR}/web/assets/data"

echo "[1/6] Converting vendored SO-101 STLs -> compact Y-up meter GLB meshes (preserving bom/*.glb)..."
rm -f "${WEB_ASSETS_MESHES}"/*.glb
rm -rf "${WEB_ASSETS_DATA}"
mkdir -p "${WEB_ASSETS_MESHES}/bom" "${WEB_ASSETS_DATA}"
python3 "${GADGET_DIR}/scripts/stl_to_glb.py" \
  --gadget-dir "${GADGET_DIR}" \
  --out-dir "${WEB_ASSETS_MESHES}"

if ! compgen -G "${WEB_ASSETS_MESHES}/bom/*.glb" >/dev/null; then
  echo "Error: missing non-printed BOM GLB assets in ${WEB_ASSETS_MESHES}/bom/" >&2
  exit 1
fi

cp "${GADGET_DIR}/bom/so101_pro.toml" "${WEB_ASSETS_DATA}/so101_pro.toml"
cp "${GADGET_DIR}/scenarios/power_mismatch.toml" "${WEB_ASSETS_DATA}/power_mismatch.toml"
cp "${GADGET_DIR}/scenarios/brownout.toml" "${WEB_ASSETS_DATA}/brownout.toml"
cp "${GADGET_DIR}/scenarios/servo5_bus.toml" "${WEB_ASSETS_DATA}/servo5_bus.toml"

echo "[2/6] Preparing dist/web/ static shell and assets (in-place, preserving dir inode)..."
mkdir -p "${DIST_DIR}"
find "${DIST_DIR}" -mindepth 1 -maxdepth 1 -exec rm -rf {} +
mkdir -p "${DIST_DIR}/pkg/webgpu" "${DIST_DIR}/pkg/webgl2" \
         "${DIST_DIR}/assets/meshes/bom" "${DIST_DIR}/assets/data"

cp "${WEBAPP_DIR}/web/index.html" "${DIST_DIR}/index.html"
cp "${WEBAPP_DIR}/web/app.js" "${DIST_DIR}/app.js"
cp "${WEBAPP_DIR}/web/styles.css" "${DIST_DIR}/styles.css"
cp "${WEB_ASSETS_MESHES}"/*.glb "${DIST_DIR}/assets/meshes/"
cp "${WEB_ASSETS_MESHES}/bom"/*.glb "${DIST_DIR}/assets/meshes/bom/"
cp "${WEB_ASSETS_DATA}"/*.toml "${DIST_DIR}/assets/data/"

build_backend() {
  local backend="$1"
  local out_dir="${DIST_DIR}/pkg/${backend}"
  echo "[3/6] Building so101-web (${backend}) for wasm32-unknown-unknown (profile: wasm-release)..."
  cargo build \
    --manifest-path "${WEBAPP_DIR}/Cargo.toml" \
    -p so101-web \
    --no-default-features \
    --features "${backend}" \
    --target wasm32-unknown-unknown \
    --profile wasm-release

  local wasm_in="${WEBAPP_DIR}/target/wasm32-unknown-unknown/wasm-release/so101_web.wasm"
  if [[ ! -f "${wasm_in}" ]]; then
    echo "Error: expected compiled WASM at ${wasm_in}" >&2
    exit 1
  fi

  wasm-bindgen \
    --target web \
    --no-typescript \
    --remove-name-section \
    --remove-producers-section \
    --out-dir "${out_dir}" \
    --out-name so101_web \
    "${wasm_in}"

  local wasm_out="${out_dir}/so101_web_bg.wasm"
  if command -v wasm-opt >/dev/null 2>&1; then
    echo "[4/6] Running wasm-opt -Oz on ${backend} WASM..."
    wasm-opt -Oz --converge --low-memory-unused --zero-filled-memory --vacuum \
      -o "${wasm_out}.opt" "${wasm_out}"
    mv "${wasm_out}.opt" "${wasm_out}"
  else
    echo "[4/6] wasm-opt not found in PATH; skipping optional post-link size pass (${backend})."
  fi
}

build_backend webgpu
build_backend webgl2

echo "[5/6] Verifying allowed extensions & generating bundle-manifest.json + SHA256SUMS.txt..."
python3 - "${DIST_DIR}" <<'PY'
import hashlib
import json
import pathlib
import sys

dist_dir = pathlib.Path(sys.argv[1]).resolve()
ALLOWED_EXTS = {
    ".html", ".js", ".mjs", ".css", ".json", ".wasm",
    ".glb", ".gltf", ".bin", ".toml", ".wgsl", ".ttf",
    ".woff2", ".png", ".svg",
}
FORBIDDEN_EXTS = {".stl", ".3mf"}

files = sorted(p for p in dist_dir.rglob("*") if p.is_file())
manifest_entries = []
total_bytes = 0

for p in files:
    rel = p.relative_to(dist_dir).as_posix()
    ext = p.suffix.lower()
    if ext in FORBIDDEN_EXTS:
        sys.stderr.write(f"FORBIDDEN extension in dist/web: {rel}\n")
        sys.exit(1)
    if ext not in ALLOWED_EXTS:
        sys.stderr.write(f"DISALLOWED extension in dist/web: {rel} ({ext})\n")
        sys.exit(1)
    data = p.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    total_bytes += len(data)
    manifest_entries.append({
        "path": rel,
        "bytes": len(data),
        "sha256": digest,
    })

bundle_manifest = {
    "schema_version": "1.0.0",
    "gadget": "so101-lerobot",
    "engine": "bevy-0.20.1-wasm-webgpu-webgl2",
    "entry": "index.html",
    "backends": ["webgpu", "webgl2"],
    "file_count": len(manifest_entries),
    "total_bytes": total_bytes,
    "files": manifest_entries,
}
bm_path = dist_dir / "bundle-manifest.json"
bm_bytes = (json.dumps(bundle_manifest, indent=2) + "\n").encode("utf-8")
bm_path.write_bytes(bm_bytes)
bm_digest = hashlib.sha256(bm_bytes).hexdigest()

sums = [(e["path"], e["sha256"]) for e in manifest_entries]
sums.append(("bundle-manifest.json", bm_digest))
sums.sort(key=lambda x: x[0])

sums_text = "".join(f"{digest}  {rel}\n" for rel, digest in sums)
(dist_dir / "SHA256SUMS.txt").write_text(sums_text, encoding="utf-8")

wasm_sizes = {
    e["path"]: round(e["bytes"] / 1e6, 2)
    for e in manifest_entries
    if e["path"].endswith(".wasm")
}
glb_entries = [e for e in manifest_entries if e["path"].endswith(".glb")]
bom_glb_bytes = sum(e["bytes"] for e in glb_entries if e["path"].startswith("assets/meshes/bom/"))
all_glb_bytes = sum(e["bytes"] for e in glb_entries)
print(
    f"Verified {len(manifest_entries) + 1} bundle files (0 forbidden .stl/.3mf). "
    f"GLBs: {len(glb_entries)} files ({all_glb_bytes / 1e6:.2f} MB total, BOM {bom_glb_bytes / 1e6:.2f} MB) | "
    f"WASM sizes (MB): {wasm_sizes} | Total: {(total_bytes + len(bm_bytes)) / 1e6:.2f} MB"
)
PY

echo "[6/6] Verifying SHA256SUMS.txt integrity..."
(cd "${DIST_DIR}" && sha256sum -c SHA256SUMS.txt >/dev/null)
echo "Build complete -> ${DIST_DIR}"
