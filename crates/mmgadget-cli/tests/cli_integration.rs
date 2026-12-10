//! End-to-end CLI integration tests for `mmgadget`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use mmgadget_cli::json::{JsonValue, parse_json};
use mmgadget_cli::sha256::sha256_file;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("mmgadget-test-{prefix}-{pid}-{id}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn mmgadget_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mmgadget"))
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

fn run_cmd(args: &[&str], env_overrides: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(mmgadget_bin());
    cmd.args(args);
    for (k, v) in env_overrides {
        cmd.env(k, v);
    }
    cmd.output().expect("execute mmgadget binary")
}

fn parse_stdout_json(out: &Output) -> JsonValue {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let trimmed = stdout.trim();
    assert!(
        !trimmed.is_empty(),
        "expected JSON on stdout, got empty stdout (stderr: {})",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        trimmed.lines().count(),
        1,
        "expected exactly one compact JSON line on stdout, got:\n{stdout}"
    );
    parse_json(trimmed).unwrap_or_else(|e| panic!("invalid JSON on stdout: {e}\n{stdout}"))
}

#[cfg(unix)]
fn write_executable_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    fs::write(&path, body).expect("write mock script");
    let mut perms = fs::metadata(&path).expect("stat script").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).expect("chmod +x script");
    path
}

#[cfg(unix)]
fn install_mock_tools(dir: &Path, cad_mode: &str, sim_mode: &str) -> (PathBuf, PathBuf, PathBuf) {
    let log_dir = dir.join("logs");
    fs::create_dir_all(&log_dir).expect("create logs dir");

    let mmcad_script = format!(
        r#"#!/bin/sh
echo "mock mmcad stderr log" >&2
printf '%s\n' "$@" > "{log}/mmcad_args.txt"
sub="$1"
shift
if [ "$sub" = "check" ] || [ "$sub" = "inspect" ]; then
  case "{cad_mode}" in
    pass)
      printf '{{"ok":true,"exit_code":0,"tool":"mmcad","bbox_mm":{{"size":[40.0,30.0,15.0]}},"print_check":{{"pass":true,"min_wall_mm":2.0}}}}\n'
      exit 0
      ;;
    gate_fail)
      printf '{{"ok":false,"exit_code":2,"tool":"mmcad","error":"min wall below threshold","print_check":{{"pass":false,"min_wall_mm":0.3}}}}\n'
      exit 2
      ;;
    dfm_fail)
      printf '{{"ok":true,"exit_code":0,"tool":"mmcad","dfm":{{"pass":false,"min_wall_mm":0.2}}}}\n'
      exit 0
      ;;
    soft_fail)
      printf '{{"ok":true,"exit_code":0,"tool":"mmcad","pass":false,"error":"soft gate failure"}}\n'
      exit 0
      ;;
    bad_json)
      printf 'not-valid-json\n'
      exit 0
      ;;
    runtime_err)
      printf '{{"ok":false,"exit_code":1,"error":"parse failure"}}\n'
      exit 1
      ;;
  esac
elif [ "$sub" = "eval" ]; then
  out_file=""
  render_file=""
  draw_file=""
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --out|-o) out_file="$2"; shift 2 ;;
      --render) render_file="$2"; shift 2 ;;
      --draw) draw_file="$2"; shift 2 ;;
      *) shift ;;
    esac
  done
  if [ -n "$out_file" ]; then printf 'MOCK_CAD_EXPORT:%s\n' "$out_file" > "$out_file"; fi
  if [ -n "$render_file" ]; then printf 'MOCK_PNG_BYTES\n' > "$render_file"; fi
  if [ -n "$draw_file" ]; then printf '<svg>mock</svg>\n' > "$draw_file"; fi
  printf '{{"ok":true,"exit_code":0,"tool":"mmcad"}}\n'
  exit 0
fi
exit 1
"#,
        log = log_dir.display(),
        cad_mode = cad_mode
    );

    let mmsim_script = format!(
        r#"#!/bin/sh
echo "mock mmsim stderr log" >&2
printf '%s\n' "$@" > "{log}/mmsim_args.txt"
sub="$1"
shift
if [ "$sub" = "schema" ]; then
  printf '{{"ok":true,"exit_code":0,"tool":"mmsim","simulation":{{"id":"rubber-band","capabilities":["headless","audio"]}}}}\n'
  exit 0
elif [ "$sub" = "verify" ]; then
  has_stdin=0
  for a in "$@"; do
    if [ "$a" = "-" ]; then has_stdin=1; fi
  done
  if [ "$has_stdin" = "1" ]; then
    cat > "{log}/mmsim_stdin.json"
  fi
  case "{sim_mode}" in
    pass)
      printf '{{"ok":true,"exit_code":0,"tool":"mmsim","pass":true,"rms":0.12}}\n'
      exit 0
      ;;
    fail)
      printf '{{"ok":false,"exit_code":2,"tool":"mmsim","pass":false,"error":"energy conservation invariant violated"}}\n'
      exit 2
      ;;
  esac
elif [ "$sub" = "run" ]; then
  out_json=""
  out_wav=""
  has_stdin=0
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --out-json) out_json="$2"; shift 2 ;;
      --out-wav) out_wav="$2"; shift 2 ;;
      -) has_stdin=1; shift ;;
      *) shift ;;
    esac
  done
  if [ "$has_stdin" = "1" ]; then
    cat > "{log}/mmsim_run_stdin.json"
  fi
  if [ -n "$out_json" ]; then printf '{{"ok":true,"target":"rubber-band","peak":0.42}}\n' > "$out_json"; fi
  if [ -n "$out_wav" ]; then printf 'RIFFMOCKWAV' > "$out_wav"; fi
  printf '{{"ok":true,"exit_code":0,"tool":"mmsim"}}\n'
  exit 0
fi
exit 1
"#,
        log = log_dir.display(),
        sim_mode = sim_mode
    );

    let mmcad_path = write_executable_script(dir, "mmcad", &mmcad_script);
    let mmsim_path = write_executable_script(dir, "mmsim", &mmsim_script);
    (mmcad_path, mmsim_path, log_dir)
}

#[test]
fn version_and_schema_json_match_contract() {
    let ver_out = run_cmd(&["version", "--json"], &[]);
    assert_eq!(ver_out.status.code(), Some(0));
    let ver = parse_stdout_json(&ver_out);
    assert_eq!(ver.get("ok").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(ver.get("exit_code").and_then(JsonValue::as_i64), Some(0));
    assert_eq!(ver.get("tool").and_then(JsonValue::as_str), Some("mmgadget"));
    assert_eq!(ver.get("license").and_then(JsonValue::as_str), Some("MIT"));

    let schema_out = run_cmd(&["schema", "--json"], &[]);
    assert_eq!(schema_out.status.code(), Some(0));
    let schema = parse_stdout_json(&schema_out);
    assert_eq!(schema.get("ok").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(schema.get("schema_version").and_then(JsonValue::as_str), Some("1.0.0"));
    assert!(schema.get("exit_codes").and_then(JsonValue::as_object).is_some());
    assert!(schema.get("global_flags").and_then(JsonValue::as_array).is_some());

    let commands = schema
        .get("commands")
        .and_then(JsonValue::as_array)
        .expect("commands array");
    let names: Vec<&str> = commands
        .iter()
        .filter_map(|c| c.get("name").and_then(JsonValue::as_str))
        .collect();
    assert_eq!(
        names,
        vec!["list", "info", "new", "schema", "verify", "pack", "version"]
    );

    let sections = schema
        .get("manifest_schema")
        .and_then(|m| m.get("sections"))
        .and_then(JsonValue::as_object)
        .expect("manifest sections");
    assert!(sections.iter().any(|(k, _)| k == "gadget"));
    assert!(sections.iter().any(|(k, _)| k == "cad"));
    assert!(sections.iter().any(|(k, _)| k == "sim"));
    assert!(sections.iter().any(|(k, _)| k == "pack"));
}

#[test]
fn real_repo_list_skips_readme_and_lists_valid_gadgets() {
    let root = repo_root();
    let root_str = root.to_str().unwrap();
    assert!(
        root.join("gadgets/README.md").is_file(),
        "expected gadgets/README.md in repository"
    );

    let list_out = run_cmd(&["--root", root_str, "list", "--json"], &[]);
    assert_eq!(list_out.status.code(), Some(0));
    let list_json = parse_stdout_json(&list_out);
    assert_eq!(list_json.get("ok").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(list_json.get("exit_code").and_then(JsonValue::as_i64), Some(0));
    let gadgets = list_json
        .get("gadgets")
        .and_then(JsonValue::as_array)
        .expect("gadgets array");
    assert_eq!(
        list_json.get("count").and_then(JsonValue::as_i64),
        Some(gadgets.len() as i64)
    );
    assert!(
        gadgets
            .iter()
            .all(|g| g.get("id").and_then(JsonValue::as_str) != Some("README.md")),
        "gadgets/README.md must not appear as a gadget entry"
    );
    let so101 = gadgets
        .iter()
        .find(|g| g.get("id").and_then(JsonValue::as_str) == Some("so101-lerobot"))
        .expect("expected so101-lerobot in repository gadgets list");
    assert_eq!(
        so101.get("manifest_present").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        so101.get("manifest_valid").and_then(JsonValue::as_bool),
        Some(true)
    );

    let human_out = run_cmd(&["--root", root_str, "list"], &[]);
    assert_eq!(human_out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&human_out.stdout).contains("so101-lerobot"),
        "expected so101-lerobot in human-readable list output"
    );
}

#[test]
fn concept_fixture_list_info_verify_and_pack_skip_non_gadget_files() {
    let tmp = TempDir::new("concept-fixture");
    let root = tmp.path().join("repo");
    let gadget_dir = root.join("gadgets/hinge-concept");
    fs::create_dir_all(&gadget_dir).unwrap();
    fs::create_dir_all(root.join("gadgets/.hidden-dir")).unwrap();

    // Non-gadget files and dot-directories in gadgets/ must be cleanly skipped by `list`.
    fs::write(root.join("gadgets/README.md"), "# Gadgets\n").unwrap();
    fs::write(root.join("gadgets/.hidden-dir/gadget.toml"), "").unwrap();

    fs::write(gadget_dir.join("DESIGN.md"), "# Hinge Concept Design\n").unwrap();
    fs::write(gadget_dir.join("ROADMAP.md"), "# Hinge Concept Roadmap\n").unwrap();
    fs::write(
        gadget_dir.join("gadget.toml"),
        r#"[gadget]
id = "hinge-concept"
name = "Hinge Concept"
version = "0.1.0"
summary = "Print-in-place living hinge concept"
status = "concept"
license = "MIT"
tags = ["mechanism", "3d-print"]
docs = ["DESIGN.md", "ROADMAP.md"]

[pack]
include = ["DESIGN.md", "ROADMAP.md"]
checksums = true
"#,
    )
    .unwrap();

    let root_str = root.to_str().unwrap();

    let list_out = run_cmd(&["--root", root_str, "list", "--json"], &[]);
    assert_eq!(list_out.status.code(), Some(0));
    let list_json = parse_stdout_json(&list_out);
    assert_eq!(list_json.get("ok").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(list_json.get("count").and_then(JsonValue::as_i64), Some(1));
    let gadgets = list_json
        .get("gadgets")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(gadgets.len(), 1);
    let hc = &gadgets[0];
    assert_eq!(hc.get("id").and_then(JsonValue::as_str), Some("hinge-concept"));
    assert_eq!(hc.get("status").and_then(JsonValue::as_str), Some("concept"));
    assert_eq!(hc.get("manifest_present").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(hc.get("manifest_valid").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(hc.get("has_cad").and_then(JsonValue::as_bool), Some(false));
    assert_eq!(hc.get("has_sim").and_then(JsonValue::as_bool), Some(false));

    let info_out = run_cmd(&["--root", root_str, "info", "hinge-concept", "--json"], &[]);
    assert_eq!(info_out.status.code(), Some(0));
    let info_json = parse_stdout_json(&info_out);
    assert_eq!(
        info_json
            .get("integrity")
            .and_then(|i| i.get("pass"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );

    let verify_out = run_cmd(&["--root", root_str, "verify", "hinge-concept", "--json"], &[]);
    assert_eq!(verify_out.status.code(), Some(0));
    let verify_json = parse_stdout_json(&verify_out);
    assert_eq!(verify_json.get("pass").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(
        verify_json
            .get("stages")
            .and_then(|s| s.get("manifest"))
            .and_then(|m| m.get("pass"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        verify_json
            .get("stages")
            .and_then(|s| s.get("cad"))
            .and_then(|c| c.get("status"))
            .and_then(JsonValue::as_str),
        Some("skipped")
    );
    assert_eq!(
        verify_json
            .get("stages")
            .and_then(|s| s.get("sim"))
            .and_then(|s| s.get("status"))
            .and_then(JsonValue::as_str),
        Some("skipped")
    );

    let out_dir = tmp.path().join("dist");
    let pack_out = run_cmd(
        &[
            "--root",
            root_str,
            "pack",
            "hinge-concept",
            "--out",
            out_dir.to_str().unwrap(),
            "--json",
        ],
        &[],
    );
    assert_eq!(pack_out.status.code(), Some(0));
    let pack_json = parse_stdout_json(&pack_out);
    assert_eq!(pack_json.get("packed").and_then(JsonValue::as_bool), Some(true));
    assert!(out_dir.join("gadget.toml").is_file());
    assert!(out_dir.join("DESIGN.md").is_file());
    assert!(out_dir.join("ROADMAP.md").is_file());
    assert!(out_dir.join("bundle-manifest.json").is_file());
    assert!(out_dir.join("SHA256SUMS.txt").is_file());

    verify_sha256sums_file(&out_dir);
}

#[test]
fn new_scaffolding_guards_and_options() {
    let tmp = TempDir::new("new");
    let root_str = tmp.path().to_str().unwrap();

    // Invalid kebab-case rejected (exit 1)
    let bad_out = run_cmd(&["--root", root_str, "new", "Bad_Name", "--json"], &[]);
    assert_eq!(bad_out.status.code(), Some(1));
    let bad_json = parse_stdout_json(&bad_out);
    assert_eq!(bad_json.get("ok").and_then(JsonValue::as_bool), Some(false));
    assert_eq!(bad_json.get("exit_code").and_then(JsonValue::as_i64), Some(1));

    // Create with CAD + Sim + quoted summary
    let create_out = run_cmd(
        &[
            "--root",
            root_str,
            "new",
            "snap-latch",
            "--summary",
            "Compliant \"snap\" latch",
            "--sim",
            "rubber-band",
            "--json",
        ],
        &[],
    );
    assert_eq!(create_out.status.code(), Some(0));
    let created = parse_stdout_json(&create_out);
    assert_eq!(created.get("has_cad").and_then(JsonValue::as_bool), Some(true));
    assert!(tmp.path().join("gadgets/snap-latch/gadget.toml").is_file());
    assert!(tmp.path().join("gadgets/snap-latch/README.md").is_file());
    assert!(tmp.path().join("gadgets/snap-latch/cad/part.forma").is_file());

    // Duplicate refused without --force (exit 1)
    let dup_out = run_cmd(&["--root", root_str, "new", "snap-latch", "--json"], &[]);
    assert_eq!(dup_out.status.code(), Some(1));
    let dup_json = parse_stdout_json(&dup_out);
    assert_eq!(
        dup_json.get("error_code").and_then(JsonValue::as_str),
        Some("already_exists")
    );

    // Overwrite succeeds with --force and --no-cad
    let force_out = run_cmd(
        &[
            "--root",
            root_str,
            "new",
            "snap-latch",
            "--no-cad",
            "--force",
            "--json",
        ],
        &[],
    );
    assert_eq!(force_out.status.code(), Some(0));
    let info_out = run_cmd(&["--root", root_str, "info", "snap-latch", "--json"], &[]);
    assert_eq!(info_out.status.code(), Some(0));
    let info_json = parse_stdout_json(&info_out);
    assert!(info_json.get("cad").is_some_and(|v| matches!(v, JsonValue::Null)));
}

#[cfg(unix)]
#[test]
fn verify_and_pack_end_to_end_with_pipe_cad_geometry() {
    let tmp = TempDir::new("e2e");
    let root = tmp.path().join("repo");
    let tools = tmp.path().join("tools");
    fs::create_dir_all(root.join("gadgets/elastic-ring/cad")).unwrap();
    fs::create_dir_all(&tools).unwrap();

    fs::write(root.join("gadgets/elastic-ring/README.md"), "# Elastic Ring\n").unwrap();
    fs::write(
        root.join("gadgets/elastic-ring/cad/part.forma"),
        "units(mm)\nring = cylinder(r=12, h=4)\n",
    )
    .unwrap();
    fs::write(
        root.join("gadgets/elastic-ring/gadget.toml"),
        r#"[gadget]
id = "elastic-ring"
name = "Elastic Ring"
version = "0.1.0"
summary = "Printable elastic test ring"
status = "prototype"
license = "MIT"
tags = ["cad", "audio"]
docs = ["README.md"]

[cad]
source = "cad/part.forma"
dialect = "pipe"
unit = "mm"
scene = false
strict = true
print_check = true
min_wall_mm = 0.8
max_overhang_deg = 45
bed_mm = "256x256x256"
exports = ["3mf", "stl", "step", "glb"]
render_png = "cad/preview.png"
draw_svg = "cad/blueprint.svg"

[sim]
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
"#,
    )
    .unwrap();

    let (mmcad_bin, mmsim_bin, logs) = install_mock_tools(&tools, "pass", "pass");
    let root_str = root.to_str().unwrap();

    let verify_out = run_cmd(
        &[
            "--root",
            root_str,
            "--mmcad-bin",
            mmcad_bin.to_str().unwrap(),
            "--mmsim-bin",
            mmsim_bin.to_str().unwrap(),
            "verify",
            "elastic-ring",
            "--json",
        ],
        &[],
    );
    assert_eq!(verify_out.status.code(), Some(0));
    let stderr_str = String::from_utf8_lossy(&verify_out.stderr);
    assert!(stderr_str.contains("mock mmcad stderr log"));
    assert!(stderr_str.contains("mock mmsim stderr log"));

    let vj = parse_stdout_json(&verify_out);
    assert_eq!(vj.get("pass").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(
        vj.get("stages")
            .and_then(|s| s.get("sim"))
            .and_then(|s| s.get("cad_geometry_piped"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );

    // Check piped stdin + flags forwarded to mmsim
    let mmsim_args = fs::read_to_string(logs.join("mmsim_args.txt")).unwrap();
    assert!(mmsim_args.contains("--params-json\n-\n"));
    assert!(mmsim_args.contains("preset=thin_stationery"));
    assert!(mmsim_args.contains("scenario=pluck"));
    assert!(mmsim_args.contains("damping=0.015"));

    let piped_json = fs::read_to_string(logs.join("mmsim_stdin.json")).unwrap();
    let parsed_pipe = parse_json(piped_json.trim()).unwrap();
    assert_eq!(parsed_pipe.get("tool").and_then(JsonValue::as_str), Some("mmcad"));

    // Pack end-to-end using env overrides MMCAD_BIN / MMSIM_BIN
    let bundle_dir = tmp.path().join("bundle");
    let pack_out = run_cmd(
        &[
            "--root",
            root_str,
            "pack",
            "elastic-ring",
            "--out",
            bundle_dir.to_str().unwrap(),
            "--json",
        ],
        &[
            ("MMCAD_BIN", mmcad_bin.to_str().unwrap()),
            ("MMSIM_BIN", mmsim_bin.to_str().unwrap()),
        ],
    );
    assert_eq!(pack_out.status.code(), Some(0));
    let pj = parse_stdout_json(&pack_out);
    assert_eq!(pj.get("packed").and_then(JsonValue::as_bool), Some(true));

    for expected in [
        "gadget.toml",
        "README.md",
        "cad/part.3mf",
        "cad/part.stl",
        "cad/part.step",
        "cad/part.glb",
        "cad/preview.png",
        "cad/blueprint.svg",
        "sim/telemetry.json",
        "sim/rubber-band.wav",
        "bundle-manifest.json",
        "SHA256SUMS.txt",
    ] {
        assert!(
            bundle_dir.join(expected).is_file(),
            "missing packed artifact '{expected}'"
        );
    }

    verify_sha256sums_file(&bundle_dir);
}

#[cfg(unix)]
#[test]
fn verify_mesh_source_invokes_inspect_and_handles_gate_failures() {
    let tmp = TempDir::new("mesh-and-gates");
    let root = tmp.path().join("repo");
    let tools = tmp.path().join("tools");
    fs::create_dir_all(root.join("gadgets/mesh-part/cad")).unwrap();
    fs::create_dir_all(&tools).unwrap();

    fs::write(root.join("gadgets/mesh-part/cad/model.3mf"), "dummy-3mf").unwrap();
    fs::write(
        root.join("gadgets/mesh-part/gadget.toml"),
        r#"[gadget]
id = "mesh-part"
name = "Mesh Part"
version = "0.1.0"
summary = "Imported mesh verification"
status = "prototype"
license = "MIT"
docs = []

[cad]
source = "cad/model.3mf"
unit = "mm"
strict = true
print_check = true

[sim]
target = "rubber-band"
"#,
    )
    .unwrap();

    // 1. Mesh source inspect pass
    let (mmcad_pass, mmsim_pass, logs) = install_mock_tools(&tools, "pass", "pass");
    let ok_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_pass.to_str().unwrap(),
            "--mmsim-bin",
            mmsim_pass.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--json",
        ],
        &[],
    );
    assert_eq!(ok_out.status.code(), Some(0));
    let mmcad_args = fs::read_to_string(logs.join("mmcad_args.txt")).unwrap();
    assert!(mmcad_args.starts_with("inspect\n"));
    assert!(mmcad_args.contains("--print-check\n"));
    assert!(!mmcad_args.contains("--dialect"));

    // 2. CAD/DFM failure exit 2 + pack aborted without creating --out
    fs::create_dir_all(tools.join("fail")).unwrap();
    let (mmcad_fail, mmsim_ok2, _) = install_mock_tools(&tools.join("fail"), "gate_fail", "pass");
    let gate_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_fail.to_str().unwrap(),
            "--mmsim-bin",
            mmsim_ok2.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--json",
        ],
        &[],
    );
    assert_eq!(gate_out.status.code(), Some(2));
    let gj = parse_stdout_json(&gate_out);
    assert_eq!(gj.get("pass").and_then(JsonValue::as_bool), Some(false));

    let aborted_bundle = tmp.path().join("aborted-bundle");
    let pack_abort = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_fail.to_str().unwrap(),
            "--mmsim-bin",
            mmsim_ok2.to_str().unwrap(),
            "pack",
            "mesh-part",
            "--out",
            aborted_bundle.to_str().unwrap(),
            "--json",
        ],
        &[],
    );
    assert_eq!(pack_abort.status.code(), Some(2));
    assert!(!aborted_bundle.exists(), "failed verify must not create bundle");

    // 3. mmsim physics failure exit 2
    fs::create_dir_all(tools.join("simfail")).unwrap();
    let (mmcad_ok3, mmsim_fail, _) = install_mock_tools(&tools.join("simfail"), "pass", "fail");
    let sim_fail_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_ok3.to_str().unwrap(),
            "--mmsim-bin",
            mmsim_fail.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--json",
        ],
        &[],
    );
    assert_eq!(sim_fail_out.status.code(), Some(2));
    let sfj = parse_stdout_json(&sim_fail_out);
    assert_eq!(
        sfj.get("stages")
            .and_then(|s| s.get("cad"))
            .and_then(|c| c.get("pass"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        sfj.get("stages")
            .and_then(|s| s.get("sim"))
            .and_then(|s| s.get("pass"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    // 4. --skip-cad + --skip-sim passes manifest only
    let skip_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--skip-cad",
            "--skip-sim",
            "--json",
        ],
        &[("PATH", ""), ("MMCAD_BIN", ""), ("MMSIM_BIN", "")],
    );
    assert_eq!(skip_out.status.code(), Some(0));

    // 5. Missing tool binary returns exit 1
    let missing_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--json",
        ],
        &[("PATH", ""), ("MMCAD_BIN", ""), ("MMSIM_BIN", "")],
    );
    assert_eq!(missing_out.status.code(), Some(1));
    let mj = parse_stdout_json(&missing_out);
    assert_eq!(mj.get("error_code").and_then(JsonValue::as_str), Some("missing_tool"));

    // 6. Unparseable tool JSON -> exit 1; soft_fail (`pass: false` with exit 0) -> exit 2
    fs::create_dir_all(tools.join("badjson")).unwrap();
    let (mmcad_bad, _, _) = install_mock_tools(&tools.join("badjson"), "bad_json", "pass");
    let badjson_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_bad.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--skip-sim",
            "--json",
        ],
        &[],
    );
    assert_eq!(badjson_out.status.code(), Some(1));

    fs::create_dir_all(tools.join("dfmfail")).unwrap();
    let (mmcad_dfm_fail, _, _) = install_mock_tools(&tools.join("dfmfail"), "dfm_fail", "pass");
    let dfmfail_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_dfm_fail.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--skip-sim",
            "--json",
        ],
        &[],
    );
    assert_eq!(dfmfail_out.status.code(), Some(2));

    fs::create_dir_all(tools.join("softfail")).unwrap();
    let (mmcad_soft, _, _) = install_mock_tools(&tools.join("softfail"), "soft_fail", "pass");
    let softfail_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_soft.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--skip-sim",
            "--json",
        ],
        &[],
    );
    assert_eq!(softfail_out.status.code(), Some(2));

    // 7. Tool runtime exit 1 -> exit 1
    fs::create_dir_all(tools.join("runtimeerr")).unwrap();
    let (mmcad_rt, _, _) = install_mock_tools(&tools.join("runtimeerr"), "runtime_err", "pass");
    let rt_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "--mmcad-bin",
            mmcad_rt.to_str().unwrap(),
            "verify",
            "mesh-part",
            "--skip-sim",
            "--json",
        ],
        &[],
    );
    assert_eq!(rt_out.status.code(), Some(1));
    let rt_json = parse_stdout_json(&rt_out);
    assert_eq!(
        rt_json.get("error_code").and_then(JsonValue::as_str),
        Some("tool_runtime_error")
    );
}

#[cfg(unix)]
#[test]
fn sibling_build_discovery_and_bool_visuals_without_checksums() {
    let tmp = TempDir::new("sibling-and-bool");
    let parent = tmp.path().join("workspace");
    let root = parent.join("mmgadget");
    let mmcad_target_rel = parent.join("mmcad/target/release");
    fs::create_dir_all(root.join("gadgets/bool-part/cad")).unwrap();
    fs::create_dir_all(&mmcad_target_rel).unwrap();

    fs::write(root.join("gadgets/bool-part/cad/part.forma"), "units(mm)\nb = box(10,10,10)\n").unwrap();
    fs::write(
        root.join("gadgets/bool-part/gadget.toml"),
        r#"[gadget]
id = "bool-part"
name = "Bool Part"
version = "0.1.0"
summary = "Tests bool render/draw and sibling discovery"
status = "prototype"
license = "MIT"
docs = []

[cad]
source = "cad/part.forma"
exports = []
render_png = true
draw_svg = true

[pack]
checksums = false
"#,
    )
    .unwrap();

    let (_, _, _) = install_mock_tools(&mmcad_target_rel, "pass", "pass");
    let bundle_dir = tmp.path().join("bool-bundle");

    // Note: global flags placed AFTER subcommand and empty PATH to verify sibling discovery
    let pack_out = run_cmd(
        &[
            "pack",
            "bool-part",
            "--out",
            bundle_dir.to_str().unwrap(),
            "--root",
            root.to_str().unwrap(),
            "--json",
        ],
        &[("PATH", ""), ("MMCAD_BIN", ""), ("MMSIM_BIN", "")],
    );
    assert_eq!(pack_out.status.code(), Some(0));
    let pj = parse_stdout_json(&pack_out);
    assert_eq!(pj.get("packed").and_then(JsonValue::as_bool), Some(true));
    assert!(bundle_dir.join("cad/preview.png").is_file());
    assert!(bundle_dir.join("cad/blueprint.svg").is_file());
    assert!(bundle_dir.join("bundle-manifest.json").is_file());
    assert!(!bundle_dir.join("SHA256SUMS.txt").exists());
}

#[test]
fn verify_and_pack_reject_unsafe_paths_and_bad_manifests() {
    let tmp = TempDir::new("safety");
    let root = tmp.path().join("repo");
    fs::create_dir_all(root.join("gadgets/unsafe-one")).unwrap();
    fs::write(
        root.join("gadgets/unsafe-one/gadget.toml"),
        r#"[gadget]
id = "unsafe-one"
name = "Unsafe"
version = "0.1.0"
summary = "Traversal test"
status = "concept"
license = "MIT"
docs = ["../outside.md"]
"#,
    )
    .unwrap();

    let v_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "verify",
            "unsafe-one",
            "--json",
        ],
        &[],
    );
    assert_eq!(v_out.status.code(), Some(2));
    let vj = parse_stdout_json(&v_out);
    assert_eq!(
        vj.get("stages")
            .and_then(|s| s.get("manifest"))
            .and_then(|m| m.get("pass"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    // --skip-verify on pack still blocks manifest path traversal (exit 2)
    let p_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "pack",
            "unsafe-one",
            "--skip-verify",
            "--out",
            tmp.path().join("dist").to_str().unwrap(),
            "--json",
        ],
        &[],
    );
    assert_eq!(p_out.status.code(), Some(2));
    assert!(!tmp.path().join("dist").exists());

    // Unsafe --out pointing at workspace root -> exit 1
    fs::create_dir_all(root.join("gadgets/safe-one")).unwrap();
    fs::write(
        root.join("gadgets/safe-one/gadget.toml"),
        r#"[gadget]
id = "safe-one"
name = "Safe One"
version = "0.1.0"
summary = "Safe"
status = "concept"
license = "MIT"
docs = []
"#,
    )
    .unwrap();
    let bad_out = run_cmd(
        &[
            "--root",
            root.to_str().unwrap(),
            "pack",
            "safe-one",
            "--out",
            root.to_str().unwrap(),
            "--json",
        ],
        &[],
    );
    assert_eq!(bad_out.status.code(), Some(1));
    let bj = parse_stdout_json(&bad_out);
    assert_eq!(bj.get("error_code").and_then(JsonValue::as_str), Some("unsafe_path"));

    // Unknown gadget & invalid TOML -> exit 1
    let unk_out = run_cmd(
        &["--root", root.to_str().unwrap(), "info", "does-not-exist", "--json"],
        &[],
    );
    assert_eq!(unk_out.status.code(), Some(1));
    let uj = parse_stdout_json(&unk_out);
    assert_eq!(uj.get("error_code").and_then(JsonValue::as_str), Some("unknown_gadget"));

    fs::create_dir_all(root.join("gadgets/broken-toml")).unwrap();
    fs::write(root.join("gadgets/broken-toml/gadget.toml"), "[gadget\nid = 123\n").unwrap();
    let inv_out = run_cmd(
        &["--root", root.to_str().unwrap(), "info", "broken-toml", "--json"],
        &[],
    );
    assert_eq!(inv_out.status.code(), Some(1));
    let ij = parse_stdout_json(&inv_out);
    assert_eq!(ij.get("error_code").and_then(JsonValue::as_str), Some("invalid_manifest"));
}

#[cfg(unix)]
#[test]
fn verify_and_pack_plates_previews_and_zip_archive() {
    use mmgadget_cli::zip_writer::{validate_3mf_opc_archive, write_deterministic_zip};

    let tmp = TempDir::new("plates-and-zip");
    let root = tmp.path().join("repo");
    let tools = tmp.path().join("tools");
    let gadget_dir = root.join("gadgets/plated-kit");
    let src_dir = tmp.path().join("zip-src");
    fs::create_dir_all(gadget_dir.join("cad/plates/previews")).unwrap();
    fs::create_dir_all(&tools).unwrap();
    fs::create_dir_all(&src_dir).unwrap();

    fs::write(gadget_dir.join("README.md"), "# Plated Kit\n").unwrap();
    fs::write(gadget_dir.join("cad/part.stl"), "solid mock\nendsolid mock\n").unwrap();

    // Build a minimal valid 3MF OPC/ZIP archive using our pure-Rust writer
    fs::write(src_dir.join("ct.xml"), "<Types/>").unwrap();
    fs::write(src_dir.join("rels.xml"), "<Relationships/>").unwrap();
    fs::write(src_dir.join("model.xml"), "<model unit=\"millimeter\"/>").unwrap();
    fs::write(src_dir.join("settings.xml"), "<config/>").unwrap();
    let plate_3mf = gadget_dir.join("cad/plates/Plate0.3mf");
    write_deterministic_zip(
        &plate_3mf,
        &[
            ("[Content_Types].xml".to_owned(), src_dir.join("ct.xml")),
            ("_rels/.rels".to_owned(), src_dir.join("rels.xml")),
            ("3D/3dmodel.model".to_owned(), src_dir.join("model.xml")),
            (
                "Metadata/model_settings.config".to_owned(),
                src_dir.join("settings.xml"),
            ),
        ],
    )
    .expect("write minimal 3MF");

    // Minimal valid 24-byte PNG header (signature + 13-byte IHDR for 16x16)
    let mut png_bytes = Vec::new();
    png_bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    png_bytes.extend_from_slice(&13u32.to_be_bytes());
    png_bytes.extend_from_slice(b"IHDR");
    png_bytes.extend_from_slice(&16u32.to_be_bytes());
    png_bytes.extend_from_slice(&16u32.to_be_bytes());
    png_bytes.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
    fs::write(gadget_dir.join("cad/plates/previews/Plate0_preview.png"), &png_bytes).unwrap();

    fs::write(
        gadget_dir.join("gadget.toml"),
        r#"[gadget]
id = "plated-kit"
name = "Plated Kit"
version = "0.1.0"
summary = "Test gadget with plated 3MF, preview PNG, and zip bundle"
status = "prototype"
license = "MIT"
docs = ["README.md"]

[cad]
source = "cad/part.stl"
unit = "mm"
strict = true
print_check = true
plates = ["cad/plates/Plate0.3mf"]
plate_previews = ["cad/plates/previews/Plate0_preview.png"]

[pack]
include = ["README.md"]
checksums = true
archive = "plated-kit-bundle.zip"
"#,
    )
    .unwrap();

    let (mmcad_bin, _, _) = install_mock_tools(&tools, "pass", "pass");
    let root_str = root.to_str().unwrap();

    let v_out = run_cmd(
        &[
            "--root",
            root_str,
            "--mmcad-bin",
            mmcad_bin.to_str().unwrap(),
            "verify",
            "plated-kit",
            "--json",
        ],
        &[],
    );
    assert_eq!(v_out.status.code(), Some(0));
    let vj = parse_stdout_json(&v_out);
    assert_eq!(vj.get("pass").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(
        vj.get("stages")
            .and_then(|s| s.get("cad"))
            .and_then(|c| c.get("plates"))
            .and_then(JsonValue::as_array)
            .map(<[JsonValue]>::len),
        Some(1)
    );

    let bundle_dir = tmp.path().join("packed-bundle");
    let p_out = run_cmd(
        &[
            "--root",
            root_str,
            "--mmcad-bin",
            mmcad_bin.to_str().unwrap(),
            "pack",
            "plated-kit",
            "--out",
            bundle_dir.to_str().unwrap(),
            "--json",
        ],
        &[],
    );
    assert_eq!(p_out.status.code(), Some(0));
    let pj = parse_stdout_json(&p_out);
    assert_eq!(pj.get("packed").and_then(JsonValue::as_bool), Some(true));
    assert_eq!(
        pj.get("archive").and_then(JsonValue::as_str),
        Some("plated-kit-bundle.zip")
    );
    assert!(bundle_dir.join("cad/plates/Plate0.3mf").is_file());
    assert!(bundle_dir.join("cad/plates/previews/Plate0_preview.png").is_file());
    assert!(bundle_dir.join("plated-kit-bundle.zip").is_file());
    verify_sha256sums_file(&bundle_dir);

    // Confirm corrupt 3MF triggers exit 2 during verify
    fs::write(&plate_3mf, b"not-a-zip").unwrap();
    assert!(validate_3mf_opc_archive(&plate_3mf).is_err());
    let fail_out = run_cmd(
        &[
            "--root",
            root_str,
            "--mmcad-bin",
            mmcad_bin.to_str().unwrap(),
            "verify",
            "plated-kit",
            "--json",
        ],
        &[],
    );
    assert_eq!(fail_out.status.code(), Some(2));
}

fn verify_sha256sums_file(bundle_dir: &Path) {
    let sums = fs::read_to_string(bundle_dir.join("SHA256SUMS.txt")).expect("read SHA256SUMS.txt");
    let lines: Vec<&str> = sums.lines().collect();
    assert!(!lines.is_empty());
    let mut saw_bundle_manifest = false;
    for line in lines {
        let (expected_hex, rel) = line
            .split_once("  ")
            .unwrap_or_else(|| panic!("invalid SHA256SUMS line: {line}"));
        if rel == "bundle-manifest.json" {
            saw_bundle_manifest = true;
        }
        let actual = sha256_file(&bundle_dir.join(rel)).expect("hash bundled file");
        assert_eq!(actual, expected_hex, "digest mismatch for {rel}");
    }
    assert!(saw_bundle_manifest, "SHA256SUMS.txt should cover bundle-manifest.json");
}
