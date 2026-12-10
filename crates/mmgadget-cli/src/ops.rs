//! Core command orchestration: list, info, new, verify, and pack.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use crate::error::{EXIT_OK, EXIT_VERIFY_FAIL, LICENSE_ID, TOOL_NAME, TOOL_VERSION, CliError, CliOutcome};
use crate::json::{JsonObject, JsonValue, parse_json};
use crate::manifest::{
    CadSection, CadSourceKind, GadgetManifest, ManifestIntegrityReport, SimSection,
    check_manifest_integrity, parse_and_validate_manifest, validate_gadget_name,
    validate_safe_rel_path,
};
use crate::sha256::sha256_file;
use crate::toml_subset::toml_escape_string;
use crate::tools::{resolve_tool_bin, run_tool_command};
use crate::zip_writer::{
    validate_3mf_opc_archive, validate_png_header, write_deterministic_zip,
};

/// Options for `mmgadget new`.
#[derive(Clone, Debug)]
pub struct NewOptions {
    pub name: String,
    pub summary: Option<String>,
    pub with_cad: bool,
    pub sim_target: Option<String>,
    pub force: bool,
}

/// Options for `mmgadget verify`.
#[derive(Clone, Debug)]
pub struct VerifyOptions {
    pub name: String,
    pub skip_cad: bool,
    pub skip_sim: bool,
    pub mmcad_bin: Option<PathBuf>,
    pub mmsim_bin: Option<PathBuf>,
}

/// Options for `mmgadget pack`.
#[derive(Clone, Debug)]
pub struct PackOptions {
    pub name: String,
    pub out_dir: PathBuf,
    pub skip_verify: bool,
    pub skip_cad: bool,
    pub skip_sim: bool,
    pub mmcad_bin: Option<PathBuf>,
    pub mmsim_bin: Option<PathBuf>,
}

struct VerifyExecution {
    payload: JsonValue,
    exit_code: i32,
    stderr_log: String,
    cad_raw_json: Option<String>,
    human_summary: String,
}

pub fn op_list(root: &Path, json_mode: bool) -> Result<CliOutcome, CliError> {
    let gadgets_dir = root.join("gadgets");
    let mut dirs = Vec::new();
    if gadgets_dir.is_dir() {
        let entries = fs::read_dir(&gadgets_dir).map_err(|e| {
            CliError::io(format!(
                "failed reading '{}': {e}",
                gadgets_dir.display()
            ))
        })?;
        for entry in entries {
            let entry = entry.map_err(|e| CliError::io(format!("directory entry error: {e}")))?;
            let path = entry.path();
            if path.is_dir()
                && let Some(name) = path.file_name().and_then(|s| s.to_str())
                && !name.starts_with('.')
            {
                dirs.push((name.to_owned(), path));
            }
        }
        dirs.sort_by(|a, b| a.0.cmp(&b.0));
    }

    let mut items = Vec::with_capacity(dirs.len());
    let mut human_lines = Vec::new();

    for (dir_name, dir_path) in &dirs {
        let rel_dir = format!("gadgets/{dir_name}");
        let manifest_path = dir_path.join("gadget.toml");
        if !manifest_path.is_file() {
            items.push(
                JsonObject::new()
                    .field("id", dir_name.as_str())
                    .field("name", JsonValue::Null)
                    .field("status", JsonValue::Null)
                    .field("version", JsonValue::Null)
                    .field("summary", JsonValue::Null)
                    .field("path", rel_dir.as_str())
                    .field("manifest_present", false)
                    .field("manifest_valid", false)
                    .field("has_cad", false)
                    .field("has_sim", false)
                    .field("cad_source", JsonValue::Null)
                    .field("sim_target", JsonValue::Null)
                    .build(),
            );
            human_lines.push(format!("{dir_name}\t<no gadget.toml>\t{rel_dir}"));
            continue;
        }

        let content = match fs::read_to_string(&manifest_path) {
            Ok(s) => s,
            Err(e) => {
                items.push(
                    JsonObject::new()
                        .field("id", dir_name.as_str())
                        .field("name", JsonValue::Null)
                        .field("status", JsonValue::Null)
                        .field("version", JsonValue::Null)
                        .field("summary", JsonValue::Null)
                        .field("path", rel_dir.as_str())
                        .field("manifest_present", true)
                        .field("manifest_valid", false)
                        .field("manifest_error", format!("read error: {e}"))
                        .field("has_cad", false)
                        .field("has_sim", false)
                        .field("cad_source", JsonValue::Null)
                        .field("sim_target", JsonValue::Null)
                        .build(),
                );
                human_lines.push(format!("{dir_name}\t<unreadable manifest>\t{rel_dir}"));
                continue;
            }
        };

        match parse_and_validate_manifest(&content) {
            Ok(m) => {
                let cad_source = m.cad.as_ref().map(|c| c.source.clone());
                let sim_target = m.sim.as_ref().map(|s| s.target.clone());
                human_lines.push(format!(
                    "{}\t{}\t{}\t{}",
                    m.gadget.id,
                    m.gadget.status.as_str(),
                    m.gadget.version,
                    m.gadget.name
                ));
                items.push(
                    JsonObject::new()
                        .field("id", m.gadget.id.as_str())
                        .field("name", m.gadget.name.as_str())
                        .field("status", m.gadget.status.as_str())
                        .field("version", m.gadget.version.as_str())
                        .field("summary", m.gadget.summary.as_str())
                        .field("path", rel_dir.as_str())
                        .field("manifest_present", true)
                        .field("manifest_valid", true)
                        .field("has_cad", m.cad.is_some())
                        .field("has_sim", m.sim.is_some())
                        .field("cad_source", cad_source)
                        .field("sim_target", sim_target)
                        .build(),
                );
            }
            Err(err) => {
                items.push(
                    JsonObject::new()
                        .field("id", dir_name.as_str())
                        .field("name", JsonValue::Null)
                        .field("status", JsonValue::Null)
                        .field("version", JsonValue::Null)
                        .field("summary", JsonValue::Null)
                        .field("path", rel_dir.as_str())
                        .field("manifest_present", true)
                        .field("manifest_valid", false)
                        .field("manifest_error", err.message)
                        .field("has_cad", false)
                        .field("has_sim", false)
                        .field("cad_source", JsonValue::Null)
                        .field("sim_target", JsonValue::Null)
                        .build(),
                );
                human_lines.push(format!("{dir_name}\t<invalid manifest>\t{rel_dir}"));
            }
        }
    }

    let payload = JsonObject::new()
        .field("ok", true)
        .field("exit_code", EXIT_OK)
        .field("tool", TOOL_NAME)
        .field("version", TOOL_VERSION)
        .field("count", items.len())
        .field("gadgets", items)
        .build();

    let stdout = if json_mode {
        payload.to_compact_string()
    } else if human_lines.is_empty() {
        "No gadgets found under gadgets/.".to_owned()
    } else {
        human_lines.join("\n")
    };

    Ok(CliOutcome {
        exit_code: EXIT_OK,
        stdout,
        stderr: String::new(),
    })
}

pub fn op_info(root: &Path, name: &str, json_mode: bool) -> Result<CliOutcome, CliError> {
    let (gadget_dir, manifest) = load_gadget_manifest(root, name)?;
    let integrity = check_manifest_integrity(&gadget_dir, name, &manifest);

    let docs_json: Vec<JsonValue> = manifest
        .gadget
        .docs
        .iter()
        .map(|raw| inspect_rel_file_json(&gadget_dir, raw))
        .collect();

    let cad_json = match &manifest.cad {
        None => JsonValue::Null,
        Some(cad) => {
            let source_info = inspect_rel_file_json(&gadget_dir, &cad.source);
            let source_kind = CadSourceKind::from_path(&cad.source).map(|k| k.as_str());
            JsonObject::new()
                .field("tool", cad.tool.as_str())
                .field("source", cad.source.as_str())
                .field("source_kind", source_kind)
                .field("source_check", source_info)
                .field("dialect", cad.dialect.as_str())
                .field("unit", cad.unit.as_str())
                .field("scene", cad.scene)
                .field("strict", cad.strict)
                .field("print_check", cad.print_check)
                .field("min_wall_mm", cad.min_wall_mm)
                .field("max_overhang_deg", cad.max_overhang_deg)
                .field("bed_mm", cad.bed_mm.clone())
                .field(
                    "exports",
                    cad.exports
                        .iter()
                        .map(|s| JsonValue::Str(s.clone()))
                        .collect::<Vec<_>>(),
                )
                .field("render_png", cad.render_png.clone())
                .field("draw_svg", cad.draw_svg.clone())
                .field(
                    "plates",
                    cad.plates
                        .iter()
                        .map(|raw| inspect_rel_file_json(&gadget_dir, raw))
                        .collect::<Vec<_>>(),
                )
                .field(
                    "plate_previews",
                    cad.plate_previews
                        .iter()
                        .map(|raw| inspect_rel_file_json(&gadget_dir, raw))
                        .collect::<Vec<_>>(),
                )
                .build()
        }
    };

    let sim_json = match &manifest.sim {
        None => JsonValue::Null,
        Some(sim) => {
            let mut params_obj = JsonObject::new();
            for (k, v) in &sim.params {
                params_obj.set(k.as_str(), v.to_json_value());
            }
            JsonObject::new()
                .field("tool", sim.tool.as_str())
                .field("target", sim.target.as_str())
                .field("preset", sim.preset.clone())
                .field("scenario", sim.scenario.clone())
                .field("duration_s", sim.duration_s)
                .field("sample_rate_hz", sim.sample_rate_hz)
                .field("pipe_cad_geometry", sim.pipe_cad_geometry)
                .field("params", params_obj.build())
                .build()
        }
    };

    let include_json: Vec<JsonValue> = manifest
        .pack
        .include
        .iter()
        .map(|raw| inspect_rel_file_json(&gadget_dir, raw))
        .collect();

    let payload = JsonObject::new()
        .field("ok", true)
        .field("exit_code", EXIT_OK)
        .field("tool", TOOL_NAME)
        .field("version", TOOL_VERSION)
        .field("path", format!("gadgets/{name}"))
        .field("manifest_path", format!("gadgets/{name}/gadget.toml"))
        .field(
            "gadget",
            JsonObject::new()
                .field("id", manifest.gadget.id.as_str())
                .field("name", manifest.gadget.name.as_str())
                .field("version", manifest.gadget.version.as_str())
                .field("summary", manifest.gadget.summary.as_str())
                .field("status", manifest.gadget.status.as_str())
                .field("license", manifest.gadget.license.as_str())
                .field(
                    "tags",
                    manifest
                        .gadget
                        .tags
                        .iter()
                        .map(|t| JsonValue::Str(t.clone()))
                        .collect::<Vec<_>>(),
                )
                .field("docs", docs_json)
                .build(),
        )
        .field("cad", cad_json)
        .field("sim", sim_json)
        .field(
            "pack",
            JsonObject::new()
                .field("include", include_json)
                .field("slicer_profile", manifest.pack.slicer_profile.clone())
                .field("checksums", manifest.pack.checksums)
                .field("archive", manifest.pack.archive.clone())
                .build(),
        )
        .field("integrity", integrity.to_json_value())
        .build();

    let stdout = if json_mode {
        payload.to_compact_string()
    } else {
        format!(
            "{} ({}) v{} [{}]\nSummary: {}\nPath: gadgets/{name}\nCAD: {}\nSim: {}\nIntegrity: {}",
            manifest.gadget.name,
            manifest.gadget.id,
            manifest.gadget.version,
            manifest.gadget.status.as_str(),
            manifest.gadget.summary,
            manifest
                .cad
                .as_ref()
                .map(|c| c.source.as_str())
                .unwrap_or("none"),
            manifest
                .sim
                .as_ref()
                .map(|s| s.target.as_str())
                .unwrap_or("none"),
            if integrity.pass { "pass" } else { "fail" },
        )
    };

    Ok(CliOutcome {
        exit_code: EXIT_OK,
        stdout,
        stderr: String::new(),
    })
}

pub fn op_new(root: &Path, opts: &NewOptions, json_mode: bool) -> Result<CliOutcome, CliError> {
    validate_gadget_name(&opts.name).map_err(CliError::invalid_gadget_name)?;

    if let Some(target) = &opts.sim_target
        && (target.trim().is_empty() || target.contains('\n') || target.contains('\r'))
    {
        return Err(CliError::usage(
            "--sim target must be a non-empty single-line identifier",
        ));
    }

    let gadgets_root = root.join("gadgets");
    let gadget_dir = gadgets_root.join(&opts.name);
    if gadget_dir.exists() && !opts.force {
        return Err(CliError::already_exists(format!(
            "gadget directory 'gadgets/{}' already exists (use --force to overwrite)",
            opts.name
        )));
    }

    fs::create_dir_all(&gadget_dir).map_err(|e| {
        CliError::io(format!(
            "failed to create '{}': {e}",
            gadget_dir.display()
        ))
    })?;
    if opts.with_cad {
        fs::create_dir_all(gadget_dir.join("cad")).map_err(|e| {
            CliError::io(format!("failed to create cad/ directory: {e}"))
        })?;
    }

    let human_title = title_from_kebab(&opts.name);
    let summary = opts
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Parametric physical mechanism and digital twin gadget");

    let mut tags = Vec::new();
    if opts.with_cad {
        tags.push("cad");
        tags.push("3d-print");
    }
    if opts.sim_target.is_some() {
        tags.push("digital-twin");
    }
    if tags.is_empty() {
        tags.push("gadget");
    }

    let tags_toml = tags
        .iter()
        .map(|t| toml_escape_string(t))
        .collect::<Vec<_>>()
        .join(", ");

    let mut toml_buf = String::new();
    toml_buf.push_str("[gadget]\n");
    toml_buf.push_str(&format!("id = {}\n", toml_escape_string(&opts.name)));
    toml_buf.push_str(&format!("name = {}\n", toml_escape_string(&human_title)));
    toml_buf.push_str("version = \"0.1.0\"\n");
    toml_buf.push_str(&format!("summary = {}\n", toml_escape_string(summary)));
    toml_buf.push_str("status = \"concept\"\n");
    toml_buf.push_str("license = \"MIT\"\n");
    toml_buf.push_str(&format!("tags = [{tags_toml}]\n"));
    toml_buf.push_str("docs = [\"README.md\"]\n");

    if opts.with_cad {
        toml_buf.push_str("\n[cad]\n");
        toml_buf.push_str("tool = \"mmcad\"\n");
        toml_buf.push_str("source = \"cad/part.forma\"\n");
        toml_buf.push_str("dialect = \"pipe\"\n");
        toml_buf.push_str("unit = \"mm\"\n");
        toml_buf.push_str("scene = false\n");
        toml_buf.push_str("strict = true\n");
        toml_buf.push_str("print_check = true\n");
        toml_buf.push_str("min_wall_mm = 0.8\n");
        toml_buf.push_str("max_overhang_deg = 45.0\n");
        toml_buf.push_str("bed_mm = \"256x256x256\"\n");
        toml_buf.push_str("exports = [\"3mf\", \"stl\", \"step\", \"glb\"]\n");
        toml_buf.push_str("render_png = \"cad/preview.png\"\n");
        toml_buf.push_str("draw_svg = \"cad/blueprint.svg\"\n");
    }

    if let Some(target) = &opts.sim_target {
        toml_buf.push_str("\n[sim]\n");
        toml_buf.push_str("tool = \"mmsim\"\n");
        toml_buf.push_str(&format!("target = {}\n", toml_escape_string(target)));
        toml_buf.push_str(&format!("pipe_cad_geometry = {}\n", opts.with_cad));
    }

    toml_buf.push_str("\n[pack]\n");
    toml_buf.push_str("include = [\"README.md\"]\n");
    toml_buf.push_str("checksums = true\n");

    // Sanity check our generated TOML through our own strict validator.
    parse_and_validate_manifest(&toml_buf)?;

    let manifest_rel = format!("gadgets/{}/gadget.toml", opts.name);
    let readme_rel = format!("gadgets/{}/README.md", opts.name);

    fs::write(gadget_dir.join("gadget.toml"), &toml_buf)
        .map_err(|e| CliError::io(format!("failed writing {manifest_rel}: {e}")))?;

    let readme_content = format!(
        "# {human_title}\n\n{summary}\n\n## Verification & Packaging\n\n```bash\nmmgadget info {}\nmmgadget verify {}\nmmgadget pack {} --out /tmp/dist/{}\n```\n",
        opts.name, opts.name, opts.name, opts.name
    );
    fs::write(gadget_dir.join("README.md"), readme_content)
        .map_err(|e| CliError::io(format!("failed writing {readme_rel}: {e}")))?;

    let mut created = vec![manifest_rel, readme_rel];
    if opts.with_cad {
        let forma_rel = format!("gadgets/{}/cad/part.forma", opts.name);
        let forma_stub = "units(mm)\nbody = box(40, 30, 15, z0=0) | shell(2.0, open_top=true)\n";
        fs::write(gadget_dir.join("cad").join("part.forma"), forma_stub)
            .map_err(|e| CliError::io(format!("failed writing {forma_rel}: {e}")))?;
        created.push(forma_rel);
    }

    let payload = JsonObject::new()
        .field("ok", true)
        .field("exit_code", EXIT_OK)
        .field("tool", TOOL_NAME)
        .field("version", TOOL_VERSION)
        .field("gadget", opts.name.as_str())
        .field("path", format!("gadgets/{}", opts.name))
        .field("has_cad", opts.with_cad)
        .field("sim_target", opts.sim_target.clone())
        .field(
            "created_files",
            created
                .iter()
                .map(|p| JsonValue::Str(p.clone()))
                .collect::<Vec<_>>(),
        )
        .build();

    let stdout = if json_mode {
        payload.to_compact_string()
    } else {
        format!(
            "Created gadget '{}' at gadgets/{}:\n{}",
            opts.name,
            opts.name,
            created
                .iter()
                .map(|f| format!("  - {f}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };

    Ok(CliOutcome {
        exit_code: EXIT_OK,
        stdout,
        stderr: String::new(),
    })
}

pub fn op_verify(root: &Path, opts: &VerifyOptions, json_mode: bool) -> Result<CliOutcome, CliError> {
    let exec = execute_verify(root, opts)?;
    let stdout = if json_mode {
        exec.payload.to_compact_string()
    } else {
        exec.human_summary
    };
    Ok(CliOutcome {
        exit_code: exec.exit_code,
        stdout,
        stderr: exec.stderr_log,
    })
}

fn execute_verify(root: &Path, opts: &VerifyOptions) -> Result<VerifyExecution, CliError> {
    let started = Instant::now();
    let (gadget_dir, manifest) = load_gadget_manifest(root, &opts.name)?;
    let integrity = check_manifest_integrity(&gadget_dir, &opts.name, &manifest);

    let mut violations: Vec<JsonValue> = Vec::new();
    let mut stderr_log = String::new();

    if !integrity.pass {
        for msg in &integrity.violations {
            violations.push(
                JsonObject::new()
                    .field("stage", "manifest")
                    .field("message", msg.as_str())
                    .build(),
            );
        }
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let payload = build_verify_envelope(
            &opts.name,
            false,
            EXIT_VERIFY_FAIL,
            elapsed_ms,
            manifest_stage_json(&integrity),
            skipped_stage_json("manifest_failed"),
            skipped_stage_json("manifest_failed"),
            violations,
        );
        let human = format!(
            "verify {}: FAIL (manifest integrity failed: {})",
            opts.name,
            integrity.violations.join("; ")
        );
        return Ok(VerifyExecution {
            payload,
            exit_code: EXIT_VERIFY_FAIL,
            stderr_log,
            cad_raw_json: None,
            human_summary: human,
        });
    }

    // Stage 2: CAD/DFM verification via mmcad
    let mut cad_raw_json: Option<String> = None;
    let mut cad_pass = true;
    let cad_stage_json = match (&manifest.cad, opts.skip_cad) {
        (None, _) => skipped_stage_json("not_configured"),
        (Some(_), true) => skipped_stage_json("skipped_by_flag"),
        (Some(cad), false) => {
            let mmcad_bin = resolve_tool_bin(
                &cad.tool,
                opts.mmcad_bin.as_deref(),
                "MMCAD_BIN",
                root,
            )?;
            let source_rel = validate_safe_rel_path(&cad.source)
                .map_err(|e| CliError::unsafe_path(format!("[cad].source: {e}")))?;
            let source_abs = gadget_dir.join(&source_rel);
            let source_kind = CadSourceKind::from_path(&source_rel).ok_or_else(|| {
                CliError::invalid_manifest(format!(
                    "unsupported [cad].source extension '{}'",
                    cad.source
                ))
            })?;
            let args = build_mmcad_verify_args(cad, source_kind, &source_abs);
            let out = run_tool_command(&mmcad_bin, &args, None)?;
            append_stderr(&mut stderr_log, &out.stderr);

            if out.exit_code != 0 && out.exit_code != EXIT_VERIFY_FAIL {
                return Err(CliError::tool_runtime(
                    &cad.tool,
                    format!(
                        "`{} {}` failed with exit code {}",
                        cad.tool,
                        args.join(" "),
                        out.exit_code
                    ),
                    Some(
                        JsonObject::new()
                            .field("tool_exit_code", out.exit_code)
                            .field("stderr", out.stderr.trim())
                            .build(),
                    ),
                ));
            }

            let parsed = parse_json(&out.stdout).map_err(|e| {
                CliError::tool_runtime(
                    &cad.tool,
                    format!("returned invalid JSON on stdout: {e}"),
                    Some(JsonObject::new().field("stdout_preview", truncate_str(&out.stdout, 240)).build()),
                )
            })?;

            cad_pass = evaluate_cad_report_pass(out.exit_code, &parsed);

            if !cad_pass {
                let err_msg = parsed
                    .get("error")
                    .and_then(JsonValue::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        format!(
                            "CAD/DFM verification gate failed (tool exit code {})",
                            out.exit_code
                        )
                    });
                violations.push(
                    JsonObject::new()
                        .field("stage", "cad")
                        .field("message", err_msg)
                        .build(),
                );
            }

            cad_raw_json = Some(out.stdout);

            // Validate declared plated .3mf deliverables and preview .png files
            let mut plates_json: Vec<JsonValue> = Vec::with_capacity(cad.plates.len());
            for plate_raw in &cad.plates {
                let plate_rel = validate_safe_rel_path(plate_raw)
                    .map_err(|e| CliError::unsafe_path(format!("[cad].plates: {e}")))?;
                let plate_abs = gadget_dir.join(&plate_rel);
                match validate_3mf_opc_archive(&plate_abs) {
                    Ok(rep) => {
                        plates_json.push(
                            JsonObject::new()
                                .field("path", plate_rel.as_str())
                                .field("pass", true)
                                .field("entries", rep.entry_count)
                                .field("has_model_settings", rep.has_model_settings)
                                .field("external_models", rep.external_model_count)
                                .field("bytes", rep.bytes)
                                .build(),
                        );
                    }
                    Err(reason) => {
                        cad_pass = false;
                        violations.push(
                            JsonObject::new()
                                .field("stage", "cad")
                                .field("message", format!("plate '{plate_rel}': {reason}"))
                                .build(),
                        );
                        plates_json.push(
                            JsonObject::new()
                                .field("path", plate_rel.as_str())
                                .field("pass", false)
                                .field("error", reason)
                                .build(),
                        );
                    }
                }
            }

            let mut previews_json: Vec<JsonValue> = Vec::with_capacity(cad.plate_previews.len());
            for prev_raw in &cad.plate_previews {
                let prev_rel = validate_safe_rel_path(prev_raw)
                    .map_err(|e| CliError::unsafe_path(format!("[cad].plate_previews: {e}")))?;
                let prev_abs = gadget_dir.join(&prev_rel);
                match validate_png_header(&prev_abs) {
                    Ok(rep) => {
                        previews_json.push(
                            JsonObject::new()
                                .field("path", prev_rel.as_str())
                                .field("pass", true)
                                .field("width", rep.width as u64)
                                .field("height", rep.height as u64)
                                .field("bytes", rep.bytes)
                                .build(),
                        );
                    }
                    Err(reason) => {
                        cad_pass = false;
                        violations.push(
                            JsonObject::new()
                                .field("stage", "cad")
                                .field("message", format!("plate preview '{prev_rel}': {reason}"))
                                .build(),
                        );
                        previews_json.push(
                            JsonObject::new()
                                .field("path", prev_rel.as_str())
                                .field("pass", false)
                                .field("error", reason)
                                .build(),
                        );
                    }
                }
            }

            let mut cad_obj = JsonObject::new()
                .field("status", if cad_pass { "passed" } else { "failed" })
                .field("pass", cad_pass)
                .field("executed", true)
                .field("tool", cad.tool.as_str())
                .field("binary", mmcad_bin.display().to_string())
                .field("source", source_rel)
                .field("source_kind", source_kind.as_str())
                .field("tool_exit_code", out.exit_code)
                .field("elapsed_ms", out.elapsed_ms)
                .field("report", parsed);
            if !plates_json.is_empty() {
                cad_obj = cad_obj.field("plates", plates_json);
            }
            if !previews_json.is_empty() {
                cad_obj = cad_obj.field("plate_previews", previews_json);
            }
            cad_obj.build()
        }
    };

    // Stage 3: Digital-twin verification via mmsim
    let mut sim_pass = true;
    let sim_stage_json = match (&manifest.sim, opts.skip_sim) {
        (None, _) => skipped_stage_json("not_configured"),
        (Some(_), true) => skipped_stage_json("skipped_by_flag"),
        (Some(sim), false) => {
            let mmsim_bin = resolve_tool_bin(
                &sim.tool,
                opts.mmsim_bin.as_deref(),
                "MMSIM_BIN",
                root,
            )?;
            let pipe_stdin = sim.pipe_cad_geometry.then(|| cad_raw_json.as_deref()).flatten();
            let args = build_mmsim_verify_args(sim, pipe_stdin.is_some());
            let out = run_tool_command(&mmsim_bin, &args, pipe_stdin.map(str::as_bytes))?;
            append_stderr(&mut stderr_log, &out.stderr);

            if out.exit_code != 0 && out.exit_code != EXIT_VERIFY_FAIL {
                return Err(CliError::tool_runtime(
                    &sim.tool,
                    format!(
                        "`{} {}` failed with exit code {}",
                        sim.tool,
                        args.join(" "),
                        out.exit_code
                    ),
                    Some(
                        JsonObject::new()
                            .field("tool_exit_code", out.exit_code)
                            .field("stderr", out.stderr.trim())
                            .build(),
                    ),
                ));
            }

            let parsed = parse_json(&out.stdout).map_err(|e| {
                CliError::tool_runtime(
                    &sim.tool,
                    format!("returned invalid JSON on stdout: {e}"),
                    Some(JsonObject::new().field("stdout_preview", truncate_str(&out.stdout, 240)).build()),
                )
            })?;

            let ok_flag = parsed.get("ok").and_then(JsonValue::as_bool);
            let pass_flag = parsed.get("pass").and_then(JsonValue::as_bool);
            sim_pass = out.exit_code == 0 && ok_flag != Some(false) && pass_flag != Some(false);

            if !sim_pass {
                let err_msg = parsed
                    .get("error")
                    .and_then(JsonValue::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        format!(
                            "mmsim verification gate failed (tool exit code {})",
                            out.exit_code
                        )
                    });
                violations.push(
                    JsonObject::new()
                        .field("stage", "sim")
                        .field("message", err_msg)
                        .build(),
                );
            }

            JsonObject::new()
                .field("status", if sim_pass { "passed" } else { "failed" })
                .field("pass", sim_pass)
                .field("executed", true)
                .field("tool", sim.tool.as_str())
                .field("binary", mmsim_bin.display().to_string())
                .field("target", sim.target.as_str())
                .field("cad_geometry_piped", pipe_stdin.is_some())
                .field("tool_exit_code", out.exit_code)
                .field("elapsed_ms", out.elapsed_ms)
                .field("report", parsed)
                .build()
        }
    };

    let overall_pass = integrity.pass && cad_pass && sim_pass;
    let exit_code = if overall_pass {
        EXIT_OK
    } else {
        EXIT_VERIFY_FAIL
    };
    let elapsed_ms = started.elapsed().as_millis() as u64;

    let payload = build_verify_envelope(
        &opts.name,
        overall_pass,
        exit_code,
        elapsed_ms,
        manifest_stage_json(&integrity),
        cad_stage_json,
        sim_stage_json,
        violations,
    );

    let human_summary = format!(
        "verify {}: {} (manifest={}, cad={}, sim={}) in {}ms",
        opts.name,
        if overall_pass { "PASS" } else { "FAIL" },
        if integrity.pass { "pass" } else { "fail" },
        if manifest.cad.is_none() || opts.skip_cad {
            "skipped"
        } else if cad_pass {
            "pass"
        } else {
            "fail"
        },
        if manifest.sim.is_none() || opts.skip_sim {
            "skipped"
        } else if sim_pass {
            "pass"
        } else {
            "fail"
        },
        elapsed_ms
    );

    Ok(VerifyExecution {
        payload,
        exit_code,
        stderr_log,
        cad_raw_json,
        human_summary,
    })
}

pub fn op_pack(root: &Path, opts: &PackOptions, json_mode: bool) -> Result<CliOutcome, CliError> {
    let (gadget_dir, manifest) = load_gadget_manifest(root, &opts.name)?;
    validate_out_dir_safe(root, &gadget_dir, &opts.out_dir)?;

    let mut stderr_log = String::new();
    let mut cad_raw_json: Option<String> = None;

    if !opts.skip_verify {
        let verify_exec = execute_verify(
            root,
            &VerifyOptions {
                name: opts.name.clone(),
                skip_cad: opts.skip_cad,
                skip_sim: opts.skip_sim,
                mmcad_bin: opts.mmcad_bin.clone(),
                mmsim_bin: opts.mmsim_bin.clone(),
            },
        )?;
        append_stderr(&mut stderr_log, &verify_exec.stderr_log);
        if verify_exec.exit_code != EXIT_OK {
            let payload = JsonObject::new()
                .field("ok", false)
                .field("exit_code", verify_exec.exit_code)
                .field("tool", TOOL_NAME)
                .field("version", TOOL_VERSION)
                .field("gadget", opts.name.as_str())
                .field("packed", false)
                .field("error_code", "verification_failed")
                .field("error", "verification failed; bundle was not created")
                .field("verify", verify_exec.payload)
                .build();
            let stdout = if json_mode {
                payload.to_compact_string()
            } else {
                format!(
                    "pack {}: aborted because verification failed (bundle not created)",
                    opts.name
                )
            };
            return Ok(CliOutcome {
                exit_code: verify_exec.exit_code,
                stdout,
                stderr: stderr_log,
            });
        }
        cad_raw_json = verify_exec.cad_raw_json;
    } else {
        let integrity = check_manifest_integrity(&gadget_dir, &opts.name, &manifest);
        if !integrity.pass {
            let payload = JsonObject::new()
                .field("ok", false)
                .field("exit_code", EXIT_VERIFY_FAIL)
                .field("tool", TOOL_NAME)
                .field("version", TOOL_VERSION)
                .field("gadget", opts.name.as_str())
                .field("packed", false)
                .field("error_code", "verification_failed")
                .field(
                    "error",
                    format!(
                        "manifest integrity check failed: {}",
                        integrity.violations.join("; ")
                    ),
                )
                .field("manifest", integrity.to_json_value())
                .build();
            let stdout = if json_mode {
                payload.to_compact_string()
            } else {
                format!(
                    "pack {}: aborted due to manifest integrity violation: {}",
                    opts.name,
                    integrity.violations.join("; ")
                )
            };
            return Ok(CliOutcome {
                exit_code: EXIT_VERIFY_FAIL,
                stdout,
                stderr: stderr_log,
            });
        }

        // If --skip-verify was passed but sim needs CAD geometry piped and CAD isn't skipped, fetch CAD JSON.
        if let (Some(cad), Some(sim)) = (&manifest.cad, &manifest.sim)
            && sim.pipe_cad_geometry
            && !opts.skip_cad
            && !opts.skip_sim
        {
            let mmcad_bin = resolve_tool_bin(
                &cad.tool,
                opts.mmcad_bin.as_deref(),
                "MMCAD_BIN",
                root,
            )?;
            let source_rel = validate_safe_rel_path(&cad.source)
                .map_err(|e| CliError::unsafe_path(format!("[cad].source: {e}")))?;
            let source_abs = gadget_dir.join(&source_rel);
            let source_kind = CadSourceKind::from_path(&source_rel).ok_or_else(|| {
                CliError::invalid_manifest(format!("unsupported [cad].source '{}'", cad.source))
            })?;
            let args = build_mmcad_verify_args(cad, source_kind, &source_abs);
            let out = run_tool_command(&mmcad_bin, &args, None)?;
            append_stderr(&mut stderr_log, &out.stderr);
            if out.exit_code != 0 {
                return Err(CliError::tool_runtime(
                    &cad.tool,
                    format!("failed producing CAD geometry for simulation (exit {})", out.exit_code),
                    None,
                ));
            }
            cad_raw_json = Some(out.stdout);
        }
    }

    fs::create_dir_all(&opts.out_dir).map_err(|e| {
        CliError::io(format!(
            "failed to create output directory '{}': {e}",
            opts.out_dir.display()
        ))
    })?;

    let mut staged: BTreeMap<String, PathBuf> = BTreeMap::new();

    // 1. Copy gadget.toml
    let manifest_dest = opts.out_dir.join("gadget.toml");
    fs::copy(gadget_dir.join("gadget.toml"), &manifest_dest).map_err(|e| {
        CliError::io(format!("failed copying gadget.toml: {e}"))
    })?;
    staged.insert("gadget.toml".to_owned(), manifest_dest);

    // 2. Copy docs, [pack].include, and declared [cad].plates / [cad].plate_previews
    let mut copy_rels: Vec<String> = Vec::new();
    let cad_extra_iter = manifest.cad.iter().flat_map(|c| {
        c.plates.iter().chain(c.plate_previews.iter())
    });
    for raw in manifest
        .gadget
        .docs
        .iter()
        .chain(manifest.pack.include.iter())
        .chain(cad_extra_iter)
    {
        let rel = validate_safe_rel_path(raw)
            .map_err(|e| CliError::unsafe_path(format!("unsafe bundle include path '{raw}': {e}")))?;
        if matches!(
            rel.as_str(),
            "gadget.toml" | "bundle-manifest.json" | "SHA256SUMS.txt"
        ) || manifest.pack.archive.as_deref() == Some(rel.as_str())
        {
            return Err(CliError::unsafe_path(format!(
                "path '{rel}' collides with reserved bundle metadata filename"
            )));
        }
        if !copy_rels.contains(&rel) {
            copy_rels.push(rel);
        }
    }

    for rel in copy_rels {
        let src = gadget_dir.join(&rel);
        let dst = opts.out_dir.join(&rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                CliError::io(format!("failed creating '{}': {e}", parent.display()))
            })?;
        }
        fs::copy(&src, &dst).map_err(|e| {
            CliError::io(format!("failed copying '{}': {e}", src.display()))
        })?;
        staged.insert(rel, dst);
    }

    // 3. Export CAD artifacts via mmcad
    if let Some(cad) = &manifest.cad
        && !opts.skip_cad
    {
        let cad_out_dir = opts.out_dir.join("cad");
        fs::create_dir_all(&cad_out_dir).map_err(|e| {
            CliError::io(format!("failed creating '{}': {e}", cad_out_dir.display()))
        })?;
        let source_rel = validate_safe_rel_path(&cad.source)
            .map_err(|e| CliError::unsafe_path(format!("[cad].source: {e}")))?;
        let source_abs = gadget_dir.join(&source_rel);
        let source_kind = CadSourceKind::from_path(&source_rel).ok_or_else(|| {
            CliError::invalid_manifest(format!("unsupported [cad].source '{}'", cad.source))
        })?;

        match source_kind {
            CadSourceKind::Mesh => {
                let fname = source_abs
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("model.mesh");
                let dest_rel = format!("cad/{fname}");
                let dest_abs = opts.out_dir.join(&dest_rel);
                fs::copy(&source_abs, &dest_abs).map_err(|e| {
                    CliError::io(format!("failed copying mesh '{}': {e}", source_abs.display()))
                })?;
                staged.insert(dest_rel, dest_abs);
            }
            CadSourceKind::Forma => {
                let mmcad_bin = resolve_tool_bin(
                    &cad.tool,
                    opts.mmcad_bin.as_deref(),
                    "MMCAD_BIN",
                    root,
                )?;
                let stem = source_abs
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("part");

                let render_rel = match &cad.render_png {
                    Some(raw) => Some(normalize_cad_subpath(raw)?),
                    None => None,
                };
                let draw_rel = match &cad.draw_svg {
                    Some(raw) => Some(normalize_cad_subpath(raw)?),
                    None => None,
                };

                if cad.exports.is_empty() && (render_rel.is_some() || draw_rel.is_some()) {
                    run_mmcad_eval_export(
                        &mmcad_bin,
                        cad,
                        &source_abs,
                        None,
                        render_rel.as_deref().map(|r| opts.out_dir.join(r)).as_deref(),
                        draw_rel.as_deref().map(|r| opts.out_dir.join(r)).as_deref(),
                        &mut stderr_log,
                    )?;
                } else {
                    for (idx, fmt) in cad.exports.iter().enumerate() {
                        let out_rel = format!("cad/{stem}.{fmt}");
                        let out_abs = opts.out_dir.join(&out_rel);
                        let attach_visuals = idx == 0;
                        let render_abs = if attach_visuals {
                            render_rel.as_deref().map(|r| opts.out_dir.join(r))
                        } else {
                            None
                        };
                        let draw_abs = if attach_visuals {
                            draw_rel.as_deref().map(|r| opts.out_dir.join(r))
                        } else {
                            None
                        };
                        run_mmcad_eval_export(
                            &mmcad_bin,
                            cad,
                            &source_abs,
                            Some(&out_abs),
                            render_abs.as_deref(),
                            draw_abs.as_deref(),
                            &mut stderr_log,
                        )?;
                        if !out_abs.is_file() {
                            return Err(CliError::tool_runtime(
                                &cad.tool,
                                format!("mmcad did not write expected export '{out_rel}'"),
                                None,
                            ));
                        }
                        staged.insert(out_rel, out_abs);
                    }
                }

                if let Some(rel) = render_rel {
                    let abs = opts.out_dir.join(&rel);
                    if !abs.is_file() {
                        return Err(CliError::tool_runtime(
                            &cad.tool,
                            format!("mmcad did not write expected render '{rel}'"),
                            None,
                        ));
                    }
                    staged.insert(rel, abs);
                }
                if let Some(rel) = draw_rel {
                    let abs = opts.out_dir.join(&rel);
                    if !abs.is_file() {
                        return Err(CliError::tool_runtime(
                            &cad.tool,
                            format!("mmcad did not write expected drawing '{rel}'"),
                            None,
                        ));
                    }
                    staged.insert(rel, abs);
                }
            }
        }
    }

    // 4. Run mmsim telemetry export
    if let Some(sim) = &manifest.sim
        && !opts.skip_sim
    {
        let mmsim_bin = resolve_tool_bin(
            &sim.tool,
            opts.mmsim_bin.as_deref(),
            "MMSIM_BIN",
            root,
        )?;
        let sim_out_dir = opts.out_dir.join("sim");
        fs::create_dir_all(&sim_out_dir).map_err(|e| {
            CliError::io(format!("failed creating '{}': {e}", sim_out_dir.display()))
        })?;

        let telemetry_rel = "sim/telemetry.json".to_owned();
        let telemetry_abs = opts.out_dir.join(&telemetry_rel);
        let safe_target = sanitize_filename(&sim.target);
        let wav_rel = format!("sim/{safe_target}.wav");
        let wav_abs = opts.out_dir.join(&wav_rel);

        let wants_audio = detect_sim_audio_capability(&mmsim_bin, sim, &mut stderr_log);
        let pipe_stdin = sim.pipe_cad_geometry.then(|| cad_raw_json.as_deref()).flatten();

        let args = build_mmsim_run_args(
            sim,
            &telemetry_abs,
            if wants_audio { Some(&wav_abs) } else { None },
            pipe_stdin.is_some(),
        );
        let out = run_tool_command(&mmsim_bin, &args, pipe_stdin.map(str::as_bytes))?;
        append_stderr(&mut stderr_log, &out.stderr);
        if out.exit_code != 0 {
            return Err(CliError::tool_runtime(
                &sim.tool,
                format!(
                    "`{} {}` failed with exit code {}",
                    sim.tool,
                    args.join(" "),
                    out.exit_code
                ),
                Some(JsonObject::new().field("tool_exit_code", out.exit_code).build()),
            ));
        }
        if !telemetry_abs.is_file() {
            return Err(CliError::tool_runtime(
                &sim.tool,
                "mmsim run did not emit expected sim/telemetry.json",
                None,
            ));
        }
        staged.insert(telemetry_rel, telemetry_abs);
        if wav_abs.is_file() {
            staged.insert(wav_rel, wav_abs);
        }
    }

    // 5. Hash every staged artifact
    let mut artifact_json = Vec::with_capacity(staged.len());
    let mut checksum_lines = Vec::with_capacity(staged.len() + 1);

    for (rel_path, abs_path) in &staged {
        let meta = fs::metadata(abs_path).map_err(|e| {
            CliError::io(format!("failed reading metadata for '{}': {e}", abs_path.display()))
        })?;
        let digest = sha256_file(abs_path).map_err(|e| {
            CliError::io(format!("failed hashing '{}': {e}", abs_path.display()))
        })?;
        checksum_lines.push((rel_path.clone(), digest.clone()));
        artifact_json.push(
            JsonObject::new()
                .field("path", rel_path.as_str())
                .field("bytes", meta.len())
                .field("sha256", digest)
                .build(),
        );
    }

    let bundle_manifest = JsonObject::new()
        .field("schema_version", "1.0.0")
        .field("tool", TOOL_NAME)
        .field("tool_version", TOOL_VERSION)
        .field("license", LICENSE_ID)
        .field(
            "gadget",
            JsonObject::new()
                .field("id", manifest.gadget.id.as_str())
                .field("name", manifest.gadget.name.as_str())
                .field("version", manifest.gadget.version.as_str())
                .field("status", manifest.gadget.status.as_str())
                .field("license", manifest.gadget.license.as_str())
                .build(),
        )
        .field("slicer_profile", manifest.pack.slicer_profile.clone())
        .field("checksums_enabled", manifest.pack.checksums)
        .field("artifact_count", artifact_json.len())
        .field("artifacts", artifact_json)
        .build();

    let bundle_manifest_abs = opts.out_dir.join("bundle-manifest.json");
    let mut bundle_manifest_str = bundle_manifest.to_pretty_string();
    bundle_manifest_str.push('\n');
    fs::write(&bundle_manifest_abs, &bundle_manifest_str).map_err(|e| {
        CliError::io(format!("failed writing bundle-manifest.json: {e}"))
    })?;

    let mut checksums_rel: Option<&str> = None;
    let checksums_abs = opts.out_dir.join("SHA256SUMS.txt");
    if manifest.pack.checksums {
        let bm_digest = sha256_file(&bundle_manifest_abs).map_err(|e| {
            CliError::io(format!("failed hashing bundle-manifest.json: {e}"))
        })?;
        checksum_lines.push(("bundle-manifest.json".to_owned(), bm_digest));
        checksum_lines.sort_by(|a, b| a.0.cmp(&b.0));

        let mut sums_buf = String::new();
        for (rel, digest) in &checksum_lines {
            sums_buf.push_str(&format!("{digest}  {rel}\n"));
        }
        fs::write(&checksums_abs, sums_buf).map_err(|e| {
            CliError::io(format!("failed writing SHA256SUMS.txt: {e}"))
        })?;
        checksums_rel = Some("SHA256SUMS.txt");
    }

    // 6. Optional deterministic .zip bundle archive (pure-Rust zero-dependency PKZIP)
    let mut archive_rel: Option<String> = None;
    let mut archive_bytes: Option<u64> = None;
    let mut archive_sha256: Option<String> = None;
    if let Some(ref arc_name) = manifest.pack.archive {
        let mut zip_entries: Vec<(String, PathBuf)> = staged
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        zip_entries.push(("bundle-manifest.json".to_owned(), bundle_manifest_abs.clone()));
        if manifest.pack.checksums {
            zip_entries.push(("SHA256SUMS.txt".to_owned(), checksums_abs.clone()));
        }
        zip_entries.sort_by(|a, b| a.0.cmp(&b.0));

        let archive_abs = opts.out_dir.join(arc_name);
        let written_bytes = write_deterministic_zip(&archive_abs, &zip_entries)
            .map_err(|e| CliError::io(format!("failed creating archive '{arc_name}': {e}")))?;
        let digest = sha256_file(&archive_abs).map_err(|e| {
            CliError::io(format!("failed hashing archive '{arc_name}': {e}"))
        })?;
        archive_rel = Some(arc_name.clone());
        archive_bytes = Some(written_bytes);
        archive_sha256 = Some(digest);
    }

    let mut payload_obj = JsonObject::new()
        .field("ok", true)
        .field("exit_code", EXIT_OK)
        .field("tool", TOOL_NAME)
        .field("version", TOOL_VERSION)
        .field("gadget", opts.name.as_str())
        .field("packed", true)
        .field("out_dir", opts.out_dir.display().to_string())
        .field("bundle_manifest", "bundle-manifest.json")
        .field("checksums_file", checksums_rel)
        .field("artifact_count", staged.len())
        .field(
            "artifacts",
            staged
                .keys()
                .map(|k| JsonValue::Str(k.clone()))
                .collect::<Vec<_>>(),
        );
    if let Some(ref arc) = archive_rel {
        payload_obj = payload_obj
            .field("archive", arc.as_str())
            .field("archive_bytes", archive_bytes)
            .field("archive_sha256", archive_sha256.clone());
    }
    let payload = payload_obj.build();

    let stdout = if json_mode {
        payload.to_compact_string()
    } else {
        format!(
            "Packed '{}' ({} artifacts) -> {}",
            opts.name,
            staged.len(),
            opts.out_dir.display()
        )
    };

    Ok(CliOutcome {
        exit_code: EXIT_OK,
        stdout,
        stderr: stderr_log,
    })
}

fn load_gadget_manifest(root: &Path, name: &str) -> Result<(PathBuf, GadgetManifest), CliError> {
    validate_gadget_name(name).map_err(CliError::invalid_gadget_name)?;
    let gadget_dir = root.join("gadgets").join(name);
    if !gadget_dir.is_dir() {
        return Err(CliError::unknown_gadget(name));
    }
    let manifest_path = gadget_dir.join("gadget.toml");
    if !manifest_path.is_file() {
        return Err(CliError::invalid_manifest(format!(
            "missing manifest file 'gadgets/{name}/gadget.toml'"
        )));
    }
    let content = fs::read_to_string(&manifest_path).map_err(|e| {
        CliError::io(format!(
            "failed reading '{}': {e}",
            manifest_path.display()
        ))
    })?;
    let manifest = parse_and_validate_manifest(&content)?;
    Ok((gadget_dir, manifest))
}

fn inspect_rel_file_json(gadget_dir: &Path, raw: &str) -> JsonValue {
    match validate_safe_rel_path(raw) {
        Ok(norm) => {
            let full = gadget_dir.join(&norm);
            let exists = full.exists();
            let is_file = full.is_file();
            let contained = match (gadget_dir.canonicalize(), full.canonicalize()) {
                (Ok(base), Ok(target)) => target.starts_with(&base),
                _ => !exists,
            };
            JsonObject::new()
                .field("path", raw)
                .field("normalized", norm)
                .field("safe", contained)
                .field("exists", exists)
                .field("is_file", is_file)
                .build()
        }
        Err(reason) => JsonObject::new()
            .field("path", raw)
            .field("safe", false)
            .field("exists", false)
            .field("is_file", false)
            .field("error", reason)
            .build(),
    }
}

fn build_verify_envelope(
    name: &str,
    pass: bool,
    exit_code: i32,
    elapsed_ms: u64,
    manifest_stage: JsonValue,
    cad_stage: JsonValue,
    sim_stage: JsonValue,
    violations: Vec<JsonValue>,
) -> JsonValue {
    JsonObject::new()
        .field("ok", pass)
        .field("exit_code", exit_code)
        .field("tool", TOOL_NAME)
        .field("version", TOOL_VERSION)
        .field("gadget", name)
        .field("pass", pass)
        .field("elapsed_ms", elapsed_ms)
        .field(
            "stages",
            JsonObject::new()
                .field("manifest", manifest_stage)
                .field("cad", cad_stage)
                .field("sim", sim_stage)
                .build(),
        )
        .field("violations", violations)
        .build()
}

fn manifest_stage_json(report: &ManifestIntegrityReport) -> JsonValue {
    JsonObject::new()
        .field("status", if report.pass { "passed" } else { "failed" })
        .field("pass", report.pass)
        .field("executed", true)
        .field("id_matches_dir", report.id_matches_dir)
        .field("checked_files", report.checked_files)
        .field(
            "violations",
            report
                .violations
                .iter()
                .map(|v| JsonValue::Str(v.clone()))
                .collect::<Vec<_>>(),
        )
        .build()
}

fn skipped_stage_json(reason: &str) -> JsonValue {
    JsonObject::new()
        .field("status", "skipped")
        .field("pass", true)
        .field("executed", false)
        .field("reason", reason)
        .build()
}

fn build_mmcad_verify_args(
    cad: &CadSection,
    kind: CadSourceKind,
    source_abs: &Path,
) -> Vec<String> {
    let mut args = Vec::new();
    match kind {
        CadSourceKind::Forma => {
            args.push("check".to_owned());
            args.push("--json".to_owned());
            args.push("--dialect".to_owned());
            args.push(cad.dialect.as_str().to_owned());
            args.push("--unit".to_owned());
            args.push(cad.unit.as_str().to_owned());
            if cad.scene {
                args.push("--scene".to_owned());
            }
            if cad.strict {
                args.push("--strict".to_owned());
            } else {
                args.push("--no-strict".to_owned());
            }
            if !cad.print_check {
                args.push("--no-print-check".to_owned());
            }
        }
        CadSourceKind::Mesh => {
            args.push("inspect".to_owned());
            args.push("--json".to_owned());
            args.push("--unit".to_owned());
            args.push(cad.unit.as_str().to_owned());
            if cad.strict {
                args.push("--strict".to_owned());
            } else {
                args.push("--no-strict".to_owned());
            }
            if cad.print_check {
                args.push("--print-check".to_owned());
            } else {
                args.push("--no-print-check".to_owned());
            }
        }
    }

    if let Some(w) = cad.min_wall_mm {
        args.push("--min-wall".to_owned());
        args.push(format!("{w}"));
    }
    if let Some(deg) = cad.max_overhang_deg {
        args.push("--max-overhang".to_owned());
        args.push(format!("{deg}"));
    }
    if let Some(bed) = &cad.bed_mm {
        args.push("--bed".to_owned());
        args.push(bed.clone());
    }
    args.push(source_abs.display().to_string());
    args
}

fn run_mmcad_eval_export(
    mmcad_bin: &Path,
    cad: &CadSection,
    source_abs: &Path,
    out_abs: Option<&Path>,
    render_abs: Option<&Path>,
    draw_abs: Option<&Path>,
    stderr_log: &mut String,
) -> Result<(), CliError> {
    let mut args = vec![
        "eval".to_owned(),
        "--json".to_owned(),
        "--dialect".to_owned(),
        cad.dialect.as_str().to_owned(),
        "--unit".to_owned(),
        cad.unit.as_str().to_owned(),
    ];
    if cad.scene {
        args.push("--scene".to_owned());
    }
    if cad.strict {
        args.push("--strict".to_owned());
    } else {
        args.push("--no-strict".to_owned());
    }
    if let Some(p) = out_abs {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                CliError::io(format!("failed creating '{}': {e}", parent.display()))
            })?;
        }
        args.push("--out".to_owned());
        args.push(p.display().to_string());
    }
    if let Some(p) = render_abs {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                CliError::io(format!("failed creating '{}': {e}", parent.display()))
            })?;
        }
        args.push("--render".to_owned());
        args.push(p.display().to_string());
    }
    if let Some(p) = draw_abs {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                CliError::io(format!("failed creating '{}': {e}", parent.display()))
            })?;
        }
        args.push("--draw".to_owned());
        args.push(p.display().to_string());
    }
    args.push(source_abs.display().to_string());

    let out = run_tool_command(mmcad_bin, &args, None)?;
    append_stderr(stderr_log, &out.stderr);
    if out.exit_code != 0 {
        return Err(CliError::tool_runtime(
            &cad.tool,
            format!(
                "`{} {}` failed with exit code {}",
                cad.tool,
                args.join(" "),
                out.exit_code
            ),
            Some(JsonObject::new().field("tool_exit_code", out.exit_code).build()),
        ));
    }
    Ok(())
}

fn build_mmsim_verify_args(sim: &SimSection, pipe_stdin: bool) -> Vec<String> {
    let mut args = vec![
        "verify".to_owned(),
        sim.target.clone(),
        "--json".to_owned(),
    ];
    append_mmsim_common_args(sim, pipe_stdin, &mut args);
    args
}

fn build_mmsim_run_args(
    sim: &SimSection,
    out_json: &Path,
    out_wav: Option<&Path>,
    pipe_stdin: bool,
) -> Vec<String> {
    let mut args = vec![
        "run".to_owned(),
        sim.target.clone(),
        "--json".to_owned(),
    ];
    append_mmsim_common_args(sim, pipe_stdin, &mut args);
    args.push("--out-json".to_owned());
    args.push(out_json.display().to_string());
    if let Some(wav) = out_wav {
        args.push("--out-wav".to_owned());
        args.push(wav.display().to_string());
    }
    args
}

fn append_mmsim_common_args(sim: &SimSection, pipe_stdin: bool, args: &mut Vec<String>) {
    if let Some(dur) = sim.duration_s {
        args.push("--duration".to_owned());
        args.push(format!("{dur}"));
    }
    if let Some(sr) = sim.sample_rate_hz {
        args.push("--sample-rate".to_owned());
        args.push(sr.to_string());
    }
    if let Some(preset) = &sim.preset {
        args.push("--param".to_owned());
        args.push(format!("preset={preset}"));
    }
    if let Some(scenario) = &sim.scenario {
        args.push("--param".to_owned());
        args.push(format!("scenario={scenario}"));
    }
    for (k, v) in &sim.params {
        args.push("--param".to_owned());
        args.push(format!("{k}={}", v.to_cli_string()));
    }
    if pipe_stdin {
        args.push("--params-json".to_owned());
        args.push("-".to_owned());
    }
}

fn detect_sim_audio_capability(
    mmsim_bin: &Path,
    sim: &SimSection,
    stderr_log: &mut String,
) -> bool {
    let args = vec![
        "schema".to_owned(),
        sim.target.clone(),
        "--json".to_owned(),
    ];
    if let Ok(out) = run_tool_command(mmsim_bin, &args, None) {
        append_stderr(stderr_log, &out.stderr);
        if out.exit_code == 0
            && let Ok(parsed) = parse_json(&out.stdout)
        {
            let caps = parsed
                .get("simulation")
                .and_then(|s| s.get("capabilities"))
                .or_else(|| parsed.get("capabilities"));
            if let Some(arr) = caps.and_then(JsonValue::as_array) {
                return arr.iter().any(|v| v.as_str() == Some("audio"));
            }
        }
    }
    sim.sample_rate_hz.is_some() || sim.target == "rubber-band"
}

fn normalize_cad_subpath(raw: &str) -> Result<String, CliError> {
    let norm = validate_safe_rel_path(raw)
        .map_err(|e| CliError::unsafe_path(format!("unsafe CAD output path '{raw}': {e}")))?;
    let trimmed = norm.strip_prefix("cad/").unwrap_or(&norm);
    Ok(format!("cad/{trimmed}"))
}

fn validate_out_dir_safe(
    root: &Path,
    gadget_dir: &Path,
    out_dir: &Path,
) -> Result<(), CliError> {
    let raw = out_dir.to_string_lossy();
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(CliError::unsafe_path("--out directory path must not be empty"));
    }
    let cwd = std::env::current_dir()
        .map_err(|e| CliError::io(format!("failed reading cwd: {e}")))?;
    let abs_out = normalize_lexical(if out_dir.is_absolute() {
        out_dir.to_path_buf()
    } else {
        cwd.join(out_dir)
    });
    if abs_out.parent().is_none() {
        return Err(CliError::unsafe_path("--out must not point to filesystem root"));
    }

    let abs_root = normalize_lexical(root.canonicalize().unwrap_or_else(|_| root.to_path_buf()));
    let abs_gadget = normalize_lexical(
        gadget_dir
            .canonicalize()
            .unwrap_or_else(|_| gadget_dir.to_path_buf()),
    );
    let check_out = normalize_lexical(out_dir.canonicalize().unwrap_or(abs_out));

    if check_out == abs_root || check_out == abs_gadget || abs_gadget.starts_with(&check_out) {
        return Err(CliError::unsafe_path(format!(
            "--out '{}' must not target the workspace root, gadget directory, or an ancestor of the gadget directory",
            out_dir.display()
        )));
    }
    Ok(())
}

fn normalize_lexical(path: PathBuf) -> PathBuf {
    let mut stack = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    stack.last(),
                    None | Some(Component::RootDir) | Some(Component::Prefix(_))
                ) {
                    stack.pop();
                }
            }
            other => stack.push(other),
        }
    }
    stack.iter().collect()
}

fn sanitize_filename(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "sim".to_owned()
    } else {
        s
    }
}

fn title_from_kebab(kebab: &str) -> String {
    kebab
        .split('-')
        .filter(|s| !s.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let mut out = String::new();
                    out.extend(first.to_uppercase());
                    out.push_str(chars.as_str());
                    out
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn append_stderr(dst: &mut String, src: &str) {
    if !src.is_empty() {
        dst.push_str(src);
        if !src.ends_with('\n') {
            dst.push('\n');
        }
    }
}

fn evaluate_cad_report_pass(exit_code: i32, parsed: &JsonValue) -> bool {
    let ok_flag = parsed.get("ok").and_then(JsonValue::as_bool);
    let pass_flag = parsed.get("pass").and_then(JsonValue::as_bool);
    let pc_pass_flag = parsed
        .get("print_check")
        .and_then(|pc| pc.get("pass"))
        .and_then(JsonValue::as_bool);
    let dfm_pass_flag = parsed
        .get("dfm")
        .and_then(|d| d.get("pass"))
        .and_then(JsonValue::as_bool);

    exit_code == 0
        && ok_flag != Some(false)
        && pass_flag != Some(false)
        && pc_pass_flag != Some(false)
        && dfm_pass_flag != Some(false)
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max_len).collect();
        out.push_str("...");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluate_cad_report_accepts_print_check_and_dfm_pass_keys() {
        let pc_pass = parse_json(r#"{"ok":true,"print_check":{"pass":true}}"#).unwrap();
        assert!(evaluate_cad_report_pass(0, &pc_pass));

        let pc_fail = parse_json(r#"{"ok":true,"print_check":{"pass":false}}"#).unwrap();
        assert!(!evaluate_cad_report_pass(0, &pc_fail));

        let dfm_pass = parse_json(r#"{"ok":true,"dfm":{"pass":true}}"#).unwrap();
        assert!(evaluate_cad_report_pass(0, &dfm_pass));

        let dfm_fail = parse_json(r#"{"ok":true,"dfm":{"pass":false}}"#).unwrap();
        assert!(!evaluate_cad_report_pass(0, &dfm_fail));

        assert!(!evaluate_cad_report_pass(2, &dfm_pass));
    }
}
