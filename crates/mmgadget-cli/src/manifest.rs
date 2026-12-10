//! Declarative `gadget.toml` manifest model, schema validation, and safe path checks.

use std::collections::HashSet;
use std::path::{Component, Path};

use crate::error::CliError;
use crate::json::{JsonObject, JsonValue};
use crate::toml_subset::{TomlDoc, TomlValue, parse_toml};

/// Allowed `[gadget].status` lifecycle states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GadgetStatus {
    Concept,
    Prototype,
    Verified,
    Released,
}

impl GadgetStatus {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "concept" => Some(Self::Concept),
            "prototype" => Some(Self::Prototype),
            "verified" => Some(Self::Verified),
            "released" => Some(Self::Released),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Concept => "concept",
            Self::Prototype => "prototype",
            Self::Verified => "verified",
            Self::Released => "released",
        }
    }
}

/// Allowed `[cad].dialect` modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CadDialect {
    Pipe,
    Compact,
}

impl CadDialect {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pipe" => Some(Self::Pipe),
            "compact" => Some(Self::Compact),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pipe => "pipe",
            Self::Compact => "compact",
        }
    }
}

/// Allowed `[cad].unit` modeling length units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CadUnit {
    Mm,
    Cm,
    M,
    In,
}

impl CadUnit {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "mm" => Some(Self::Mm),
            "cm" => Some(Self::Cm),
            "m" => Some(Self::M),
            "in" => Some(Self::In),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::In => "in",
        }
    }
}

/// Classification of `[cad].source` input format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CadSourceKind {
    Forma,
    Mesh,
}

impl CadSourceKind {
    pub fn from_path(path: &str) -> Option<Self> {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".forma") || lower.ends_with(".fdsl") {
            Some(Self::Forma)
        } else if lower.ends_with(".glb")
            || lower.ends_with(".stl")
            || lower.ends_with(".obj")
            || lower.ends_with(".3mf")
        {
            Some(Self::Mesh)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Forma => "forma",
            Self::Mesh => "mesh",
        }
    }
}

/// Allowed simulation parameter overrides inside `[sim.params]`.
#[derive(Clone, Debug, PartialEq)]
pub enum SimParamValue {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

impl SimParamValue {
    pub fn to_cli_string(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Int(i) => i.to_string(),
            Self::Float(f) => format!("{f}"),
            Self::Bool(b) => b.to_string(),
        }
    }

    pub fn to_json_value(&self) -> JsonValue {
        match self {
            Self::Str(s) => JsonValue::Str(s.clone()),
            Self::Int(i) => JsonValue::Int(*i),
            Self::Float(f) => JsonValue::from(*f),
            Self::Bool(b) => JsonValue::Bool(*b),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GadgetSection {
    pub id: String,
    pub name: String,
    pub version: String,
    pub summary: String,
    pub status: GadgetStatus,
    pub license: String,
    pub tags: Vec<String>,
    pub docs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CadSection {
    pub tool: String,
    pub source: String,
    pub dialect: CadDialect,
    pub unit: CadUnit,
    pub scene: bool,
    pub strict: bool,
    pub print_check: bool,
    pub min_wall_mm: Option<f64>,
    pub max_overhang_deg: Option<f64>,
    pub bed_mm: Option<String>,
    pub exports: Vec<String>,
    pub render_png: Option<String>,
    pub draw_svg: Option<String>,
    pub plates: Vec<String>,
    pub plate_previews: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SimSection {
    pub tool: String,
    pub target: String,
    pub preset: Option<String>,
    pub scenario: Option<String>,
    pub duration_s: Option<f64>,
    pub sample_rate_hz: Option<u32>,
    pub pipe_cad_geometry: bool,
    pub params: Vec<(String, SimParamValue)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PackSection {
    pub include: Vec<String>,
    pub slicer_profile: Option<String>,
    pub checksums: bool,
    pub archive: Option<String>,
}

impl Default for PackSection {
    fn default() -> Self {
        Self {
            include: Vec::new(),
            slicer_profile: None,
            checksums: true,
            archive: None,
        }
    }
}

/// Complete validated representation of `gadgets/<name>/gadget.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct GadgetManifest {
    pub gadget: GadgetSection,
    pub cad: Option<CadSection>,
    pub sim: Option<SimSection>,
    pub pack: PackSection,
}

/// Integrity verification result for declared manifest paths and directory identity.
#[derive(Clone, Debug)]
pub struct ManifestIntegrityReport {
    pub pass: bool,
    pub id_matches_dir: bool,
    pub checked_files: usize,
    pub violations: Vec<String>,
}

impl ManifestIntegrityReport {
    pub fn to_json_value(&self) -> JsonValue {
        JsonObject::new()
            .field("pass", self.pass)
            .field("id_matches_dir", self.id_matches_dir)
            .field("checked_files", self.checked_files)
            .field(
                "violations",
                self.violations
                    .iter()
                    .map(|v| JsonValue::Str(v.clone()))
                    .collect::<Vec<_>>(),
            )
            .build()
    }
}

/// Validates lowercase kebab-case gadget ID (`[a-z0-9-]+`).
pub fn validate_gadget_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("gadget name must not be empty".to_owned());
    }
    if name == "." || name == ".." || name.contains('/') || name.contains('\\') {
        return Err(format!(
            "gadget name '{name}' must not contain path separators or traversal"
        ));
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit() {
        return Err(format!(
            "gadget name '{name}' must start with a lowercase ASCII letter or digit"
        ));
    }
    if !bytes[bytes.len() - 1].is_ascii_lowercase() && !bytes[bytes.len() - 1].is_ascii_digit() {
        return Err(format!(
            "gadget name '{name}' must end with a lowercase ASCII letter or digit"
        ));
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(format!(
            "gadget name '{name}' must be lowercase kebab-case ([a-z0-9-]+)"
        ));
    }
    Ok(())
}

/// Validates semver string (`MAJOR.MINOR.PATCH` with optional `-prerelease`/`+build`).
pub fn validate_semver(v: &str) -> bool {
    let main_and_build: Vec<&str> = v.splitn(2, '+').collect();
    let core_and_pre: Vec<&str> = main_and_build[0].splitn(2, '-').collect();
    let parts: Vec<&str> = core_and_pre[0].split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Validates printer bed dimensions (`WxDxH` in mm, e.g. `256x256x256`).
pub fn validate_bed_mm(raw: &str) -> bool {
    let parts: Vec<&str> = raw.split(['x', 'X']).collect();
    if parts.len() != 3 {
        return false;
    }
    parts
        .iter()
        .all(|p| matches!(p.trim().parse::<f64>(), Ok(v) if v.is_finite() && v > 0.0))
}

/// Ensures a manifest relative path stays strictly inside the gadget directory.
pub fn validate_safe_rel_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("path must not be empty".to_owned());
    }
    if raw.contains('\0') {
        return Err("path contains NUL byte".to_owned());
    }
    if raw.contains('\\') {
        return Err(format!("path '{raw}' must use '/' separators only"));
    }
    if raw.starts_with('/') || Path::new(raw).is_absolute() {
        return Err(format!("absolute path '{raw}' is forbidden"));
    }
    let mut normalized = Vec::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => {
                let s = seg
                    .to_str()
                    .ok_or_else(|| format!("non-UTF-8 path segment in '{raw}'"))?;
                normalized.push(s);
            }
            Component::ParentDir => {
                return Err(format!("parent traversal '..' is forbidden in '{raw}'"));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!("non-relative path '{raw}' is forbidden"));
            }
        }
    }
    if normalized.is_empty() {
        return Err(format!("path '{raw}' resolves to empty directory reference"));
    }
    Ok(normalized.join("/"))
}

/// Parses and strictly schema-validates `gadget.toml`.
pub fn parse_and_validate_manifest(src: &str) -> Result<GadgetManifest, CliError> {
    let doc = parse_toml(src)
        .map_err(|e| CliError::invalid_manifest(format!("TOML parse error: {e}")))?;

    for (sec_name, _) in &doc.sections {
        match sec_name.as_str() {
            "" => {
                return Err(CliError::invalid_manifest(
                    "top-level keys outside a [section] are not allowed in gadget.toml",
                ));
            }
            "gadget" | "cad" | "sim" | "sim.params" | "pack" => {}
            other => {
                return Err(CliError::invalid_manifest(format!(
                    "unknown section [{other}] in gadget.toml"
                )));
            }
        }
    }

    let gadget = parse_gadget_section(&doc)?;
    let cad = parse_cad_section(&doc)?;
    let sim = parse_sim_section(&doc)?;
    let pack = parse_pack_section(&doc)?;

    if let Some(s) = &sim
        && s.pipe_cad_geometry
        && cad.is_none()
    {
        return Err(CliError::invalid_manifest(
            "[sim].pipe_cad_geometry = true requires a [cad] section",
        ));
    }

    Ok(GadgetManifest {
        gadget,
        cad,
        sim,
        pack,
    })
}

fn parse_gadget_section(doc: &TomlDoc) -> Result<GadgetSection, CliError> {
    let entries = doc
        .section("gadget")
        .ok_or_else(|| CliError::invalid_manifest("missing required [gadget] section"))?;

    const ALLOWED: &[&str] = &[
        "id", "name", "version", "summary", "status", "license", "tags", "docs",
    ];
    reject_unknown_keys("gadget", entries, ALLOWED)?;

    let id = req_string("gadget", entries, "id")?;
    validate_gadget_name(&id).map_err(|e| CliError::invalid_manifest(format!("[gadget].id: {e}")))?;

    let name = req_nonempty_string("gadget", entries, "name")?;
    let version = req_nonempty_string("gadget", entries, "version")?;
    if !validate_semver(&version) {
        return Err(CliError::invalid_manifest(format!(
            "[gadget].version '{version}' must be semver (e.g. \"0.1.0\")"
        )));
    }
    let summary = req_nonempty_string("gadget", entries, "summary")?;
    let status_raw = req_string("gadget", entries, "status")?;
    let status = GadgetStatus::parse(&status_raw).ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[gadget].status '{status_raw}' must be one of: concept, prototype, verified, released"
        ))
    })?;
    let license = req_nonempty_string("gadget", entries, "license")?;
    let tags = opt_string_array("gadget", entries, "tags")?.unwrap_or_default();
    let docs = opt_string_array("gadget", entries, "docs")?.unwrap_or_default();

    Ok(GadgetSection {
        id,
        name,
        version,
        summary,
        status,
        license,
        tags,
        docs,
    })
}

fn parse_cad_section(doc: &TomlDoc) -> Result<Option<CadSection>, CliError> {
    let Some(entries) = doc.section("cad") else {
        return Ok(None);
    };

    const ALLOWED: &[&str] = &[
        "tool",
        "source",
        "dialect",
        "unit",
        "scene",
        "strict",
        "print_check",
        "min_wall_mm",
        "max_overhang_deg",
        "bed_mm",
        "exports",
        "render_png",
        "draw_svg",
        "plates",
        "plate_previews",
    ];
    reject_unknown_keys("cad", entries, ALLOWED)?;

    let tool = opt_nonempty_string("cad", entries, "tool")?.unwrap_or_else(|| "mmcad".to_owned());
    let source = req_nonempty_string("cad", entries, "source")?;
    if CadSourceKind::from_path(&source).is_none() {
        return Err(CliError::invalid_manifest(format!(
            "[cad].source '{source}' must end with .forma, .fdsl, .glb, .stl, .obj, or .3mf"
        )));
    }

    let dialect_raw =
        opt_nonempty_string("cad", entries, "dialect")?.unwrap_or_else(|| "pipe".to_owned());
    let dialect = CadDialect::parse(&dialect_raw).ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[cad].dialect '{dialect_raw}' must be 'pipe' or 'compact'"
        ))
    })?;

    let unit_raw =
        opt_nonempty_string("cad", entries, "unit")?.unwrap_or_else(|| "mm".to_owned());
    let unit = CadUnit::parse(&unit_raw).ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[cad].unit '{unit_raw}' must be one of: mm, cm, m, in"
        ))
    })?;

    let scene = opt_bool("cad", entries, "scene")?.unwrap_or(false);
    let strict = opt_bool("cad", entries, "strict")?.unwrap_or(true);
    let print_check = opt_bool("cad", entries, "print_check")?.unwrap_or(true);

    let min_wall_mm = opt_number("cad", entries, "min_wall_mm")?;
    if let Some(v) = min_wall_mm
        && (!v.is_finite() || v <= 0.0)
    {
        return Err(CliError::invalid_manifest(
            "[cad].min_wall_mm must be a positive finite number",
        ));
    }

    let max_overhang_deg = opt_number("cad", entries, "max_overhang_deg")?;
    if let Some(v) = max_overhang_deg
        && (!v.is_finite() || v <= 0.0 || v >= 90.0)
    {
        return Err(CliError::invalid_manifest(
            "[cad].max_overhang_deg must satisfy 0 < deg < 90",
        ));
    }

    let bed_mm = opt_nonempty_string("cad", entries, "bed_mm")?;
    if let Some(ref bed) = bed_mm
        && !validate_bed_mm(bed)
    {
        return Err(CliError::invalid_manifest(format!(
            "[cad].bed_mm '{bed}' must match WxDxH with positive numbers (e.g. \"256x256x256\")"
        )));
    }

    let exports = opt_string_array("cad", entries, "exports")?.unwrap_or_default();
    for fmt in &exports {
        if !matches!(fmt.as_str(), "3mf" | "stl" | "step" | "glb") {
            return Err(CliError::invalid_manifest(format!(
                "[cad].exports format '{fmt}' must be one of: 3mf, stl, step, glb"
            )));
        }
    }

    let render_png = opt_bool_or_path("cad", entries, "render_png", "preview.png")?;
    let draw_svg = opt_bool_or_path("cad", entries, "draw_svg", "blueprint.svg")?;

    let plates = opt_string_array("cad", entries, "plates")?.unwrap_or_default();
    for p in &plates {
        if !p.to_ascii_lowercase().ends_with(".3mf") {
            return Err(CliError::invalid_manifest(format!(
                "[cad].plates entry '{p}' must end with .3mf"
            )));
        }
    }
    let plate_previews = opt_string_array("cad", entries, "plate_previews")?.unwrap_or_default();
    for p in &plate_previews {
        if !p.to_ascii_lowercase().ends_with(".png") {
            return Err(CliError::invalid_manifest(format!(
                "[cad].plate_previews entry '{p}' must end with .png"
            )));
        }
    }

    Ok(Some(CadSection {
        tool,
        source,
        dialect,
        unit,
        scene,
        strict,
        print_check,
        min_wall_mm,
        max_overhang_deg,
        bed_mm,
        exports,
        render_png,
        draw_svg,
        plates,
        plate_previews,
    }))
}

fn parse_sim_section(doc: &TomlDoc) -> Result<Option<SimSection>, CliError> {
    let sim_entries = doc.section("sim");
    let param_entries = doc.section("sim.params");

    if sim_entries.is_none() {
        if param_entries.is_some() {
            return Err(CliError::invalid_manifest(
                "[sim.params] requires a [sim] section",
            ));
        }
        return Ok(None);
    }
    let entries = sim_entries.unwrap();

    const ALLOWED: &[&str] = &[
        "tool",
        "target",
        "preset",
        "scenario",
        "duration_s",
        "sample_rate_hz",
        "pipe_cad_geometry",
        "params",
    ];
    reject_unknown_keys("sim", entries, ALLOWED)?;

    let tool = opt_nonempty_string("sim", entries, "tool")?.unwrap_or_else(|| "mmsim".to_owned());
    let target = req_nonempty_string("sim", entries, "target")?;
    let preset = opt_nonempty_string("sim", entries, "preset")?;
    let scenario = opt_nonempty_string("sim", entries, "scenario")?;

    let duration_s = opt_number("sim", entries, "duration_s")?;
    if let Some(d) = duration_s
        && (!d.is_finite() || d <= 0.0)
    {
        return Err(CliError::invalid_manifest(
            "[sim].duration_s must be a positive finite number",
        ));
    }

    let sample_rate_hz = opt_pos_u32("sim", entries, "sample_rate_hz")?;
    let pipe_cad_geometry = opt_bool("sim", entries, "pipe_cad_geometry")?.unwrap_or(false);

    let inline_params = find_entry(entries, "params");
    if inline_params.is_some() && param_entries.is_some() {
        return Err(CliError::invalid_manifest(
            "cannot specify both [sim].params inline table and [sim.params] section",
        ));
    }

    let mut params = Vec::new();
    if let Some(val) = inline_params {
        let tbl = val.as_table().ok_or_else(|| {
            CliError::invalid_manifest("[sim].params must be an inline table")
        })?;
        for (k, v) in tbl {
            params.push((k.clone(), parse_sim_param_value(k, v)?));
        }
    } else if let Some(tbl) = param_entries {
        for (k, v) in tbl {
            params.push((k.clone(), parse_sim_param_value(k, v)?));
        }
    }

    Ok(Some(SimSection {
        tool,
        target,
        preset,
        scenario,
        duration_s,
        sample_rate_hz,
        pipe_cad_geometry,
        params,
    }))
}

fn parse_sim_param_value(key: &str, val: &TomlValue) -> Result<SimParamValue, CliError> {
    if key.trim().is_empty() || key.contains('=') {
        return Err(CliError::invalid_manifest(format!(
            "[sim.params] invalid parameter key '{key}'"
        )));
    }
    match val {
        TomlValue::Str(s) => Ok(SimParamValue::Str(s.clone())),
        TomlValue::Int(i) => Ok(SimParamValue::Int(*i)),
        TomlValue::Float(f) if f.is_finite() => Ok(SimParamValue::Float(*f)),
        TomlValue::Bool(b) => Ok(SimParamValue::Bool(*b)),
        other => Err(CliError::invalid_manifest(format!(
            "[sim.params].{key} has unsupported type '{}' (expected string, integer, float, or boolean)",
            other.type_name()
        ))),
    }
}

fn parse_pack_section(doc: &TomlDoc) -> Result<PackSection, CliError> {
    let Some(entries) = doc.section("pack") else {
        return Ok(PackSection::default());
    };

    const ALLOWED: &[&str] = &["include", "slicer_profile", "checksums", "archive"];
    reject_unknown_keys("pack", entries, ALLOWED)?;

    let include = opt_string_array("pack", entries, "include")?.unwrap_or_default();
    let slicer_profile = opt_nonempty_string("pack", entries, "slicer_profile")?;
    let checksums = opt_bool("pack", entries, "checksums")?.unwrap_or(true);
    let archive = opt_nonempty_string("pack", entries, "archive")?;
    if let Some(ref arc) = archive {
        let norm = validate_safe_rel_path(arc)
            .map_err(|e| CliError::invalid_manifest(format!("[pack].archive: {e}")))?;
        if norm.contains('/') || !norm.to_ascii_lowercase().ends_with(".zip") {
            return Err(CliError::invalid_manifest(format!(
                "[pack].archive '{arc}' must be a single .zip filename without path separators"
            )));
        }
    }

    Ok(PackSection {
        include,
        slicer_profile,
        checksums,
        archive,
    })
}

/// Checks relative path safety, `id` equality, file existence, and symlink containment.
pub fn check_manifest_integrity(
    gadget_dir: &Path,
    dir_name: &str,
    manifest: &GadgetManifest,
) -> ManifestIntegrityReport {
    let mut violations = Vec::new();
    let mut checked_files = 0usize;

    let id_matches_dir = manifest.gadget.id == dir_name;
    if !id_matches_dir {
        violations.push(format!(
            "[gadget].id '{}' does not match directory name '{}'",
            manifest.gadget.id, dir_name
        ));
    }

    let canon_dir = gadget_dir.canonicalize().ok();
    let mut seen_paths = HashSet::new();

    for doc in &manifest.gadget.docs {
        checked_files += 1;
        check_existing_rel_file(
            "gadget.docs",
            doc,
            gadget_dir,
            canon_dir.as_deref(),
            &mut seen_paths,
            &mut violations,
        );
    }

    if let Some(cad) = &manifest.cad {
        checked_files += 1;
        check_existing_rel_file(
            "cad.source",
            &cad.source,
            gadget_dir,
            canon_dir.as_deref(),
            &mut seen_paths,
            &mut violations,
        );
        if let Some(render) = &cad.render_png
            && let Err(e) = validate_safe_rel_path(render)
        {
            violations.push(format!("cad.render_png: {e}"));
        }
        if let Some(draw) = &cad.draw_svg
            && let Err(e) = validate_safe_rel_path(draw)
        {
            violations.push(format!("cad.draw_svg: {e}"));
        }
        for plate in &cad.plates {
            checked_files += 1;
            check_existing_rel_file(
                "cad.plates",
                plate,
                gadget_dir,
                canon_dir.as_deref(),
                &mut seen_paths,
                &mut violations,
            );
        }
        for preview in &cad.plate_previews {
            checked_files += 1;
            check_existing_rel_file(
                "cad.plate_previews",
                preview,
                gadget_dir,
                canon_dir.as_deref(),
                &mut seen_paths,
                &mut violations,
            );
        }
    }

    for inc in &manifest.pack.include {
        checked_files += 1;
        check_existing_rel_file(
            "pack.include",
            inc,
            gadget_dir,
            canon_dir.as_deref(),
            &mut seen_paths,
            &mut violations,
        );
    }

    ManifestIntegrityReport {
        pass: violations.is_empty(),
        id_matches_dir,
        checked_files,
        violations,
    }
}

fn check_existing_rel_file(
    field: &str,
    raw: &str,
    gadget_dir: &Path,
    canon_dir: Option<&Path>,
    _seen: &mut HashSet<String>,
    violations: &mut Vec<String>,
) {
    let rel = match validate_safe_rel_path(raw) {
        Ok(norm) => norm,
        Err(e) => {
            violations.push(format!("{field}: {e}"));
            return;
        }
    };
    let full = gadget_dir.join(&rel);
    if !full.exists() {
        violations.push(format!("{field}: declared file '{rel}' does not exist"));
        return;
    }
    if !full.is_file() {
        violations.push(format!("{field}: declared path '{rel}' is not a regular file"));
        return;
    }
    if let (Some(base), Ok(target)) = (canon_dir, full.canonicalize())
        && !target.starts_with(base)
    {
        violations.push(format!(
            "{field}: declared path '{rel}' resolves outside gadget directory"
        ));
    }
}

fn find_entry<'a>(entries: &'a [(String, TomlValue)], key: &str) -> Option<&'a TomlValue> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn reject_unknown_keys(
    section: &str,
    entries: &[(String, TomlValue)],
    allowed: &[&str],
) -> Result<(), CliError> {
    for (k, _) in entries {
        if !allowed.contains(&k.as_str()) {
            return Err(CliError::invalid_manifest(format!(
                "unknown key '{k}' in [{section}]"
            )));
        }
    }
    Ok(())
}

fn req_string(sec: &str, entries: &[(String, TomlValue)], key: &str) -> Result<String, CliError> {
    let val = find_entry(entries, key)
        .ok_or_else(|| CliError::invalid_manifest(format!("[{sec}] missing required key '{key}'")))?;
    val.as_str().map(str::to_owned).ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[{sec}].{key} must be a string, got {}",
            val.type_name()
        ))
    })
}

fn req_nonempty_string(
    sec: &str,
    entries: &[(String, TomlValue)],
    key: &str,
) -> Result<String, CliError> {
    let s = req_string(sec, entries, key)?;
    if s.trim().is_empty() {
        return Err(CliError::invalid_manifest(format!(
            "[{sec}].{key} must not be empty"
        )));
    }
    Ok(s)
}

fn opt_nonempty_string(
    sec: &str,
    entries: &[(String, TomlValue)],
    key: &str,
) -> Result<Option<String>, CliError> {
    let Some(val) = find_entry(entries, key) else {
        return Ok(None);
    };
    let s = val.as_str().ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[{sec}].{key} must be a string, got {}",
            val.type_name()
        ))
    })?;
    if s.trim().is_empty() {
        return Err(CliError::invalid_manifest(format!(
            "[{sec}].{key} must not be empty"
        )));
    }
    Ok(Some(s.to_owned()))
}

fn opt_bool(
    sec: &str,
    entries: &[(String, TomlValue)],
    key: &str,
) -> Result<Option<bool>, CliError> {
    let Some(val) = find_entry(entries, key) else {
        return Ok(None);
    };
    val.as_bool().map(Some).ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[{sec}].{key} must be a boolean, got {}",
            val.type_name()
        ))
    })
}

fn opt_number(
    sec: &str,
    entries: &[(String, TomlValue)],
    key: &str,
) -> Result<Option<f64>, CliError> {
    let Some(val) = find_entry(entries, key) else {
        return Ok(None);
    };
    val.as_f64().map(Some).ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[{sec}].{key} must be a number, got {}",
            val.type_name()
        ))
    })
}

fn opt_pos_u32(
    sec: &str,
    entries: &[(String, TomlValue)],
    key: &str,
) -> Result<Option<u32>, CliError> {
    let Some(val) = find_entry(entries, key) else {
        return Ok(None);
    };
    let i = val.as_i64().ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[{sec}].{key} must be an integer, got {}",
            val.type_name()
        ))
    })?;
    if i <= 0 || i > u32::MAX as i64 {
        return Err(CliError::invalid_manifest(format!(
            "[{sec}].{key} must be a positive 32-bit integer"
        )));
    }
    Ok(Some(i as u32))
}

fn opt_string_array(
    sec: &str,
    entries: &[(String, TomlValue)],
    key: &str,
) -> Result<Option<Vec<String>>, CliError> {
    let Some(val) = find_entry(entries, key) else {
        return Ok(None);
    };
    let items = val.as_array().ok_or_else(|| {
        CliError::invalid_manifest(format!(
            "[{sec}].{key} must be an array of strings, got {}",
            val.type_name()
        ))
    })?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let s = item.as_str().ok_or_else(|| {
            CliError::invalid_manifest(format!(
                "[{sec}].{key}[{idx}] must be a string, got {}",
                item.type_name()
            ))
        })?;
        out.push(s.to_owned());
    }
    Ok(Some(out))
}

fn opt_bool_or_path(
    sec: &str,
    entries: &[(String, TomlValue)],
    key: &str,
    default_filename: &str,
) -> Result<Option<String>, CliError> {
    let Some(val) = find_entry(entries, key) else {
        return Ok(None);
    };
    match val {
        TomlValue::Bool(true) => Ok(Some(default_filename.to_owned())),
        TomlValue::Bool(false) => Ok(None),
        TomlValue::Str(s) => {
            if s.trim().is_empty() {
                Err(CliError::invalid_manifest(format!(
                    "[{sec}].{key} string must not be empty"
                )))
            } else {
                Ok(Some(s.clone()))
            }
        }
        other => Err(CliError::invalid_manifest(format!(
            "[{sec}].{key} must be a boolean or string path, got {}",
            other.type_name()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_full_manifest_and_bool_or_string_outputs() {
        let toml = r#"
[gadget]
id = "elastic-clip"
name = "Elastic Clip"
version = "0.2.1"
summary = "Printable tension clip"
status = "prototype"
license = "MIT"
tags = ["mechanism", "3d-print"]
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
render_png = true
draw_svg = "cad/blueprint.svg"

[sim]
target = "rubber-band"
preset = "thin_stationery"
scenario = "pluck"
duration_s = 0.25
sample_rate_hz = 48000
pipe_cad_geometry = true

[sim.params]
tension = 1.25

[pack]
include = ["README.md"]
slicer_profile = "bambu-pla-0.20"
checksums = true
"#;
        let m = parse_and_validate_manifest(toml).expect("manifest valid");
        let cad = m.cad.unwrap();
        assert_eq!(cad.render_png.as_deref(), Some("preview.png"));
        assert_eq!(cad.draw_svg.as_deref(), Some("cad/blueprint.svg"));
        let sim = m.sim.unwrap();
        assert!(sim.pipe_cad_geometry);
        assert_eq!(sim.params.len(), 1);
    }

    #[test]
    fn rejects_invalid_names_paths_and_schema_fields() {
        assert!(validate_gadget_name("ok-gadget-1").is_ok());
        assert!(validate_gadget_name("../bad").is_err());
        assert!(validate_gadget_name("BadCase").is_err());
        assert!(validate_gadget_name("-lead").is_err());
        assert!(validate_safe_rel_path("../secret.txt").is_err());
        assert!(validate_safe_rel_path("/etc/passwd").is_err());
        assert!(validate_safe_rel_path("cad\\part.forma").is_err());
        assert_eq!(
            validate_safe_rel_path("./cad/part.forma").unwrap(),
            "cad/part.forma"
        );
    }

    #[test]
    fn rejects_pipe_cad_without_cad_section_and_bad_overhang() {
        let bad_pipe = r#"
[gadget]
id = "g1"
name = "G1"
version = "0.1.0"
summary = "s"
status = "concept"
license = "MIT"

[sim]
target = "rubber-band"
pipe_cad_geometry = true
"#;
        assert!(parse_and_validate_manifest(bad_pipe).is_err());

        let bad_deg = r#"
[gadget]
id = "g1"
name = "G1"
version = "0.1.0"
summary = "s"
status = "concept"
license = "MIT"

[cad]
source = "cad/part.forma"
max_overhang_deg = 95
"#;
        assert!(parse_and_validate_manifest(bad_deg).is_err());
    }
}
