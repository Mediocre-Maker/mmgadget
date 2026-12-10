//! Self-describing `mmgadget schema --json` specification builder.

use crate::error::{EXIT_OK, LICENSE_ID, REPO_URL, SCHEMA_VERSION, TOOL_NAME, TOOL_VERSION};
use crate::json::{JsonObject, JsonValue};

/// Builds the full machine-readable CLI and `gadget.toml` schema JSON object.
pub fn build_schema_json() -> JsonValue {
    JsonObject::new()
        .field("ok", true)
        .field("exit_code", EXIT_OK)
        .field("tool", TOOL_NAME)
        .field("schema_version", SCHEMA_VERSION)
        .field("version", TOOL_VERSION)
        .field("license", LICENSE_ID)
        .field("repository", REPO_URL)
        .field(
            "exit_codes",
            JsonObject::new()
                .field("0", "Success; all requested checks and gates passed.")
                .field(
                    "1",
                    "Usage/CLI argument error, invalid/unknown gadget name, invalid gadget.toml schema, missing required external tool binary, I/O error, or tool runtime error.",
                )
                .field(
                    "2",
                    "Manifest path/integrity failure, CAD/DFM verification gate failure, or mmsim digital-twin physics/verification gate failure.",
                )
                .build(),
        )
        .field("global_flags", global_flags_json())
        .field("commands", commands_json())
        .field("manifest_schema", manifest_schema_json())
        .build()
}

fn global_flags_json() -> JsonValue {
    vec![
        flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit exactly one valid compact JSON object on stdout; write diagnostics to stderr."),
        flag_spec("--root", None, "path", false, None, Some("auto-discovered repo root containing gadgets/ or cwd"), "Override workspace root directory."),
        flag_spec("--mmcad-bin", None, "path", false, None, Some("env MMCAD_BIN, PATH, or ../mmcad/target/{release,debug}/mmcad"), "Explicit path to the mmcad binary."),
        flag_spec("--mmsim-bin", None, "path", false, None, Some("env MMSIM_BIN, PATH, or ../mmsim/target/{release,debug}/mmsim"), "Explicit path to the mmsim binary."),
        flag_spec("--help", Some("-h"), "boolean", false, Some(JsonValue::Bool(false)), None, "Print CLI usage information."),
        flag_spec("--version", Some("-V"), "boolean", false, Some(JsonValue::Bool(false)), None, "Print CLI version and exit."),
    ]
    .into()
}

fn commands_json() -> JsonValue {
    vec![
        cmd_spec(
            "list",
            "Discover gadget directories under <root>/gadgets/ and summarize their manifest, CAD, and simulation targets.",
            vec![],
            vec![flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit JSON envelope.")],
            vec!["mmgadget list --json"],
        ),
        cmd_spec(
            "info",
            "Load and validate <root>/gadgets/<name>/gadget.toml and inspect resolved paths, DFM settings, and simulation metadata.",
            vec![arg_spec("name", "string", true, "Lowercase kebab-case gadget directory ID.")],
            vec![flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit JSON envelope.")],
            vec!["mmgadget info demo-bracket --json"],
        ),
        cmd_spec(
            "new",
            "Scaffold a new gadget directory under <root>/gadgets/<name>/ with gadget.toml, README.md, and optional Forma-Pipe CAD stub.",
            vec![arg_spec("name", "string", true, "Lowercase kebab-case gadget ID ([a-z0-9-]+).")],
            vec![
                flag_spec("--summary", None, "string", false, None, Some("default scaffold summary"), "Concise description written into [gadget].summary."),
                flag_spec("--cad", None, "boolean", false, Some(JsonValue::Bool(true)), None, "Include [cad] section and cad/part.forma stub."),
                flag_spec("--no-cad", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Omit [cad] section and CAD template files."),
                flag_spec("--sim", None, "string", false, None, None, "Add a [sim] section targeting the specified mmsim simulation ID."),
                flag_spec("--force", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Allow overwriting an existing gadget directory."),
                flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit JSON envelope."),
            ],
            vec![
                "mmgadget new tension-latch --summary \"Compliant snap latch\" --sim rubber-band --json",
                "mmgadget new bracket-concept --no-cad --json",
            ],
        ),
        cmd_spec(
            "schema",
            "Emit machine-readable CLI and gadget.toml JSON schema.",
            vec![],
            vec![flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit JSON envelope.")],
            vec!["mmgadget schema --json"],
        ),
        cmd_spec(
            "verify",
            "Run deterministic 3-stage verification: (1) manifest integrity, (2) mmcad CAD/DFM gate, (3) mmsim digital-twin physics verification.",
            vec![arg_spec("name", "string", true, "Lowercase kebab-case gadget ID.")],
            vec![
                flag_spec("--skip-cad", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Skip Stage 2 CAD/DFM verification."),
                flag_spec("--skip-sim", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Skip Stage 3 mmsim verification."),
                flag_spec("--mmcad-bin", None, "path", false, None, None, "Override mmcad executable path."),
                flag_spec("--mmsim-bin", None, "path", false, None, None, "Override mmsim executable path."),
                flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit JSON envelope."),
            ],
            vec!["mmgadget verify demo-bracket --json", "mmgadget verify tension-latch --json"],
        ),
        cmd_spec(
            "pack",
            "Verify (unless --skip-verify), export CAD/DFM artifacts via mmcad, run mmsim telemetry, and bundle files with SHA256SUMS.txt.",
            vec![arg_spec("name", "string", true, "Lowercase kebab-case gadget ID.")],
            vec![
                flag_spec("--out", Some("-o"), "path", true, None, None, "Output bundle directory path."),
                flag_spec("--skip-verify", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Skip full verify gate before packing (manifest path safety is still enforced)."),
                flag_spec("--skip-cad", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Skip CAD artifact exports."),
                flag_spec("--skip-sim", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Skip mmsim simulation telemetry export."),
                flag_spec("--mmcad-bin", None, "path", false, None, None, "Override mmcad executable path."),
                flag_spec("--mmsim-bin", None, "path", false, None, None, "Override mmsim executable path."),
                flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit JSON envelope."),
            ],
            vec!["mmgadget pack my-mechanism --out /tmp/dist/my-mechanism --json"],
        ),
        cmd_spec(
            "version",
            "Emit CLI version, license, and repository metadata.",
            vec![],
            vec![flag_spec("--json", None, "boolean", false, Some(JsonValue::Bool(false)), None, "Emit JSON envelope.")],
            vec!["mmgadget version --json"],
        ),
    ]
    .into()
}

fn manifest_schema_json() -> JsonValue {
    JsonObject::new()
        .field("file", "gadgets/<name>/gadget.toml")
        .field(
            "sections",
            JsonObject::new()
                .field(
                    "gadget",
                    section_spec(
                        true,
                        "Required gadget identity, status, documentation links, and metadata.",
                        JsonObject::new()
                            .field("id", field_spec("string", true, None, None, "Lowercase kebab-case ID ([a-z0-9-]+) matching directory name."))
                            .field("name", field_spec("string", true, None, None, "Human-readable gadget title."))
                            .field("version", field_spec("string", true, None, None, "Semantic version string (MAJOR.MINOR.PATCH)."))
                            .field("summary", field_spec("string", true, None, None, "Concise single-line summary."))
                            .field("status", field_spec("string", true, Some(&["concept", "prototype", "verified", "released"]), None, "Gadget maturity lifecycle status."))
                            .field("license", field_spec("string", true, None, None, "SPDX license identifier (e.g. \"MIT\")."))
                            .field("tags", field_spec("array<string>", false, None, Some(JsonValue::Array(vec![])), "Discovery tags."))
                            .field("docs", field_spec("array<path>", false, None, Some(JsonValue::Array(vec![])), "Safe relative paths to documentation files inside the gadget directory."))
                            .build(),
                    ),
                )
                .field(
                    "cad",
                    section_spec(
                        false,
                        "Optional parametric CAD / mesh verification and export configuration for mmcad.",
                        JsonObject::new()
                            .field("tool", field_spec("string", false, None, Some(JsonValue::Str("mmcad".to_owned())), "CAD executable name."))
                            .field("source", field_spec("path", true, None, None, "Safe relative path to .forma/.fdsl script or .glb/.stl/.obj/.3mf mesh."))
                            .field("dialect", field_spec("string", false, Some(&["pipe", "compact"]), Some(JsonValue::Str("pipe".to_owned())), "Forma script dialect for .forma/.fdsl sources."))
                            .field("unit", field_spec("string", false, Some(&["mm", "cm", "m", "in"]), Some(JsonValue::Str("mm".to_owned())), "Modeling length unit."))
                            .field("scene", field_spec("boolean", false, None, Some(JsonValue::Bool(false)), "Check/export all named scene parts together."))
                            .field("strict", field_spec("boolean", false, None, Some(JsonValue::Bool(true)), "Enforce strict watertight manifold topological invariants."))
                            .field("print_check", field_spec("boolean", false, None, Some(JsonValue::Bool(true)), "Run 3D-printing DFM gate during verification."))
                            .field("min_wall_mm", field_spec("number", false, None, None, "Minimum wall thickness threshold in mm (> 0)."))
                            .field("max_overhang_deg", field_spec("number", false, None, None, "Maximum overhang warning angle from vertical (0 < deg < 90)."))
                            .field("bed_mm", field_spec("string", false, None, None, "Optional printer build volume WxDxH in mm (e.g. \"256x256x256\")."))
                            .field("exports", field_spec("array<string>", false, Some(&["3mf", "stl", "step", "glb"]), Some(JsonValue::Array(vec![])), "CAD export formats produced during `pack`."))
                            .field("render_png", field_spec("boolean|path", false, None, None, "Optional preview PNG filename (or true for preview.png) rendered during `pack`."))
                            .field("draw_svg", field_spec("boolean|path", false, None, None, "Optional orthographic SVG blueprint filename (or true for blueprint.svg) generated during `pack`."))
                            .field("plates", field_spec("array<path>", false, None, Some(JsonValue::Array(vec![])), "Optional safe relative paths to ready-to-slice plated .3mf deliverables validated during `verify` and included during `pack`."))
                            .field("plate_previews", field_spec("array<path>", false, None, Some(JsonValue::Array(vec![])), "Optional safe relative paths to plate preview .png images validated during `verify` and included during `pack`."))
                            .build(),
                    ),
                )
                .field(
                    "sim",
                    section_spec(
                        false,
                        "Optional digital-twin physics/acoustic verification configuration for mmsim.",
                        JsonObject::new()
                            .field("tool", field_spec("string", false, None, Some(JsonValue::Str("mmsim".to_owned())), "Simulation executable name."))
                            .field("target", field_spec("string", true, None, None, "Simulation target ID passed to mmsim (e.g. \"rubber-band\")."))
                            .field("preset", field_spec("string", false, None, None, "Optional preset forwarded via `--param preset=<val>`."))
                            .field("scenario", field_spec("string", false, None, None, "Optional scenario forwarded via `--param scenario=<val>`."))
                            .field("duration_s", field_spec("number", false, None, None, "Optional simulation duration in seconds (> 0)."))
                            .field("sample_rate_hz", field_spec("integer", false, None, None, "Optional simulation sample rate in Hz (> 0)."))
                            .field("pipe_cad_geometry", field_spec("boolean", false, None, Some(JsonValue::Bool(false)), "When true, pipe CAD check/inspect JSON on stdin via `--params-json -`."))
                            .field("params", field_spec("table<string|number|boolean>", false, None, Some(JsonValue::Object(vec![])), "Optional key-value parameter overrides (inline or `[sim.params]` table) forwarded as `--param k=v`."))
                            .build(),
                    ),
                )
                .field(
                    "pack",
                    section_spec(
                        false,
                        "Optional bundle packaging and checksum configuration.",
                        JsonObject::new()
                            .field("include", field_spec("array<path>", false, None, Some(JsonValue::Array(vec![])), "Additional safe relative files included in packed bundles."))
                            .field("slicer_profile", field_spec("string", false, None, None, "Optional target slicer profile identifier recorded in bundle-manifest.json."))
                            .field("checksums", field_spec("boolean", false, None, Some(JsonValue::Bool(true)), "Generate SHA256SUMS.txt alongside bundle-manifest.json."))
                            .field("archive", field_spec("string", false, None, None, "Optional single .zip filename created inside --out containing all staged artifacts, bundle-manifest.json, and SHA256SUMS.txt."))
                            .build(),
                    ),
                )
                .build(),
        )
        .build()
}

fn cmd_spec(
    name: &str,
    summary: &str,
    args: Vec<JsonValue>,
    flags: Vec<JsonValue>,
    examples: Vec<&str>,
) -> JsonValue {
    JsonObject::new()
        .field("name", name)
        .field("summary", summary)
        .field("args", args)
        .field("flags", flags)
        .field(
            "examples",
            examples
                .into_iter()
                .map(|s| JsonValue::Str(s.to_owned()))
                .collect::<Vec<_>>(),
        )
        .build()
}

fn arg_spec(name: &str, arg_type: &str, required: bool, description: &str) -> JsonValue {
    JsonObject::new()
        .field("name", name)
        .field("type", arg_type)
        .field("required", required)
        .field("description", description)
        .build()
}

fn flag_spec(
    name: &str,
    short: Option<&str>,
    flag_type: &str,
    required: bool,
    default: Option<JsonValue>,
    default_desc: Option<&str>,
    description: &str,
) -> JsonValue {
    let mut obj = JsonObject::new()
        .field("name", name)
        .field("type", flag_type)
        .field("required", required);
    if let Some(s) = short {
        obj = obj.field("short", s);
    }
    if let Some(d) = default {
        obj = obj.field("default", d);
    }
    if let Some(dd) = default_desc {
        obj = obj.field("default_description", dd);
    }
    obj.field("description", description).build()
}

fn section_spec(required: bool, description: &str, fields: JsonValue) -> JsonValue {
    JsonObject::new()
        .field("required", required)
        .field("description", description)
        .field("fields", fields)
        .build()
}

fn field_spec(
    field_type: &str,
    required: bool,
    values: Option<&[&str]>,
    default: Option<JsonValue>,
    description: &str,
) -> JsonValue {
    let mut obj = JsonObject::new()
        .field("type", field_type)
        .field("required", required);
    if let Some(vals) = values {
        obj = obj.field(
            "values",
            vals.iter()
                .map(|v| JsonValue::Str((*v).to_owned()))
                .collect::<Vec<_>>(),
        );
    }
    if let Some(def) = default {
        obj = obj.field("default", def);
    }
    obj.field("description", description).build()
}
