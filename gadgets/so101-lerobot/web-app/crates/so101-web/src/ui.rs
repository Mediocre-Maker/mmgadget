//! Interactive `bevy_egui` 0.43.1 (`egui 0.36`) UI panels and 3D viewport sizing.

use bevy::{camera::Viewport, prelude::*, window::PrimaryWindow};
use bevy_egui::{
    EguiContext, EguiContexts,
    egui::{self, Color32, LayerId, RichText, Ui, UiBuilder},
};
use so101_core::{
    bom::{Acquisition, Category},
    kinematics::{ArmRole, FOLLOWER_JOINTS, LEADER_JOINTS, PosePreset, forward_kinematics},
    scenarios::CheckStatus,
};

use crate::{
    scene::KitBomItemVisual,
    state::{AppState, AppTab},
};

/// Draws the top header bar, left interactive tab panel, and updates the `Camera3d` viewport.
pub fn render_ui_system(
    mut contexts: EguiContexts,
    mut state: ResMut<AppState>,
    mut cam_q: Query<&mut Camera, Without<EguiContext>>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    kit_q: Query<&KitBomItemVisual>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    configure_visuals(ctx);

    let mut viewport_ui = Ui::new(
        ctx.clone(),
        "so101_viewport".into(),
        UiBuilder::new()
            .layer_id(LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );

    // -------------------------------------------------------------------------
    // Top Header Bar: Brand, 3 Tabs, Live Safety Pill, Graphics Backend Badge
    // -------------------------------------------------------------------------
    let top_height = egui::Panel::top("so101_top_bar")
        .exact_size(44.0)
        .show(&mut viewport_ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("SO-101 LeRobot Digital Twin")
                        .strong()
                        .size(15.5)
                        .color(Color32::from_rgb(235, 242, 250)),
                );
                ui.separator();

                for tab in [AppTab::AssemblyFk, AppTab::BomKit, AppTab::SafetyScenarios] {
                    let selected = state.active_tab == tab;
                    let btn = egui::Button::new(
                        RichText::new(tab.title()).size(13.0).color(if selected {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(185, 198, 214)
                        }),
                    )
                    .fill(if selected {
                        Color32::from_rgb(35, 96, 168)
                    } else {
                        Color32::from_rgb(30, 38, 48)
                    });
                    if ui.add(btn).clicked() {
                        state.active_tab = tab;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(6.0);
                    let backend_text = if state.adapter_name.is_empty() {
                        format!("Backend: {}", state.graphics_backend)
                    } else {
                        format!("Backend: {}", state.graphics_backend)
                    };
                    ui.label(
                        RichText::new(backend_text)
                            .size(12.0)
                            .color(Color32::from_rgb(142, 206, 255))
                            .strong(),
                    );
                    ui.separator();

                    let (pill_text, pill_bg) = if state.sim_result.overall_pass {
                        (
                            "POWER: PASS (5V / 12V)",
                            Color32::from_rgb(22, 118, 66),
                        )
                    } else if state.sim_result.leader_overvoltage {
                        (
                            "HAZARD: 12V -> 7.4V FAIL",
                            Color32::from_rgb(196, 32, 32),
                        )
                    } else {
                        ("SAFETY: FAULT", Color32::from_rgb(186, 98, 16))
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(pill_text).size(12.0).strong().color(Color32::WHITE),
                            )
                            .fill(pill_bg),
                        )
                        .clicked()
                    {
                        state.active_tab = AppTab::SafetyScenarios;
                    }
                });
            });
        })
        .response
        .rect
        .height();

    // -------------------------------------------------------------------------
    // Left Control Panel (390 px wide, scrollable)
    // -------------------------------------------------------------------------
    let left_width = egui::Panel::left("so101_left_panel")
        .default_size(390.0)
        .min_size(320.0)
        .max_size(520.0)
        .resizable(true)
        .show(&mut viewport_ui, |ui| {
            ui.add_space(4.0);
            match state.active_tab {
                AppTab::AssemblyFk => draw_assembly_tab(ui, &mut state),
                AppTab::BomKit => draw_bom_tab(ui, &mut state, &kit_q),
                AppTab::SafetyScenarios => draw_safety_tab(ui, &mut state),
            }
        })
        .response
        .rect
        .width();

    // -------------------------------------------------------------------------
    // Bottom Status Footer
    // -------------------------------------------------------------------------
    let bottom_height = egui::Panel::bottom("so101_bottom_bar")
        .exact_size(26.0)
        .show(&mut viewport_ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Camera: Left-drag Orbit | Right-drag / Shift+Drag Pan | Scroll Zoom")
                        .size(11.5)
                        .color(Color32::from_rgb(156, 170, 188)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Seeed Arm Motor Kit Pro | Bambu Lab X2D + AMS | Apache-2.0 SO-ARM100 Meshes")
                            .size(11.5)
                            .color(Color32::from_rgb(138, 152, 170)),
                    );
                });
            });
        })
        .response
        .rect
        .height();

    // -------------------------------------------------------------------------
    // Fit 3D Camera Viewport cleanly into the remaining area to the right of the left panel
    // -------------------------------------------------------------------------
    if let (Ok(mut camera), Ok(window)) = (cam_q.single_mut(), window_q.single()) {
        let sf = window.scale_factor();
        let phys_w = window.physical_width();
        let phys_h = window.physical_height();
        if phys_w > 16 && phys_h > 16 {
            let x = ((left_width * sf).round() as u32).min(phys_w.saturating_sub(16));
            let y = ((top_height * sf).round() as u32).min(phys_h.saturating_sub(16));
            let b = (bottom_height * sf).round() as u32;
            let w = phys_w.saturating_sub(x).max(16);
            let h = phys_h.saturating_sub(y.saturating_add(b)).max(16);
            camera.viewport = Some(Viewport {
                physical_position: UVec2::new(x, y),
                physical_size: UVec2::new(w, h),
                ..default()
            });
        }
    }

    Ok(())
}

fn draw_assembly_tab(ui: &mut egui::Ui, state: &mut AppState) {
    egui::ScrollArea::vertical()
        .id_salt("assembly_scroll")
        .show(ui, |ui| {
            ui.heading(RichText::new("Dual-Arm Assembly & 6-DOF FK").size(16.0));
            ui.label(
                RichText::new(
                    "Left: Leader Arm (Charcoal PLA+, 5V/7.4V)   |   Right: Follower Arm (White PLA+, 12V Pro)",
                )
                .size(12.0)
                .color(Color32::from_rgb(176, 190, 206)),
            );
            ui.add_space(6.0);

            // Pose presets
            ui.label(RichText::new("Pose Presets").strong().size(13.0));
            ui.horizontal(|ui| {
                for preset in [PosePreset::Home, PosePreset::CalibrateMid, PosePreset::Pick] {
                    let active = state.active_preset == Some(preset);
                    let btn = egui::Button::new(preset.label()).fill(if active {
                        Color32::from_rgb(35, 102, 174)
                    } else {
                        Color32::from_rgb(34, 42, 54)
                    });
                    if ui.add(btn).clicked() {
                        state.apply_preset(preset);
                    }
                }
                if ui.button("Reset Cam").clicked() {
                    state.camera_reset_request = true;
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let prev_sync = state.teleop_sync;
                ui.checkbox(&mut state.teleop_sync, "Teleop Sync (Leader <-> Follower)");
                if state.teleop_sync && !prev_sync {
                    state.sync_arms_now();
                }
            });

            if !state.teleop_sync {
                ui.horizontal(|ui| {
                    ui.label("Editing Arm:");
                    ui.selectable_value(&mut state.edit_arm, ArmRole::Follower, "Follower (12V)");
                    ui.selectable_value(&mut state.edit_arm, ArmRole::Leader, "Leader (5V)");
                });
            }

            ui.checkbox(&mut state.show_bus_wires, "Show 12V / 5V Power & Serial Bus Lines");
            ui.separator();

            // 6 Joint Sliders
            let active_arm = if state.teleop_sync {
                ArmRole::Follower
            } else {
                state.edit_arm
            };
            let specs = match active_arm {
                ArmRole::Follower => &FOLLOWER_JOINTS,
                ArmRole::Leader => &LEADER_JOINTS,
            };

            ui.label(RichText::new("Joint Angles (URDF so101_new_calib)").strong().size(13.0));
            ui.add_space(4.0);
            for i in 0..6 {
                let spec = &specs[i];
                let mut val = match active_arm {
                    ArmRole::Follower => state.follower_q[i],
                    ArmRole::Leader => state.leader_q[i],
                };
                let deg = val.to_degrees();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(spec.display_name).size(12.5));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{deg:+.1} deg ({val:+.2} rad)"))
                                .monospace()
                                .size(11.5)
                                .color(Color32::from_rgb(152, 210, 255)),
                        );
                    });
                });
                let slider = egui::Slider::new(&mut val, spec.lower_rad..=spec.upper_rad)
                    .show_value(false)
                    .step_by(0.01);
                if ui.add_sized([ui.available_width() - 8.0, 20.0], slider).changed() {
                    state.set_joint_angle(i, val);
                }
                ui.add_space(2.0);
            }

            ui.separator();

            // Live End-Effector TCP coordinates
            let f_fk = forward_kinematics(ArmRole::Follower, state.follower_q);
            let l_fk = forward_kinematics(ArmRole::Leader, state.leader_q);
            ui.label(RichText::new("End-Effector TCP (URDF mm)").strong().size(13.0));
            ui.label(
                RichText::new(format!(
                    "Follower TCP: X {:+.1}  Y {:+.1}  Z {:+.1} mm",
                    f_fk.tcp.translation.x * 1000.0,
                    f_fk.tcp.translation.y * 1000.0,
                    f_fk.tcp.translation.z * 1000.0
                ))
                .monospace()
                .size(12.0),
            );
            ui.label(
                RichText::new(format!(
                    "Leader Grip:  X {:+.1}  Y {:+.1}  Z {:+.1} mm",
                    l_fk.tcp.translation.x * 1000.0,
                    l_fk.tcp.translation.y * 1000.0,
                    l_fk.tcp.translation.z * 1000.0
                ))
                .monospace()
                .size(12.0),
            );

            ui.add_space(8.0);
            // Quick Power Bus Fault Preview strip
            ui.group(|ui| {
                ui.label(RichText::new("Live 12V / 5V Bus Overlay").strong().size(12.5));
                ui.label(
                    RichText::new(&state.sim_result.summary_banner)
                        .size(12.0)
                        .color(if state.sim_result.overall_pass {
                            Color32::from_rgb(112, 232, 156)
                        } else {
                            Color32::from_rgb(255, 118, 112)
                        }),
                );
                ui.horizontal(|ui| {
                    if ui.button("Nominal (5V/12V)").clicked() {
                        state.selected_scenario_idx = 0;
                        state.selected_variant_idx = 0;
                        state.recompute_sim();
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Test 12V->Leader Fault").color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(172, 34, 34)),
                        )
                        .clicked()
                    {
                        state.selected_scenario_idx = 0;
                        state.selected_variant_idx = 1;
                        state.recompute_sim();
                    }
                });
            });
        });
}

fn draw_bom_tab(
    ui: &mut egui::Ui,
    state: &mut AppState,
    kit_q: &Query<&KitBomItemVisual>,
) {
    let summary = state.bom.summary();
    ui.heading(RichText::new("3D Kit & Zero-Base BOM").size(16.0));
    ui.label(
        RichText::new(format!(
            "Total {} items | Owned {} | To Buy {} | To Print {} | Opt {} | Unverified {}",
            summary.total_items,
            summary.owned_kit,
            summary.to_buy,
            summary.to_print,
            summary.optional,
            summary.unverified
        ))
        .size(11.5)
        .color(Color32::from_rgb(172, 190, 210)),
    );
    ui.add_space(4.0);

    // Acquisition filters
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.filter_acquisition, None, "All");
        for acq in Acquisition::ALL {
            ui.selectable_value(&mut state.filter_acquisition, Some(acq), acq.label());
        }
    });

    // Category filters (all 8)
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.filter_category, None, "All Cats");
        for cat in Category::ALL {
            ui.selectable_value(&mut state.filter_category, Some(cat), cat.label());
        }
    });

    ui.horizontal(|ui| {
        ui.checkbox(&mut state.only_unverified, "Unverified unboxing checks only");
        if ui.button("Reset Cam").clicked() {
            state.camera_reset_request = true;
        }
    });

    ui.separator();

    // Selected BOM Part Inspector Card
    if let Some(sel_id) = state.selected_bom_id.clone()
        && let Some(item) = state.bom.find_item(&sel_id)
    {
        egui::Frame::group(ui.style())
            .fill(Color32::from_rgb(24, 36, 50))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(&item.name)
                            .strong()
                            .size(13.5)
                            .color(Color32::from_rgb(112, 232, 255)),
                    );
                    if item.unverified {
                        ui.label(
                            RichText::new("[UNVERIFIED]")
                                .strong()
                                .size(11.0)
                                .color(Color32::from_rgb(255, 198, 72)),
                        );
                    }
                });
                ui.label(
                    RichText::new(format!(
                        "ID: {} | Category: {} | Acquisition: {} | Qty: {} (+{} spare)",
                        item.id,
                        item.category.label(),
                        item.acquisition.label(),
                        item.count,
                        item.spare_count
                    ))
                    .size(11.5)
                    .color(Color32::from_rgb(198, 212, 228)),
                );
                ui.label(RichText::new(format!("Spec: {}", item.spec)).size(12.0));
                ui.label(
                    RichText::new(format!("Source: {}", item.source))
                        .size(11.5)
                        .color(Color32::from_rgb(154, 174, 196)),
                );
                if !item.notes.is_empty() {
                    ui.label(
                        RichText::new(format!("Note: {}", item.notes))
                            .size(11.5)
                            .color(Color32::from_rgb(236, 218, 160)),
                    );
                }
            });
        ui.add_space(4.0);
    }

    // Filtered BOM Table
    let filtered = state.bom.filter_items(
        state.filter_category,
        state.filter_acquisition,
        state.only_unverified,
    );
    let mut clicked_id: Option<String> = None;

    egui::ScrollArea::vertical()
        .id_salt("bom_list_scroll")
        .show(ui, |ui| {
            for item in filtered {
                let selected = state.selected_bom_id.as_deref() == Some(item.id.as_str());
                let acq_color = match item.acquisition {
                    Acquisition::OwnedKit => Color32::from_rgb(92, 212, 142),
                    Acquisition::ToBuy => Color32::from_rgb(255, 176, 82),
                    Acquisition::ToPrint => Color32::from_rgb(112, 200, 255),
                    Acquisition::Optional => Color32::from_rgb(176, 172, 196),
                };

                let row_bg = if selected {
                    Color32::from_rgb(32, 68, 96)
                } else {
                    Color32::from_rgb(22, 28, 36)
                };
                egui::Frame::new()
                    .fill(row_bg)
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let resp = ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("[{}]", item.acquisition.label()))
                                    .size(10.5)
                                    .strong()
                                    .color(acq_color),
                            );
                            ui.label(
                                RichText::new(format!("x{}", item.count))
                                    .monospace()
                                    .size(11.5)
                                    .color(Color32::WHITE),
                            );
                            let name_resp = ui.selectable_label(
                                selected,
                                RichText::new(&item.name).size(12.0),
                            );
                            if item.unverified {
                                ui.label(
                                    RichText::new("!")
                                        .strong()
                                        .color(Color32::from_rgb(255, 196, 64)),
                                );
                            }
                            name_resp.clicked()
                        });
                        if resp.inner {
                            clicked_id = Some(item.id.clone());
                        }
                    });
                ui.add_space(3.0);
            }
        });

    if let Some(id) = clicked_id {
        state.selected_bom_id = Some(id.clone());
        for vis in kit_q {
            if vis.bom_id == id {
                state.camera_focus_request = Some(vis.focus_point);
                break;
            }
        }
    }
}

fn draw_safety_tab(ui: &mut egui::Ui, state: &mut AppState) {
    egui::ScrollArea::vertical()
        .id_salt("safety_scroll")
        .show(ui, |ui| {
            ui.heading(RichText::new("Safety Scenarios & First-Power Checklist").size(16.0));
            ui.add_space(4.0);

            // Scenario Selector
            ui.label(RichText::new("1. Select Safety Scenario").strong().size(13.0));
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                for (idx, sc) in state.scenarios.iter().enumerate() {
                    let short = sc
                        .scenario
                        .id
                        .strip_prefix("so101.")
                        .unwrap_or(&sc.scenario.id);
                    if ui
                        .selectable_label(state.selected_scenario_idx == idx, short)
                        .clicked()
                    {
                        state.selected_scenario_idx = idx;
                        state.selected_variant_idx = 0;
                        changed = true;
                    }
                }
            });

            if let Some(sc) = state.scenarios.get(state.selected_scenario_idx).cloned() {
                ui.label(
                    RichText::new(&sc.scenario.title)
                        .strong()
                        .size(13.0)
                        .color(Color32::from_rgb(225, 236, 248)),
                );
                ui.label(
                    RichText::new(&sc.scenario.summary)
                        .size(11.5)
                        .color(Color32::from_rgb(172, 188, 204)),
                );
                ui.add_space(4.0);

                // Variant selector
                ui.label(RichText::new("2. Select Wiring / Fault Variant").strong().size(13.0));
                for (vi, var) in sc.variant.iter().enumerate() {
                    let sel = state.selected_variant_idx == vi;
                    let fill = if sel {
                        if var.expected_pass {
                            Color32::from_rgb(24, 110, 66)
                        } else {
                            Color32::from_rgb(184, 34, 34)
                        }
                    } else {
                        Color32::from_rgb(30, 38, 48)
                    };
                    let btn = egui::Button::new(
                        RichText::new(&var.label)
                            .size(12.0)
                            .color(Color32::WHITE),
                    )
                    .fill(fill);
                    if ui.add_sized([ui.available_width() - 6.0, 26.0], btn).clicked() {
                        state.selected_variant_idx = vi;
                        changed = true;
                    }
                    ui.add_space(2.0);
                }
            }

            if changed {
                state.recompute_sim();
            }

            ui.add_space(6.0);

            // Prominent 12V -> 7.4V Passthrough Verdict Banner
            let banner_bg = if state.sim_result.overall_pass {
                Color32::from_rgb(18, 86, 48)
            } else {
                Color32::from_rgb(168, 22, 22)
            };
            egui::Frame::new()
                .fill(banner_bg)
                .inner_margin(egui::Margin::same(8))
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(if state.sim_result.overall_pass {
                            "VERDICT: PASS"
                        } else {
                            "VERDICT: FAIL — ELECTRICAL / BUS HAZARD"
                        })
                        .strong()
                        .size(14.5)
                        .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(&state.sim_result.summary_banner)
                            .size(12.0)
                            .color(Color32::from_rgb(255, 240, 236)),
                    );
                });

            ui.add_space(6.0);

            // Live Voltage & Current Readout Cards
            ui.columns(2, |cols| {
                cols[0].group(|ui| {
                    ui.label(RichText::new("Leader Bus (7.4V/5V)").strong().size(12.0));
                    ui.label(
                        RichText::new(format!("{:.2} V", state.sim_result.leader_bus_v))
                            .monospace()
                            .strong()
                            .size(16.0)
                            .color(if state.sim_result.leader_overvoltage || state.sim_result.leader_brownout {
                                Color32::from_rgb(255, 96, 92)
                            } else {
                                Color32::from_rgb(112, 212, 255)
                            }),
                    );
                    ui.label(
                        RichText::new(format!("Load: {:.0} mA | Limit: 4.8..8.4 V", state.sim_result.leader_load_ma))
                            .size(11.0),
                    );
                });
                cols[1].group(|ui| {
                    ui.label(RichText::new("Follower Bus (12V Pro)").strong().size(12.0));
                    ui.label(
                        RichText::new(format!("{:.2} V", state.sim_result.follower_bus_v))
                            .monospace()
                            .strong()
                            .size(16.0)
                            .color(if state.sim_result.follower_undervoltage {
                                Color32::from_rgb(255, 168, 72)
                            } else {
                                Color32::from_rgb(118, 238, 158)
                            }),
                    );
                    ui.label(
                        RichText::new(format!("Load: {:.0} mA | Limit: 9.0..12.6 V", state.sim_result.follower_load_ma))
                            .size(11.0),
                    );
                });
            });

            ui.add_space(6.0);
            ui.label(RichText::new("PinRating Verdicts").strong().size(13.0));
            egui::Grid::new("verdict_grid")
                .striped(true)
                .spacing([6.0, 3.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Status").strong().size(11.5));
                    ui.label(RichText::new("Pin / Rail").strong().size(11.5));
                    ui.label(RichText::new("Measured").strong().size(11.5));
                    ui.label(RichText::new("Limit").strong().size(11.5));
                    ui.end_row();

                    for v in &state.sim_result.verdicts {
                        let col = match v.status {
                            CheckStatus::Pass => Color32::from_rgb(98, 224, 142),
                            CheckStatus::Fail => Color32::from_rgb(255, 96, 92),
                        };
                        ui.label(RichText::new(v.status.label()).strong().size(11.5).color(col));
                        ui.label(RichText::new(&v.pin_id).monospace().size(11.0));
                        ui.label(RichText::new(&v.measured_display).monospace().size(11.0));
                        ui.label(RichText::new(&v.limit_display).monospace().size(11.0));
                        ui.end_row();
                    }
                });

            ui.separator();

            // Interactive First-Power-On Checklist
            let done_count = state.checklist.iter().filter(|c| c.checked).count();
            let total_count = state.checklist.len();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "First-Power-On Checklist ({done_count}/{total_count})"
                    ))
                    .strong()
                    .size(13.0),
                );
            });
            let mut last_section = String::new();
            for item in &mut state.checklist {
                if item.section != last_section {
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(&item.section)
                            .strong()
                            .size(12.0)
                            .color(Color32::from_rgb(142, 206, 255)),
                    );
                    last_section = item.section.clone();
                }
                ui.checkbox(&mut item.checked, RichText::new(&item.text).size(11.5));
            }
        });
}

fn configure_visuals(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(17, 22, 29);
    visuals.window_fill = Color32::from_rgb(21, 27, 36);
    visuals.override_text_color = Some(Color32::from_rgb(232, 238, 246));
    ctx.set_visuals(visuals);
}
