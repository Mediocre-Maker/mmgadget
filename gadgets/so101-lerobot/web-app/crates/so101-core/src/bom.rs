//! Zero-base BOM parser, 8-category taxonomy, electrical pin ratings, and validator.

use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;
use thiserror::Error;

/// All 8 physical BOM categories (including `Tool` and `Consumable` for zero-base builds).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Device,
    Module,
    Printed,
    Stock,
    Cable,
    Fastener,
    Tool,
    Consumable,
}

impl Category {
    pub const ALL: [Category; 8] = [
        Category::Device,
        Category::Module,
        Category::Printed,
        Category::Stock,
        Category::Cable,
        Category::Fastener,
        Category::Tool,
        Category::Consumable,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Device => "Device",
            Category::Module => "Module",
            Category::Printed => "Printed",
            Category::Stock => "Stock",
            Category::Cable => "Cable",
            Category::Fastener => "Fastener",
            Category::Tool => "Tool",
            Category::Consumable => "Consumable",
        }
    }
}

/// Acquisition workflow bucket for zero-base planning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Acquisition {
    OwnedKit,
    ToBuy,
    ToPrint,
    Optional,
}

impl Acquisition {
    pub const ALL: [Acquisition; 4] = [
        Acquisition::OwnedKit,
        Acquisition::ToBuy,
        Acquisition::ToPrint,
        Acquisition::Optional,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Acquisition::OwnedKit => "Owned Kit",
            Acquisition::ToBuy => "To Buy",
            Acquisition::ToPrint => "To Print",
            Acquisition::Optional => "Optional",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct BomMeta {
    pub gadget_id: String,
    pub kit: String,
    pub revision: String,
    pub printer: String,
    #[serde(default)]
    pub phase1_cameras_included: bool,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MechanicalSection {
    #[serde(default)]
    pub item: Vec<BomItem>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BomItem {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub acquisition: Acquisition,
    #[serde(default)]
    pub kit_ref: Option<String>,
    pub count: u32,
    #[serde(default)]
    pub spare_count: u32,
    #[serde(default)]
    pub mesh: Option<String>,
    pub spec: String,
    pub source: String,
    #[serde(default)]
    pub unverified: bool,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ElectricalConfig {
    pub seeed_driver_dc_passthrough: bool,
    pub leader_supply_nominal_v: f32,
    pub follower_supply_nominal_v: f32,
    pub bus_topology: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PinRating {
    pub component: String,
    pub arm: String,
    pub abs_min_v: f32,
    pub abs_max_v: f32,
    pub nominal_v: f32,
    pub rated_ma: f32,
    pub abs_max_ma: f32,
    #[serde(default)]
    pub unverified: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UncertainParam {
    pub item_id: String,
    pub nominal: f32,
    pub min: f32,
    pub max: f32,
    pub unit: String,
    pub resolution: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BomDocument {
    pub meta: BomMeta,
    pub mechanical: MechanicalSection,
    pub electrical: ElectricalConfig,
    #[serde(default)]
    pub rating: BTreeMap<String, PinRating>,
    #[serde(default)]
    pub uncertain: BTreeMap<String, UncertainParam>,
}

#[derive(Debug, Error)]
pub enum BomError {
    #[error("failed to parse BOM TOML: {0}")]
    Toml(#[from] toml::de::Error),
}

/// Summary metrics for BOM UI badges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BomSummary {
    pub total_items: usize,
    pub owned_kit: usize,
    pub to_buy: usize,
    pub to_print: usize,
    pub optional: usize,
    pub unverified: usize,
}

/// Parses a zero-base BOM TOML string without touching the filesystem.
pub fn parse_bom_str(src: &str) -> Result<BomDocument, BomError> {
    let doc: BomDocument = toml::from_str(src)?;
    Ok(doc)
}

impl BomDocument {
    pub fn items(&self) -> &[BomItem] {
        &self.mechanical.item
    }

    pub fn summary(&self) -> BomSummary {
        let mut s = BomSummary {
            total_items: self.mechanical.item.len(),
            ..BomSummary::default()
        };
        for item in &self.mechanical.item {
            match item.acquisition {
                Acquisition::OwnedKit => s.owned_kit += 1,
                Acquisition::ToBuy => s.to_buy += 1,
                Acquisition::ToPrint => s.to_print += 1,
                Acquisition::Optional => s.optional += 1,
            }
            if item.unverified {
                s.unverified += 1;
            }
        }
        s
    }

    pub fn filter_items(
        &self,
        category: Option<Category>,
        acquisition: Option<Acquisition>,
        only_unverified: bool,
    ) -> Vec<&BomItem> {
        self.mechanical
            .item
            .iter()
            .filter(|item| category.is_none_or(|c| item.category == c))
            .filter(|item| acquisition.is_none_or(|a| item.acquisition == a))
            .filter(|item| !only_unverified || item.unverified)
            .collect()
    }

    pub fn find_item(&self, id: &str) -> Option<&BomItem> {
        self.mechanical.item.iter().find(|item| item.id == id)
    }

    /// Validates structural integrity of all BOM entries, categories, ratings, and uncertain refs.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut ids = HashSet::new();
        let mut seen_cats = HashSet::new();

        for item in &self.mechanical.item {
            if item.id.trim().is_empty() {
                errors.push("BOM item has empty id".to_owned());
            } else if !ids.insert(item.id.clone()) {
                errors.push(format!("duplicate BOM item id '{}'", item.id));
            }
            if item.name.trim().is_empty() {
                errors.push(format!("BOM item '{}' has empty name", item.id));
            }
            if item.count == 0 {
                errors.push(format!("BOM item '{}' must have count >= 1", item.id));
            }
            if item.spec.trim().is_empty() {
                errors.push(format!("BOM item '{}' has empty spec", item.id));
            }
            if item.source.trim().is_empty() {
                errors.push(format!("BOM item '{}' has empty source", item.id));
            }
            seen_cats.insert(item.category);
        }

        for cat in Category::ALL {
            if !seen_cats.contains(&cat) {
                errors.push(format!(
                    "expected at least one BOM item in category '{}'",
                    cat.label()
                ));
            }
        }

        // Verify all 12 servo ratings and safe separation between 7.4V leader and 12V follower.
        for idx in 1..=6 {
            let lkey = format!("leader_servo_{idx}.VDD");
            match self.rating.get(&lkey) {
                None => errors.push(format!("missing pin rating '{lkey}'")),
                Some(r) => {
                    if r.abs_max_v > 8.41 || r.abs_min_v >= r.abs_max_v {
                        errors.push(format!(
                            "invalid leader voltage bounds on '{lkey}': {}..{}",
                            r.abs_min_v, r.abs_max_v
                        ));
                    }
                }
            }
            let fkey = format!("follower_servo_{idx}.VDD");
            match self.rating.get(&fkey) {
                None => errors.push(format!("missing pin rating '{fkey}'")),
                Some(r) => {
                    if r.abs_min_v < 8.99 || r.abs_min_v >= r.abs_max_v {
                        errors.push(format!(
                            "invalid follower voltage bounds on '{fkey}': {}..{}",
                            r.abs_min_v, r.abs_max_v
                        ));
                    }
                }
            }
        }

        for (key, u) in &self.uncertain {
            if !ids.contains(&u.item_id) {
                errors.push(format!(
                    "uncertain entry '{key}' references unknown item_id '{}'",
                    u.item_id
                ));
            }
            if u.min > u.max {
                errors.push(format!("uncertain entry '{key}' has min > max"));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_BOM_TOML;

    #[test]
    fn default_bom_covers_all_eight_categories_and_wrist_cam_mount() {
        let doc = parse_bom_str(DEFAULT_BOM_TOML).expect("parse default BOM");
        doc.validate().expect("default BOM must validate");

        let summary = doc.summary();
        assert!(summary.owned_kit >= 12);
        assert!(summary.to_buy >= 15);
        assert!(summary.to_print >= 15);
        assert!(summary.optional >= 3);
        assert!(summary.unverified >= 10);

        // Phase 1 wrist camera mount & fasteners + optional camera module
        let mount = doc
            .find_item("printed_wrist_cam_mount")
            .expect("printed_wrist_cam_mount present");
        assert_eq!(mount.category, Category::Printed);
        assert_eq!(mount.acquisition, Acquisition::ToPrint);

        let screws = doc
            .find_item("wrist_cam_m3x8_screw")
            .expect("wrist_cam_m3x8_screw present");
        assert_eq!(screws.count, 2);
        assert_eq!(screws.spare_count, 4);

        let nuts = doc
            .find_item("wrist_cam_m3_hex_nut")
            .expect("wrist_cam_m3_hex_nut present");
        assert_eq!(nuts.count, 2);
        assert_eq!(nuts.spare_count, 4);

        let cam = doc
            .find_item("wrist_cam_uvc_32x32")
            .expect("wrist_cam_uvc_32x32 present");
        assert_eq!(cam.acquisition, Acquisition::Optional);
    }

    #[test]
    fn filter_by_category_and_acquisition_works() {
        let doc = parse_bom_str(DEFAULT_BOM_TOML).expect("parse default BOM");
        let to_buy_fasteners =
            doc.filter_items(Some(Category::Fastener), Some(Acquisition::ToBuy), false);
        assert!(to_buy_fasteners.len() >= 4);
        assert!(to_buy_fasteners
            .iter()
            .all(|i| i.category == Category::Fastener && i.acquisition == Acquisition::ToBuy));

        let unverified_tools = doc.filter_items(Some(Category::Tool), None, true);
        assert!(unverified_tools.iter().any(|i| i.id == "table_clamp"));
    }
}
