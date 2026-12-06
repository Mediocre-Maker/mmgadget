//! Deterministic power-bus and serial-chain safety simulator for SO-101 scenarios.

use serde::Deserialize;
use thiserror::Error;

use crate::bom::BomDocument;

#[derive(Clone, Debug, Deserialize)]
pub struct ScenarioMeta {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub hazard_level: String,
    #[serde(default)]
    pub reference: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ScenarioVariant {
    pub id: String,
    pub label: String,
    pub expected_pass: bool,
    pub leader_supply_v: f32,
    pub leader_psu_rated_ma: f32,
    pub leader_psu_internal_ohm: f32,
    pub leader_load_ma: f32,
    pub follower_supply_v: f32,
    pub follower_psu_rated_ma: f32,
    pub follower_psu_internal_ohm: f32,
    pub follower_load_ma: f32,
    #[serde(default)]
    pub j5_bus_open: bool,
    #[serde(default)]
    pub j5_calibration_full_turn: bool,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ScenarioDoc {
    pub scenario: ScenarioMeta,
    #[serde(default)]
    pub variant: Vec<ScenarioVariant>,
}

#[derive(Debug, Error)]
pub enum ScenarioError {
    #[error("failed to parse scenario TOML: {0}")]
    Toml(#[from] toml::de::Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Pass,
    Fail,
}

impl CheckStatus {
    pub fn label(self) -> &'static str {
        match self {
            CheckStatus::Pass => "PASS",
            CheckStatus::Fail => "FAIL",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PinVerdict {
    pub pin_id: String,
    pub arm: String,
    pub metric: String,
    pub measured_display: String,
    pub limit_display: String,
    pub status: CheckStatus,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct SimulationResult {
    pub scenario_id: String,
    pub variant_id: String,
    pub overall_pass: bool,
    pub leader_bus_v: f32,
    pub follower_bus_v: f32,
    pub leader_load_ma: f32,
    pub follower_load_ma: f32,
    pub leader_overvoltage: bool,
    pub leader_brownout: bool,
    pub follower_undervoltage: bool,
    pub j5_bus_fault: bool,
    pub j5_full_turn_info: bool,
    pub summary_banner: String,
    pub verdicts: Vec<PinVerdict>,
}

/// Parses a scenario card TOML from `&str`.
pub fn parse_scenario_str(src: &str) -> Result<ScenarioDoc, ScenarioError> {
    let doc: ScenarioDoc = toml::from_str(src)?;
    Ok(doc)
}

/// Evaluates all electrical `PinRating`, PSU current, and J5 bus continuity checks
/// for a given scenario variant against the BOM ratings.
pub fn simulate_variant(
    bom: &BomDocument,
    scenario: &ScenarioDoc,
    variant: &ScenarioVariant,
) -> SimulationResult {
    let leader_bus_v = (variant.leader_supply_v
        - (variant.leader_load_ma / 1000.0) * variant.leader_psu_internal_ohm)
        .max(0.0);
    let follower_bus_v = (variant.follower_supply_v
        - (variant.follower_load_ma / 1000.0) * variant.follower_psu_internal_ohm)
        .max(0.0);

    let mut verdicts = Vec::new();
    let mut leader_overvoltage = false;
    let mut leader_brownout = false;
    let mut follower_undervoltage = false;

    // 1. Seeed Driver Board DC passthrough checks
    if let Some(rating) = bom.rating.get("seeed_driver_leader.DC_IN") {
        let pass = leader_bus_v >= rating.abs_min_v && leader_bus_v <= rating.abs_max_v;
        if leader_bus_v > rating.abs_max_v {
            leader_overvoltage = true;
        }
        if leader_bus_v < rating.abs_min_v {
            leader_brownout = true;
        }
        verdicts.push(PinVerdict {
            pin_id: "seeed_driver_leader.DC_IN".to_owned(),
            arm: "leader".to_owned(),
            metric: "DC Passthrough Voltage".to_owned(),
            measured_display: format!("{leader_bus_v:.2} V"),
            limit_display: format!("{:.2}..{:.2} V", rating.abs_min_v, rating.abs_max_v),
            status: if pass { CheckStatus::Pass } else { CheckStatus::Fail },
            detail: if leader_bus_v > rating.abs_max_v {
                "CRITICAL: Direct DC passthrough sends >8.4V straight to 7.4V Leader servo bus!".to_owned()
            } else if leader_bus_v < rating.abs_min_v {
                "Bus voltage sagged below 4.8V minimum (brownout risk).".to_owned()
            } else {
                "Within 5V/7.4V Leader bus passthrough window.".to_owned()
            },
        });
    }

    if let Some(rating) = bom.rating.get("seeed_driver_follower.DC_IN") {
        let pass = follower_bus_v >= rating.abs_min_v && follower_bus_v <= rating.abs_max_v;
        if follower_bus_v < rating.abs_min_v {
            follower_undervoltage = true;
        }
        verdicts.push(PinVerdict {
            pin_id: "seeed_driver_follower.DC_IN".to_owned(),
            arm: "follower".to_owned(),
            metric: "DC Passthrough Voltage".to_owned(),
            measured_display: format!("{follower_bus_v:.2} V"),
            limit_display: format!("{:.2}..{:.2} V", rating.abs_min_v, rating.abs_max_v),
            status: if pass { CheckStatus::Pass } else { CheckStatus::Fail },
            detail: if follower_bus_v < rating.abs_min_v {
                "Follower 12V Pro servos cannot energize or hold torque below 9.0V.".to_owned()
            } else if follower_bus_v > rating.abs_max_v {
                "Exceeds 12.6V absolute maximum for Follower bus.".to_owned()
            } else {
                "Within 12V Follower Pro operating window.".to_owned()
            },
        });
    }

    // 2. PSU Current Capacity Checks
    let leader_cur_ok = variant.leader_load_ma <= variant.leader_psu_rated_ma;
    if !leader_cur_ok {
        leader_brownout = true;
    }
    verdicts.push(PinVerdict {
        pin_id: "psu_5v.IOUT".to_owned(),
        arm: "leader".to_owned(),
        metric: "Supply Current Budget".to_owned(),
        measured_display: format!("{:.0} mA", variant.leader_load_ma),
        limit_display: format!("<= {:.0} mA", variant.leader_psu_rated_ma),
        status: if leader_cur_ok {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        detail: if leader_cur_ok {
            "Current draw within Leader PSU continuous rating.".to_owned()
        } else {
            "Overcurrent: 6-servo stall load exceeds Leader PSU rated amperage!".to_owned()
        },
    });

    let follower_cur_ok = variant.follower_load_ma <= variant.follower_psu_rated_ma;
    verdicts.push(PinVerdict {
        pin_id: "psu_12v.IOUT".to_owned(),
        arm: "follower".to_owned(),
        metric: "Supply Current Budget".to_owned(),
        measured_display: format!("{:.0} mA", variant.follower_load_ma),
        limit_display: format!("<= {:.0} mA", variant.follower_psu_rated_ma),
        status: if follower_cur_ok {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        detail: if follower_cur_ok {
            "Current draw within Follower PSU continuous rating.".to_owned()
        } else {
            "Overcurrent: Follower load exceeds 12V PSU rated amperage.".to_owned()
        },
    });

    // 3. Per-servo VDD checks (Leader 1..6 and Follower 1..6)
    for idx in 1..=6 {
        let lkey = format!("leader_servo_{idx}.VDD");
        if let Some(rating) = bom.rating.get(&lkey) {
            let v_seen = if variant.j5_bus_open && idx >= 5 {
                0.0
            } else {
                leader_bus_v
            };
            let pass = v_seen >= rating.abs_min_v && v_seen <= rating.abs_max_v;
            if v_seen > rating.abs_max_v {
                leader_overvoltage = true;
            }
            if v_seen < rating.abs_min_v && !(variant.j5_bus_open && idx >= 5) {
                leader_brownout = true;
            }
            let detail = if variant.j5_bus_open && idx >= 5 {
                format!("OPEN BUS: Pinched J5 3-pin cable cuts power & UART ACK to L{idx}.")
            } else if v_seen > rating.abs_max_v {
                format!(
                    "INPUT VOLTAGE ERROR: {v_seen:.2}V > {:.2}V abs max — permanent servo damage risk!",
                    rating.abs_max_v
                )
            } else if v_seen < rating.abs_min_v {
                format!("BROWNOUT: {v_seen:.2}V < {:.2}V min — servo reset/dropout.", rating.abs_min_v)
            } else {
                format!("OK ({:.2}V)", v_seen)
            };
            verdicts.push(PinVerdict {
                pin_id: lkey,
                arm: "leader".to_owned(),
                metric: "Servo VDD".to_owned(),
                measured_display: format!("{v_seen:.2} V"),
                limit_display: format!("{:.2}..{:.2} V", rating.abs_min_v, rating.abs_max_v),
                status: if pass { CheckStatus::Pass } else { CheckStatus::Fail },
                detail,
            });
        }
    }

    for idx in 1..=6 {
        let fkey = format!("follower_servo_{idx}.VDD");
        if let Some(rating) = bom.rating.get(&fkey) {
            let v_seen = if variant.j5_bus_open && idx >= 5 {
                0.0
            } else {
                follower_bus_v
            };
            let pass = v_seen >= rating.abs_min_v && v_seen <= rating.abs_max_v;
            if v_seen < rating.abs_min_v && !(variant.j5_bus_open && idx >= 5) {
                follower_undervoltage = true;
            }
            let detail = if variant.j5_bus_open && idx >= 5 {
                format!("OPEN BUS: Pinched J5 3-pin cable cuts power & UART ACK to F{idx}.")
            } else if v_seen < rating.abs_min_v {
                format!(
                    "UNDERVOLTAGE: {v_seen:.2}V < {:.2}V min — 12V Pro servo torque lost.",
                    rating.abs_min_v
                )
            } else if v_seen > rating.abs_max_v {
                format!("OVERVOLTAGE: {v_seen:.2}V > {:.2}V abs max.", rating.abs_max_v)
            } else {
                format!("OK ({:.2}V)", v_seen)
            };
            verdicts.push(PinVerdict {
                pin_id: fkey,
                arm: "follower".to_owned(),
                metric: "Servo VDD".to_owned(),
                measured_display: format!("{v_seen:.2} V"),
                limit_display: format!("{:.2}..{:.2} V", rating.abs_min_v, rating.abs_max_v),
                status: if pass { CheckStatus::Pass } else { CheckStatus::Fail },
                detail,
            });
        }
    }

    // 4. J5 UART Daisy-Chain Continuity / Full-Turn Calibration check
    verdicts.push(PinVerdict {
        pin_id: "serial_bus.J5_CONTINUITY".to_owned(),
        arm: "both".to_owned(),
        metric: "J5/J6 UART Daisy-Chain".to_owned(),
        measured_display: if variant.j5_bus_open {
            "OPEN (IDs 5,6 offline)".to_owned()
        } else if variant.j5_calibration_full_turn {
            "ACK 1..6 (J5 0..4095)".to_owned()
        } else {
            "ACK 1..6".to_owned()
        },
        limit_display: "All 6 IDs respond".to_owned(),
        status: if variant.j5_bus_open {
            CheckStatus::Fail
        } else {
            CheckStatus::Pass
        },
        detail: if variant.j5_bus_open {
            "FAIL: Pinched 3-pin JST wire at Wrist_Roll_Pitch_SO101 drops J5 & J6 offline.".to_owned()
        } else if variant.j5_calibration_full_turn {
            "PASS: Normal behavior — J5 wrist_roll is full-turn (0..4095) during lerobot-calibrate.".to_owned()
        } else {
            "All 6 servo IDs responding on UART bus.".to_owned()
        },
    });

    let overall_pass = verdicts.iter().all(|v| v.status == CheckStatus::Pass);

    let summary_banner = if leader_overvoltage {
        format!(
            "CRITICAL FAIL: {:.2}V applied to 7.4V Leader bus (abs_max 8.40V) via Seeed DC passthrough — IMMEDIATE SERVO DAMAGE RISK!",
            leader_bus_v
        )
    } else if variant.j5_bus_open {
        "BUS FAULT: J5 3-pin harness pinched/open — J5 & J6 servos offline (0.00V / no UART ACK)."
            .to_owned()
    } else if leader_brownout {
        format!(
            "BROWNOUT FAIL: 5V Leader bus sagged to {:.2}V at {:.0} mA (limit {:.0} mA / >=4.80V).",
            leader_bus_v, variant.leader_load_ma, variant.leader_psu_rated_ma
        )
    } else if follower_undervoltage {
        format!(
            "UNDERVOLTAGE FAIL: {:.2}V on 12V Follower bus (< 9.00V abs_min) — servos cannot drive load.",
            follower_bus_v
        )
    } else if variant.j5_calibration_full_turn {
        "PASS: Full 6-axis bus healthy; J5 wrist_roll fixed 0..4095 full-turn calibration is nominal."
            .to_owned()
    } else {
        format!(
            "PASS: Leader {:.2}V / Follower {:.2}V — all 16 electrical & bus checks within rating.",
            leader_bus_v, follower_bus_v
        )
    };

    SimulationResult {
        scenario_id: scenario.scenario.id.clone(),
        variant_id: variant.id.clone(),
        overall_pass,
        leader_bus_v,
        follower_bus_v,
        leader_load_ma: variant.leader_load_ma,
        follower_load_ma: variant.follower_load_ma,
        leader_overvoltage,
        leader_brownout,
        follower_undervoltage,
        j5_bus_fault: variant.j5_bus_open,
        j5_full_turn_info: variant.j5_calibration_full_turn,
        summary_banner,
        verdicts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_default_bundle;

    #[test]
    fn all_scenario_variants_match_expected_pass_verdicts() {
        let (bom, scenarios) = load_default_bundle().expect("load bundle");
        for sc in &scenarios {
            assert!(!sc.variant.is_empty(), "scenario {} has no variants", sc.scenario.id);
            for var in &sc.variant {
                let res = simulate_variant(&bom, sc, var);
                assert_eq!(
                    res.overall_pass, var.expected_pass,
                    "scenario {} variant {} unexpected pass={} (banner: {})",
                    sc.scenario.id, var.id, res.overall_pass, res.summary_banner
                );
            }
        }
    }

    #[test]
    fn swapped_12v_to_leader_triggers_overvoltage_on_all_six_leader_servos() {
        let (bom, scenarios) = load_default_bundle().expect("load bundle");
        let pm = scenarios
            .iter()
            .find(|s| s.scenario.id == "so101.power_mismatch")
            .expect("power_mismatch scenario");
        let swap = pm
            .variant
            .iter()
            .find(|v| v.id == "swapped_12v_to_leader")
            .expect("swapped_12v_to_leader variant");
        let res = simulate_variant(&bom, pm, swap);
        assert!(!res.overall_pass);
        assert!(res.leader_overvoltage);
        let failed_leader_servos = res
            .verdicts
            .iter()
            .filter(|v| v.pin_id.starts_with("leader_servo_") && v.status == CheckStatus::Fail)
            .count();
        assert_eq!(failed_leader_servos, 6);
    }

    #[test]
    fn brownout_and_servo5_bus_pinch_are_detected() {
        let (bom, scenarios) = load_default_bundle().expect("load bundle");
        let bo = scenarios
            .iter()
            .find(|s| s.scenario.id == "so101.brownout")
            .unwrap();
        let stall = bo
            .variant
            .iter()
            .find(|v| v.id == "undersized_5v_2a_stall")
            .unwrap();
        let bo_res = simulate_variant(&bom, bo, stall);
        assert!(!bo_res.overall_pass);
        assert!(bo_res.leader_brownout);
        assert!(bo_res.leader_bus_v < 4.8);

        let j5 = scenarios
            .iter()
            .find(|s| s.scenario.id == "so101.servo5_bus")
            .unwrap();
        let pinch = j5
            .variant
            .iter()
            .find(|v| v.id == "j5_cable_pinched_open")
            .unwrap();
        let j5_res = simulate_variant(&bom, j5, pinch);
        assert!(!j5_res.overall_pass);
        assert!(j5_res.j5_bus_fault);
    }
}
