//! Pure-Rust core for the LeRobot SO-101 dual-arm digital twin.
//!
//! Strictly free of Bevy and filesystem (`std::fs`) dependencies so all BOM
//! validation, 12V/5V electrical safety simulation, and 6-DOF URDF kinematics
//! run identically in native unit tests and single-threaded WASM.

pub mod bom;
pub mod bom_assets;
pub mod kinematics;
pub mod picking;
pub mod scenarios;

/// Embedded default zero-base BOM + electrical pin ratings (`bom/so101_pro.toml`).
pub const DEFAULT_BOM_TOML: &str = include_str!("../../../../bom/so101_pro.toml");

/// Embedded default safety scenarios.
pub const SCENARIO_POWER_MISMATCH_TOML: &str =
    include_str!("../../../../scenarios/power_mismatch.toml");
pub const SCENARIO_BROWNOUT_TOML: &str = include_str!("../../../../scenarios/brownout.toml");
pub const SCENARIO_SERVO5_BUS_TOML: &str = include_str!("../../../../scenarios/servo5_bus.toml");

/// Embedded first-power-on safety checklist (English primary).
pub const CHECKLIST_EN_MD: &str = include_str!("../../../../scenarios/checklist.md");

/// Parses the bundled default BOM and all three safety scenarios.
pub fn load_default_bundle() -> Result<(bom::BomDocument, Vec<scenarios::ScenarioDoc>), String> {
    let bom_doc = bom::parse_bom_str(DEFAULT_BOM_TOML).map_err(|e| e.to_string())?;
    let scenarios = vec![
        scenarios::parse_scenario_str(SCENARIO_POWER_MISMATCH_TOML).map_err(|e| e.to_string())?,
        scenarios::parse_scenario_str(SCENARIO_BROWNOUT_TOML).map_err(|e| e.to_string())?,
        scenarios::parse_scenario_str(SCENARIO_SERVO5_BUS_TOML).map_err(|e| e.to_string())?,
    ];
    Ok((bom_doc, scenarios))
}

/// Interactive checklist item parsed from `scenarios/checklist.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChecklistItem {
    pub section: String,
    pub text: String,
    pub checked: bool,
}

/// Parses markdown checkbox lines (`- [ ] ...` / `- [x] ...`) into structured items.
pub fn parse_checklist_markdown(md: &str) -> Vec<ChecklistItem> {
    let mut section = String::from("General");
    let mut items = Vec::new();
    for line in md.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            section = heading.trim().to_owned();
        } else if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            items.push(ChecklistItem {
                section: section.clone(),
                text: strip_markdown_emphasis(rest),
                checked: false,
            });
        } else if let Some(rest) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
        {
            items.push(ChecklistItem {
                section: section.clone(),
                text: strip_markdown_emphasis(rest),
                checked: true,
            });
        }
    }
    items
}

fn strip_markdown_emphasis(raw: &str) -> String {
    raw.replace("**", "").replace('`', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bundle_loads_and_validates_cleanly() {
        let (bom_doc, scenario_docs) = load_default_bundle().expect("load bundled TOMLs");
        bom_doc.validate().expect("BOM validation should pass");
        assert_eq!(scenario_docs.len(), 3);
        let checklist = parse_checklist_markdown(CHECKLIST_EN_MD);
        assert!(
            checklist.len() >= 10,
            "expected at least 10 checklist items, got {}",
            checklist.len()
        );
    }
}
