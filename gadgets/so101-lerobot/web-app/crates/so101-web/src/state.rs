//! Shared application state resource, URL query parsing, hover/selection sync, and tab selection.

use bevy::prelude::*;
use so101_core::{
    CHECKLIST_EN_MD, ChecklistItem,
    bom::{Acquisition, BomDocument, Category},
    kinematics::{ArmRole, PosePreset, map_follower_to_leader_gripper, map_leader_to_follower_gripper},
    load_default_bundle, parse_checklist_markdown,
    scenarios::{ScenarioDoc, SimulationResult, simulate_variant},
};

/// Top-level workspace tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppTab {
    AssemblyFk,
    BomKit,
    SafetyScenarios,
}

impl AppTab {
    pub fn title(self) -> &'static str {
        match self {
            AppTab::AssemblyFk => "1. Assembly & 6-DOF FK",
            AppTab::BomKit => "2. 3D Kit & BOM",
            AppTab::SafetyScenarios => "3. Safety & Checklist",
        }
    }
}

/// Live hover metadata for interactive 3D hardware tooltips on Assembly & Safety tabs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssemblyHoverInfo {
    pub title: String,
    pub rail_label: String,
    pub detail: String,
    pub status_label: String,
    pub status_ok: bool,
}

/// Complete reactive UI + simulation state for the SO-101 digital twin.
#[derive(Resource)]
pub struct AppState {
    pub active_tab: AppTab,
    pub previous_tab: AppTab,
    pub bom: BomDocument,
    pub scenarios: Vec<ScenarioDoc>,
    pub checklist: Vec<ChecklistItem>,

    // Assembly & 6-DOF FK state
    pub follower_q: [f32; 6],
    pub leader_q: [f32; 6],
    pub teleop_sync: bool,
    pub edit_arm: ArmRole,
    pub active_preset: Option<PosePreset>,
    pub show_bus_wires: bool,

    // 3D Kit & BOM state
    pub filter_category: Option<Category>,
    pub filter_acquisition: Option<Acquisition>,
    pub only_unverified: bool,
    pub selected_bom_id: Option<String>,
    pub hovered_3d_bom_id: Option<String>,
    pub hovered_ui_bom_id: Option<String>,
    pub scroll_to_selected_bom: bool,
    pub camera_focus_request: Option<Vec3>,
    pub camera_reset_request: bool,

    // Assembly / Safety 3D hover tooltip & pointer telemetry
    pub hovered_assembly: Option<AssemblyHoverInfo>,
    pub cursor_logical_pos: Option<Vec2>,
    pub egui_pointer_blocked: bool,

    // Safety scenarios state
    pub selected_scenario_idx: usize,
    pub selected_variant_idx: usize,
    pub sim_result: SimulationResult,

    // Graphics backend telemetry
    pub graphics_backend: String,
    pub adapter_name: String,
}

impl AppState {
    pub fn new(initial_query: Option<&str>) -> Self {
        let (bom, scenarios) = load_default_bundle().expect("bundled SO-101 TOML data must parse");
        let checklist = parse_checklist_markdown(CHECKLIST_EN_MD);
        let sim_result = simulate_variant(&bom, &scenarios[0], &scenarios[0].variant[0]);
        let mut state = Self {
            active_tab: AppTab::AssemblyFk,
            previous_tab: AppTab::AssemblyFk,
            bom,
            scenarios,
            checklist,
            follower_q: PosePreset::Home.follower_angles(),
            leader_q: PosePreset::Home.leader_angles(),
            teleop_sync: true,
            edit_arm: ArmRole::Follower,
            active_preset: Some(PosePreset::Home),
            show_bus_wires: true,
            filter_category: None,
            filter_acquisition: None,
            only_unverified: false,
            selected_bom_id: Some("printed_wrist_cam_mount".to_owned()),
            hovered_3d_bom_id: None,
            hovered_ui_bom_id: None,
            scroll_to_selected_bom: false,
            camera_focus_request: None,
            camera_reset_request: false,
            hovered_assembly: None,
            cursor_logical_pos: None,
            egui_pointer_blocked: false,
            selected_scenario_idx: 0,
            selected_variant_idx: 0,
            sim_result,
            graphics_backend: "Detecting...".to_owned(),
            adapter_name: String::new(),
        };
        if let Some(q) = initial_query {
            state.apply_url_query(q);
        }
        state.previous_tab = state.active_tab;
        state
    }

    /// Effective hovered BOM item across both the 3D workbench and the left BOM list.
    pub fn hovered_bom_id(&self) -> Option<&str> {
        self.hovered_ui_bom_id
            .as_deref()
            .or(self.hovered_3d_bom_id.as_deref())
    }

    /// Applies a 3D workbench click selection, clearing conflicting filters if needed
    /// so the newly clicked BOM row is immediately visible and scrolled into view.
    pub fn select_bom_from_3d(&mut self, clicked: Option<String>) {
        match clicked {
            Some(id) => {
                if let Some(item) = self.bom.find_item(&id) {
                    if self.filter_category.is_some_and(|c| c != item.category) {
                        self.filter_category = None;
                    }
                    if self
                        .filter_acquisition
                        .is_some_and(|a| a != item.acquisition)
                    {
                        self.filter_acquisition = None;
                    }
                    if self.only_unverified && !item.unverified {
                        self.only_unverified = false;
                    }
                }
                self.selected_bom_id = Some(id);
                self.scroll_to_selected_bom = true;
            }
            None => {
                self.selected_bom_id = None;
                self.scroll_to_selected_bom = false;
            }
        }
    }

    pub fn recompute_sim(&mut self) {
        if let Some(sc) = self.scenarios.get(self.selected_scenario_idx)
            && let Some(var) = sc.variant.get(self.selected_variant_idx)
        {
            self.sim_result = simulate_variant(&self.bom, sc, var);
        }
    }

    pub fn apply_preset(&mut self, preset: PosePreset) {
        self.follower_q = preset.follower_angles();
        self.leader_q = preset.leader_angles();
        self.active_preset = Some(preset);
    }

    /// Updates joint `idx` for the currently edited arm and synchronizes the partner arm if `teleop_sync` is on.
    pub fn set_joint_angle(&mut self, idx: usize, val: f32) {
        self.active_preset = None;
        if self.teleop_sync {
            self.follower_q[idx] = val;
            if idx == 5 {
                self.leader_q[5] = map_follower_to_leader_gripper(val);
            } else {
                self.leader_q[idx] = val;
            }
        } else {
            match self.edit_arm {
                ArmRole::Follower => self.follower_q[idx] = val,
                ArmRole::Leader => self.leader_q[idx] = val,
            }
        }
    }

    pub fn sync_arms_now(&mut self) {
        match self.edit_arm {
            ArmRole::Follower => {
                for i in 0..5 {
                    self.leader_q[i] = self.follower_q[i];
                }
                self.leader_q[5] = map_follower_to_leader_gripper(self.follower_q[5]);
            }
            ArmRole::Leader => {
                for i in 0..5 {
                    self.follower_q[i] = self.leader_q[i];
                }
                self.follower_q[5] = map_leader_to_follower_gripper(self.leader_q[5]);
            }
        }
    }

    /// Parses URL query parameters such as `?tab=safety&variant=swapped_12v_to_leader&pose=pick&bom=table_clamp`.
    pub fn apply_url_query(&mut self, raw_query: &str) {
        let trimmed = raw_query.trim().trim_start_matches('?');
        if trimmed.is_empty() {
            return;
        }
        for pair in trimmed.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "tab" | "page" => match val.to_ascii_lowercase().as_str() {
                    "assembly" | "fk" => self.active_tab = AppTab::AssemblyFk,
                    "bom" | "kit" => self.active_tab = AppTab::BomKit,
                    "safety" | "scenarios" | "checklist" => {
                        self.active_tab = AppTab::SafetyScenarios;
                    }
                    _ => {}
                },
                "pose" => match val.to_ascii_lowercase().as_str() {
                    "home" => self.apply_preset(PosePreset::Home),
                    "calibrate" | "calibrate_mid" | "mid" => {
                        self.apply_preset(PosePreset::CalibrateMid);
                    }
                    "pick" => self.apply_preset(PosePreset::Pick),
                    _ => {}
                },
                "bom" | "part" => {
                    if self.bom.find_item(val).is_some() {
                        self.selected_bom_id = Some(val.to_owned());
                    }
                }
                "scenario" => {
                    if let Some((si, _)) = self.scenarios.iter().enumerate().find(|(_, s)| {
                        s.scenario.id == val
                            || s.scenario.id.ends_with(&format!(".{val}"))
                    }) {
                        self.selected_scenario_idx = si;
                        self.selected_variant_idx = 0;
                    }
                }
                "variant" => {
                    for (si, sc) in self.scenarios.iter().enumerate() {
                        if let Some((vi, _)) =
                            sc.variant.iter().enumerate().find(|(_, var)| var.id == val)
                        {
                            self.selected_scenario_idx = si;
                            self.selected_variant_idx = vi;
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        self.recompute_sim();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_query_selects_tab_variant_and_bom_part() {
        let mut st = AppState::new(Some(
            "?tab=safety&variant=swapped_12v_to_leader&bom=wrist_cam_m3_hex_nut",
        ));
        assert_eq!(st.active_tab, AppTab::SafetyScenarios);
        assert_eq!(st.sim_result.variant_id, "swapped_12v_to_leader");
        assert!(!st.sim_result.overall_pass);
        assert!(st.sim_result.leader_overvoltage);
        assert_eq!(st.selected_bom_id.as_deref(), Some("wrist_cam_m3_hex_nut"));

        st.apply_url_query("tab=bom&pose=pick");
        assert_eq!(st.active_tab, AppTab::BomKit);
        assert_eq!(st.active_preset, Some(PosePreset::Pick));
    }

    #[test]
    fn select_bom_from_3d_resets_conflicting_filters_and_triggers_scroll() {
        let mut st = AppState::new(Some("?tab=bom"));
        st.filter_category = Some(Category::Printed);
        st.only_unverified = true;

        // `multimeter` is Category::Tool and unverified=false -> both conflicting filters clear
        st.select_bom_from_3d(Some("multimeter".to_owned()));
        assert_eq!(st.selected_bom_id.as_deref(), Some("multimeter"));
        assert_eq!(st.filter_category, None);
        assert!(!st.only_unverified);
        assert!(st.scroll_to_selected_bom);

        // Background click clears selection cleanly
        st.select_bom_from_3d(None);
        assert_eq!(st.selected_bom_id, None);
    }
}
