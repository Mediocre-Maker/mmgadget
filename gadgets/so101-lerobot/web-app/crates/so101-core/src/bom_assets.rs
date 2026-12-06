//! Complete 1-to-1 mapping from every `bom/so101_pro.toml` item to its real `.glb` mesh,
//! exact Y-up meter local bounding box, and workbench layout placements.

use crate::picking::LocalAabb;

/// Authoring source track for each 3D BOM mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetTrack {
    /// Upstream TheRobotStudio/SO-ARM100 Apache-2.0 STL converted via `stl_to_glb.py`.
    UpstreamPrintedStl,
    /// Authored in Forma-Pipe (`mmcad 0.4.1`) and PBR-shaded in Blender 5.x.
    MmcadForma,
    /// Authored offline in CadQuery 2.8.0 and PBR-shaded/instanced in Blender 5.x.
    CadQueryOffline,
    /// Modeled and PBR-shaded directly in Blender 5.x `bpy`.
    BlenderPbr,
}

/// A single visible 3D instance spawned on the BOM workbench for a BOM item.
#[derive(Clone, Copy, Debug)]
pub struct WorkbenchPlacement {
    pub bom_id: &'static str,
    /// Asset path relative to Bevy `assets/` (`meshes/<stem>.glb` or `meshes/bom/<name>.glb`).
    pub glb_path: &'static str,
    pub track: AssetTrack,
    /// True for single-material printed parts rendered with Follower (white) or Leader (charcoal) PLA+.
    pub is_printed_pla: bool,
    pub printed_is_white: bool,
    /// Exact Y-up meter local AABB of the `.glb` geometry.
    pub local_min: [f32; 3],
    pub local_max: [f32; 3],
    /// Workbench XZ placement `(x, z)` in meters; item is grounded flush at `y = 0`.
    pub bench_xz: [f32; 2],
    /// Rotation around +Y in degrees for ergonomic workbench presentation.
    pub rot_y_deg: f32,
    /// Uniform display scale on the BOM workbench (1.0 = exact 1:1 physical meters).
    pub scale: f32,
}

impl WorkbenchPlacement {
    pub fn local_aabb(&self) -> LocalAabb {
        LocalAabb::from_arrays(self.local_min, self.local_max)
    }

    /// Translation offset applied to the mesh root so its AABB center in X/Z sits at
    /// `bench_xz` and its bottom sits flush at `y = 0.0`.
    pub fn grounded_world_translation(&self) -> [f32; 3] {
        let cx = 0.5 * (self.local_min[0] + self.local_max[0]) * self.scale;
        let cz = 0.5 * (self.local_min[2] + self.local_max[2]) * self.scale;
        let rad = self.rot_y_deg.to_radians();
        let (s, c) = rad.sin_cos();
        // Rotate local (cx, cz) by Ry(rad): x' = cx*c + cz*s, z' = -cx*s + cz*c
        let rcx = cx * c + cz * s;
        let rcz = -cx * s + cz * c;
        [
            self.bench_xz[0] - rcx,
            -self.local_min[1] * self.scale,
            self.bench_xz[1] - rcz,
        ]
    }
}

/// Complete BOM workbench layout covering all 55 items in `bom/so101_pro.toml` with
/// real `.glb` assets (zero placeholder primitives).
pub const BOM_WORKBENCH_PLACEMENTS: &[WorkbenchPlacement] = &[
    // =========================================================================
    // ZONE 1 (Back Row, Z = -0.35): Printed Follower Parts (White PLA+)
    // =========================================================================
    WorkbenchPlacement {
        bom_id: "print_base",
        glb_path: "meshes/Base_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.05546, -0.016, -0.072],
        local_max: [0.05546, 0.071, 0.0],
        bench_xz: [-0.58, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_upper_arm",
        glb_path: "meshes/Upper_arm_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.06508, -0.0356, -0.0245],
        local_max: [0.07706, 0.0317, 0.0],
        bench_xz: [-0.42, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_under_arm",
        glb_path: "meshes/Under_arm_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.05385, -0.0342, 0.02],
        local_max: [0.07685, 0.0302, 0.044],
        bench_xz: [-0.25, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_rotation_pitch",
        glb_path: "meshes/Rotation_Pitch_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.0598, -0.023, -0.0844],
        local_max: [0.0, 0.023, -0.0002],
        bench_xz: [-0.11, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_base_motor_holder",
        glb_path: "meshes/Base_motor_holder_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.02235, -0.0208, -0.0695],
        local_max: [0.02529, 0.0594, -0.0381],
        bench_xz: [-0.01, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_motor_holder_base",
        glb_path: "meshes/Motor_holder_SO101_Base.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.05385, -0.02888, 0.017],
        local_max: [-0.02585, 0.0262, 0.0551],
        bench_xz: [0.07, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_motor_holder_wrist",
        glb_path: "meshes/Motor_holder_SO101_Wrist.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.05385, -0.03019, 0.017],
        local_max: [-0.02585, 0.0262, 0.0539],
        bench_xz: [0.15, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_wrist_roll_pitch",
        glb_path: "meshes/Wrist_Roll_Pitch_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.0271, -0.03783, -0.01566],
        local_max: [0.0352, 0.04, 0.02],
        bench_xz: [0.24, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_wrist_roll_follower",
        glb_path: "meshes/Wrist_Roll_Follower_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.0352, -0.00005, -0.02778],
        local_max: [0.03, 0.10537, 0.02422],
        bench_xz: [0.34, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_moving_jaw",
        glb_path: "meshes/Moving_Jaw_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.0123, -0.024, -0.00999],
        local_max: [0.01, 0.024, 0.082],
        bench_xz: [0.44, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "printed_wrist_cam_mount",
        glb_path: "meshes/SO-ARM101_camera_wrist_mount.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.06409, 0.0, 0.0035],
        local_max: [0.002, 0.035, 0.04609],
        bench_xz: [0.54, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_seeed_plate",
        glb_path: "meshes/Seeedstudio_Mounting_Plate_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [-0.0255, 0.0, -0.021],
        local_max: [0.0255, 0.0076, 0.021],
        bench_xz: [0.64, -0.35],
        rot_y_deg: 0.0,
        scale: 1.0,
    },

    // =========================================================================
    // ZONE 2 (Mid-Back Row, Z = -0.19): Leader Printed Parts, Cam, Storage, Spools
    // =========================================================================
    WorkbenchPlacement {
        bom_id: "print_wrist_roll_leader",
        glb_path: "meshes/Wrist_Roll_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: false,
        local_min: [-0.0352, -0.001, -0.028],
        local_max: [0.03, 0.04185, 0.024],
        bench_xz: [-0.60, -0.19],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_handle_leader",
        glb_path: "meshes/Handle_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: false,
        local_min: [-0.09388, 0.0367, -0.0125],
        local_max: [-0.00575, 0.09677, 0.0125],
        bench_xz: [-0.49, -0.19],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_trigger_leader",
        glb_path: "meshes/Trigger_SO101.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: false,
        local_min: [-0.03199, -0.026, -0.01],
        local_max: [0.00999, 0.006, 0.051],
        bench_xz: [-0.38, -0.19],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_mount_helper",
        glb_path: "meshes/mount_helper_v2.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: false,
        local_min: [-0.05386, -0.045, 0.0],
        local_max: [-0.01585, 0.045, 0.07],
        bench_xz: [-0.29, -0.19],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "print_tolerance_gauges",
        glb_path: "meshes/Gauge_0.glb",
        track: AssetTrack::UpstreamPrintedStl,
        is_printed_pla: true,
        printed_is_white: true,
        local_min: [0.0, 0.0, -0.0347],
        local_max: [0.05124, 0.01, 0.0],
        bench_xz: [-0.19, -0.19],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "wrist_cam_uvc_32x32",
        glb_path: "meshes/bom/uvc_camera_32x32.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.016, 0.0, -0.016],
        local_max: [0.016, 0.0232, 0.016],
        bench_xz: [-0.09, -0.19],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "filament_dry_storage",
        glb_path: "meshes/bom/filament_storage_bag.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.064, 0.0, -0.049],
        local_max: [0.064, 0.01385, 0.049],
        bench_xz: [0.05, -0.19],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "filament_pla_plus",
        glb_path: "meshes/bom/pla_spool_white.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.1, 0.0, -0.1],
        local_max: [0.1, 0.066, 0.1],
        bench_xz: [0.24, -0.19],
        rot_y_deg: 0.0,
        scale: 0.68,
    },
    WorkbenchPlacement {
        bom_id: "filament_pla_plus",
        glb_path: "meshes/bom/pla_spool_black.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.1, 0.0, -0.1],
        local_max: [0.1, 0.066, 0.1],
        bench_xz: [0.40, -0.19],
        rot_y_deg: 25.0,
        scale: 0.68,
    },
    WorkbenchPlacement {
        bom_id: "support_for_pla",
        glb_path: "meshes/bom/pla_spool_support.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.1, 0.0, -0.1],
        local_max: [0.1, 0.066, 0.1],
        bench_xz: [0.56, -0.19],
        rot_y_deg: 50.0,
        scale: 0.68,
    },

    // =========================================================================
    // ZONE 3 (Center Row, Z = -0.02): Motor Kit Pro — Servos, Horns, Boards, PSUs
    // =========================================================================
    WorkbenchPlacement {
        bom_id: "servo_f1_f6",
        glb_path: "meshes/bom/sts3215_servo_12v.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.61, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_f1_f6",
        glb_path: "meshes/bom/sts3215_servo_12v.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.55, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_f1_f6",
        glb_path: "meshes/bom/sts3215_servo_12v.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.49, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_l2",
        glb_path: "meshes/bom/sts3215_servo_7v4.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.41, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_l1_l3",
        glb_path: "meshes/bom/sts3215_servo_7v4.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.34, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_l1_l3",
        glb_path: "meshes/bom/sts3215_servo_7v4.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.28, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_l4_l6",
        glb_path: "meshes/bom/sts3215_servo_7v4.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.20, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_l4_l6",
        glb_path: "meshes/bom/sts3215_servo_7v4.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0227, 0.0, -0.01245],
        local_max: [0.0227, 0.0396, 0.01245],
        bench_xz: [-0.14, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "servo_horns_kit",
        glb_path: "meshes/bom/servo_horn_set.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0249, 0.0, -0.023],
        local_max: [0.0249, 0.005, 0.023],
        bench_xz: [-0.05, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "ctrl_board_seeed",
        glb_path: "meshes/bom/seeed_driver_board.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.022, 0.0, -0.01825],
        local_max: [0.022, 0.0126, 0.01825],
        bench_xz: [0.04, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "ctrl_board_seeed",
        glb_path: "meshes/bom/seeed_driver_board.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.022, 0.0, -0.01825],
        local_max: [0.022, 0.0126, 0.01825],
        bench_xz: [0.10, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "psu_12v_follower",
        glb_path: "meshes/bom/psu_12v_brick.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0507, 0.0, -0.0223],
        local_max: [0.0507, 0.0304, 0.0223],
        bench_xz: [0.22, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "psu_5v_leader",
        glb_path: "meshes/bom/psu_5v_brick.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0507, 0.0, -0.0223],
        local_max: [0.0507, 0.0304, 0.0223],
        bench_xz: [0.35, -0.02],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "ac_plug_adapter",
        glb_path: "meshes/bom/kr_plug_adapter.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.03485, 0.0, -0.021],
        local_max: [0.03485, 0.03775, 0.021],
        bench_xz: [0.48, -0.02],
        rot_y_deg: 15.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "cable_usbc",
        glb_path: "meshes/bom/usb_c_cable.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.073, 0.0, -0.03048],
        local_max: [0.073, 0.016, 0.03048],
        bench_xz: [0.60, -0.01],
        rot_y_deg: 90.0,
        scale: 1.0,
    },

    // =========================================================================
    // ZONE 4 (Mid-Front Row, Z = +0.13): Cables, Safety Tape, Fastener Trays
    // =========================================================================
    WorkbenchPlacement {
        bom_id: "cable_3pin_bus",
        glb_path: "meshes/bom/servo_3pin_cable.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0705, 0.0, -0.01734],
        local_max: [0.0705, 0.0052, 0.01734],
        bench_xz: [-0.57, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "cable_dc_pigtail",
        glb_path: "meshes/bom/dc_pigtail_cable.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0702, 0.0, -0.01637],
        local_max: [0.0702, 0.0135, 0.01637],
        bench_xz: [-0.41, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "cable_ties",
        glb_path: "meshes/bom/cable_ties.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.05041, 0.0, -0.03044],
        local_max: [0.05041, 0.00804, 0.03044],
        bench_xz: [-0.26, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "safety_labeling_kit",
        glb_path: "meshes/bom/safety_tape_marker.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.05928, 0.0, -0.03328],
        local_max: [0.05928, 0.01839, 0.03328],
        bench_xz: [-0.12, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "board_mount_hw",
        glb_path: "meshes/bom/fastener_board_standoffs.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.03128, 0.0, -0.02232],
        local_max: [0.03128, 0.0165, 0.02232],
        bench_xz: [0.01, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "screw_m3x6_kit",
        glb_path: "meshes/bom/fastener_m3x6_kit.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.03496, 0.0, -0.02418],
        local_max: [0.03496, 0.012, 0.02418],
        bench_xz: [0.10, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "screw_m2_kit",
        glb_path: "meshes/bom/fastener_m2_kit.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.03312, 0.0, -0.02294],
        local_max: [0.03312, 0.0117, 0.02294],
        bench_xz: [0.19, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "spare_m3x6",
        glb_path: "meshes/bom/fastener_spare_m3x6.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0414, 0.0, -0.0279],
        local_max: [0.0414, 0.0135, 0.0279],
        bench_xz: [0.29, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "spare_m2_assortment",
        glb_path: "meshes/bom/fastener_spare_m2.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0414, 0.0, -0.0279],
        local_max: [0.0414, 0.0135, 0.0279],
        bench_xz: [0.40, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "wrist_cam_m3x8_screw",
        glb_path: "meshes/bom/fastener_m3x8_cam.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.02177, 0.0, -0.0161],
        local_max: [0.02177, 0.0084, 0.0161],
        bench_xz: [0.49, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "wrist_cam_m3_hex_nut",
        glb_path: "meshes/bom/fastener_m3_hex_nut.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.021, 0.0, -0.016],
        local_max: [0.021, 0.0048, 0.016],
        bench_xz: [0.56, 0.13],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "threadlocker_vc3",
        glb_path: "meshes/bom/threadlocker_bottle.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0129, 0.0, -0.0129],
        local_max: [0.0129, 0.075, 0.0129],
        bench_xz: [0.63, 0.11],
        rot_y_deg: 0.0,
        scale: 1.0,
    },

    // =========================================================================
    // ZONE 5 (Front Row, Z = +0.30): Clamps, Precision Hand Tools, Meter, Strip
    // =========================================================================
    WorkbenchPlacement {
        bom_id: "table_clamp",
        glb_path: "meshes/bom/table_clamp.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.055, 0.0, -0.045],
        local_max: [0.055, 0.0164, 0.045],
        bench_xz: [-0.58, 0.30],
        rot_y_deg: 12.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "table_clamp",
        glb_path: "meshes/bom/table_clamp.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.055, 0.0, -0.045],
        local_max: [0.055, 0.0164, 0.045],
        bench_xz: [-0.45, 0.30],
        rot_y_deg: -10.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "stock_desk_protector",
        glb_path: "meshes/bom/desk_protector_pads.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.03683, 0.0, -0.02551],
        local_max: [0.03683, 0.0132, 0.02551],
        bench_xz: [-0.34, 0.30],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "driver_ph0_ph1",
        glb_path: "meshes/bom/screwdriver_phillips.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.0875, 0.0, -0.00739],
        local_max: [0.0875, 0.01447, 0.00739],
        bench_xz: [-0.25, 0.30],
        rot_y_deg: 78.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "small_flathead_driver",
        glb_path: "meshes/bom/flathead_screwdriver.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.08125, 0.0, -0.00618],
        local_max: [0.08125, 0.01218, 0.00618],
        bench_xz: [-0.20, 0.30],
        rot_y_deg: 78.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "precision_tweezers",
        glb_path: "meshes/bom/precision_tweezers.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.06063, 0.0, -0.0063],
        local_max: [0.06063, 0.00672, 0.0063],
        bench_xz: [-0.15, 0.30],
        rot_y_deg: 80.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "flush_cutter",
        glb_path: "meshes/bom/flush_cutter.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.06374, 0.0, -0.02485],
        local_max: [0.06374, 0.0085, 0.02485],
        bench_xz: [-0.08, 0.30],
        rot_y_deg: 76.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "needle_nose_pliers",
        glb_path: "meshes/bom/needle_nose_pliers.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.06735, 0.0, -0.02655],
        local_max: [0.06735, 0.0092, 0.02655],
        bench_xz: [0.01, 0.30],
        rot_y_deg: 76.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "deburr_sandpaper",
        glb_path: "meshes/bom/deburr_sandpaper.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.06057, 0.0, -0.0354],
        local_max: [0.06057, 0.01517, 0.0354],
        bench_xz: [0.13, 0.30],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "bed_scraper",
        glb_path: "meshes/bom/bed_scraper.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.053, 0.0, -0.023],
        local_max: [0.053, 0.0125, 0.023],
        bench_xz: [0.26, 0.30],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "bed_clean_consumables",
        glb_path: "meshes/bom/ipa_cleaning_kit.glb",
        track: AssetTrack::BlenderPbr,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.05746, 0.0, -0.02827],
        local_max: [0.05746, 0.1075, 0.02827],
        bench_xz: [0.39, 0.30],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "multimeter",
        glb_path: "meshes/bom/multimeter.glb",
        track: AssetTrack::CadQueryOffline,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.036, 0.0, -0.067],
        local_max: [0.036, 0.0355, 0.067],
        bench_xz: [0.50, 0.30],
        rot_y_deg: 0.0,
        scale: 1.0,
    },
    WorkbenchPlacement {
        bom_id: "power_strip",
        glb_path: "meshes/bom/power_strip.glb",
        track: AssetTrack::MmcadForma,
        is_printed_pla: false,
        printed_is_white: false,
        local_min: [-0.1055, 0.0, -0.032],
        local_max: [0.1055, 0.03295, 0.032],
        bench_xz: [0.62, 0.29],
        rot_y_deg: 90.0,
        scale: 1.0,
    },
];

/// Returns the first matching `.glb` asset path for any BOM item ID.
pub fn glb_path_for_bom_id(bom_id: &str) -> Option<&'static str> {
    BOM_WORKBENCH_PLACEMENTS
        .iter()
        .find(|p| p.bom_id == bom_id)
        .map(|p| p.glb_path)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::{DEFAULT_BOM_TOML, bom::parse_bom_str};

    #[test]
    fn every_bom_item_maps_to_valid_glb_asset_with_positive_bounds() {
        let doc = parse_bom_str(DEFAULT_BOM_TOML).expect("parse default BOM");
        let mapped_ids: HashSet<&str> = BOM_WORKBENCH_PLACEMENTS.iter().map(|p| p.bom_id).collect();
        let bom_ids: HashSet<&str> = doc.items().iter().map(|i| i.id.as_str()).collect();

        for item in doc.items() {
            assert!(
                mapped_ids.contains(item.id.as_str()),
                "BOM item '{}' is missing a 3D workbench GLB placement!",
                item.id
            );
            let path = glb_path_for_bom_id(&item.id).expect("asset path");
            assert!(
                path.ends_with(".glb") && path.starts_with("meshes/"),
                "BOM item '{}' has invalid asset path '{}'",
                item.id,
                path
            );
            if item.mesh.is_none() {
                assert!(
                    path.starts_with("meshes/bom/"),
                    "non-printed BOM item '{}' must map to meshes/bom/*.glb, got '{}'",
                    item.id,
                    path
                );
            }
        }

        for p in BOM_WORKBENCH_PLACEMENTS {
            assert!(
                bom_ids.contains(p.bom_id),
                "workbench placement references unknown BOM ID '{}'",
                p.bom_id
            );
            for axis in 0..3 {
                assert!(
                    p.local_max[axis] > p.local_min[axis],
                    "placement '{}' has degenerate AABB on axis {}",
                    p.bom_id,
                    axis
                );
            }
            assert!(p.scale > 0.0);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn all_referenced_non_printed_bom_glbs_exist_and_have_gltf_magic() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let assets_dir = manifest_dir.join("../../web/assets");
        let mut checked = HashSet::new();
        for p in BOM_WORKBENCH_PLACEMENTS {
            if p.glb_path.starts_with("meshes/bom/") && checked.insert(p.glb_path) {
                let full = assets_dir.join(p.glb_path);
                let bytes = std::fs::read(&full).unwrap_or_else(|e| {
                    panic!("missing BOM GLB '{}' at {}: {e}", p.glb_path, full.display())
                });
                assert!(
                    bytes.len() > 20 && &bytes[..4] == b"glTF",
                    "BOM GLB '{}' lacks valid glTF magic header",
                    p.glb_path
                );
            }
        }
        assert!(
            checked.len() >= 34,
            "expected at least 34 unique non-printed BOM GLBs, checked {}",
            checked.len()
        );
    }
}
