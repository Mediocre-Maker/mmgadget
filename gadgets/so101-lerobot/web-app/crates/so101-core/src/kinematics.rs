//! Accurate 6-DOF SO-101 forward kinematics derived from upstream
//! `TheRobotStudio/SO-ARM100` (`Simulation/SO101/so101_new_calib.urdf` &
//! `so101_leader_new_calib.urdf`, Apache-2.0).

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Quat, Vec3};

/// Rigid body transform `(rotation, translation)` in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidTransform {
    pub rotation: Quat,
    pub translation: Vec3,
}

impl RigidTransform {
    pub const IDENTITY: Self = Self {
        rotation: Quat::IDENTITY,
        translation: Vec3::ZERO,
    };

    /// Constructs a rigid transform from URDF `xyz` and fixed-axis extrinsic `rpy`
    /// (`Rz(yaw) * Ry(pitch) * Rx(roll)`).
    pub fn from_urdf_xyz_rpy(xyz: [f32; 3], rpy: [f32; 3]) -> Self {
        let q = Quat::from_rotation_z(rpy[2])
            * Quat::from_rotation_y(rpy[1])
            * Quat::from_rotation_x(rpy[0]);
        Self {
            rotation: q.normalize(),
            translation: Vec3::from_array(xyz),
        }
    }

    /// Composes `self * rhs`.
    pub fn mul(self, rhs: Self) -> Self {
        Self {
            rotation: (self.rotation * rhs.rotation).normalize(),
            translation: self.translation + self.rotation * rhs.translation,
        }
    }

    /// Converts a URDF Z-up transform into Bevy Y-up coordinates for `.glb` meshes
    /// that already had `C = Rx(-pi/2)` baked into their vertices by `stl_to_glb.py`.
    ///
    /// Uses conjugation `R_bevy = C * R_urdf * C^-1`, `t_bevy = C * t_urdf`.
    pub fn to_bevy_for_yup_glb(self) -> Self {
        let c = Quat::from_rotation_x(-FRAC_PI_2);
        let c_inv = c.conjugate();
        Self {
            rotation: (c * self.rotation * c_inv).normalize(),
            translation: c * self.translation,
        }
    }

    /// Converts a URDF Z-up transform into Bevy Y-up for primitives defined in URDF local axes.
    pub fn to_bevy_for_zup_primitive(self) -> Self {
        let c = Quat::from_rotation_x(-FRAC_PI_2);
        Self {
            rotation: (c * self.rotation).normalize(),
            translation: c * self.translation,
        }
    }
}

/// Which SO-101 arm variant is being evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmRole {
    Follower,
    Leader,
}

/// Logical kinematic link index in the 7-link serial chain (base + 6 driven links).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkId {
    Base = 0,
    Shoulder = 1,
    UpperArm = 2,
    LowerArm = 3,
    Wrist = 4,
    Gripper = 5,
    JawOrTrigger = 6,
}

/// Metadata and URDF limits for each of the 6 revolute joints.
#[derive(Clone, Copy, Debug)]
pub struct JointSpec {
    pub index: usize,
    pub name: &'static str,
    pub display_name: &'static str,
    pub origin_xyz: [f32; 3],
    pub origin_rpy: [f32; 3],
    pub lower_rad: f32,
    pub upper_rad: f32,
}

/// Exact revolute joint table from `so101_new_calib.urdf` (all joints rotate about local +Z).
pub const FOLLOWER_JOINTS: [JointSpec; 6] = [
    JointSpec {
        index: 0,
        name: "shoulder_pan",
        display_name: "J1 Shoulder Pan",
        origin_xyz: [0.0388353, -8.97657e-9, 0.0624],
        origin_rpy: [PI, 0.0, -PI],
        lower_rad: -1.91986,
        upper_rad: 1.91986,
    },
    JointSpec {
        index: 1,
        name: "shoulder_lift",
        display_name: "J2 Shoulder Lift",
        origin_xyz: [-0.0303992, -0.0182778, -0.0542],
        origin_rpy: [-FRAC_PI_2, -FRAC_PI_2, 0.0],
        lower_rad: -1.74533,
        upper_rad: 1.74533,
    },
    JointSpec {
        index: 2,
        name: "elbow_flex",
        display_name: "J3 Elbow Flex",
        origin_xyz: [-0.11257, -0.028, 0.0],
        origin_rpy: [0.0, 0.0, FRAC_PI_2],
        lower_rad: -1.69,
        upper_rad: 1.69,
    },
    JointSpec {
        index: 3,
        name: "wrist_flex",
        display_name: "J4 Wrist Flex",
        origin_xyz: [-0.1349, 0.0052, 0.0],
        origin_rpy: [0.0, 0.0, -FRAC_PI_2],
        lower_rad: -1.65806,
        upper_rad: 1.65806,
    },
    JointSpec {
        index: 4,
        name: "wrist_roll",
        display_name: "J5 Wrist Roll",
        origin_xyz: [0.0, -0.0611, 0.0181],
        origin_rpy: [FRAC_PI_2, 0.0486795, PI],
        lower_rad: -2.74385,
        upper_rad: 2.84121,
    },
    JointSpec {
        index: 5,
        name: "gripper",
        display_name: "J6 Gripper / Trigger",
        origin_xyz: [0.0202, 0.0188, -0.0234],
        origin_rpy: [FRAC_PI_2, 0.0, 0.0],
        lower_rad: -0.174533,
        upper_rad: 1.74533,
    },
];

/// Leader joint table: J1-J5 are identical to Follower; J6 trigger uses `[0, pi/4]` provisional span.
pub const LEADER_JOINTS: [JointSpec; 6] = [
    FOLLOWER_JOINTS[0],
    FOLLOWER_JOINTS[1],
    FOLLOWER_JOINTS[2],
    FOLLOWER_JOINTS[3],
    FOLLOWER_JOINTS[4],
    JointSpec {
        index: 5,
        name: "gripper",
        display_name: "J6 Leader Trigger",
        origin_xyz: [0.0202, 0.0188, -0.0234],
        origin_rpy: [FRAC_PI_2, 0.0, 0.0],
        lower_rad: 0.0,
        upper_rad: 0.7853982,
    },
];

/// Base vertical offset (meters) so the bottom of `Base_SO101.stl` rests flush at `z = 0` (`y = 0` in Bevy).
pub const BASE_FLOOR_OFFSET_M: f32 = 0.0024;

/// Built-in kinematic presets for the Assembly & 6-DOF FK tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PosePreset {
    Home,
    CalibrateMid,
    Pick,
}

impl PosePreset {
    pub fn label(self) -> &'static str {
        match self {
            PosePreset::Home => "Home",
            PosePreset::CalibrateMid => "Calibrate Mid",
            PosePreset::Pick => "Pick",
        }
    }

    /// Returns 6 joint angles `[j1..j6]` in radians for the Follower arm.
    pub fn follower_angles(self) -> [f32; 6] {
        match self {
            PosePreset::Home => [0.0, -0.52, 0.88, 0.42, 0.0, 0.35],
            PosePreset::CalibrateMid => [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            PosePreset::Pick => [0.38, 0.36, -0.15, 0.85, 0.25, 1.10],
        }
    }

    /// Returns 6 joint angles `[j1..j6]` in radians for the Leader arm.
    pub fn leader_angles(self) -> [f32; 6] {
        let f = self.follower_angles();
        [
            f[0],
            f[1],
            f[2],
            f[3],
            f[4],
            map_follower_to_leader_gripper(f[5]),
        ]
    }
}

/// Maps Follower gripper jaw angle (`-0.1745..1.7453`) into Leader trigger angle (`0..0.7854`).
pub fn map_follower_to_leader_gripper(follower_rad: f32) -> f32 {
    let t = ((follower_rad - FOLLOWER_JOINTS[5].lower_rad)
        / (FOLLOWER_JOINTS[5].upper_rad - FOLLOWER_JOINTS[5].lower_rad))
        .clamp(0.0, 1.0);
    LEADER_JOINTS[5].lower_rad + t * (LEADER_JOINTS[5].upper_rad - LEADER_JOINTS[5].lower_rad)
}

/// Maps Leader trigger angle (`0..0.7854`) into Follower gripper jaw angle (`-0.1745..1.7453`).
pub fn map_leader_to_follower_gripper(leader_rad: f32) -> f32 {
    let t = ((leader_rad - LEADER_JOINTS[5].lower_rad)
        / (LEADER_JOINTS[5].upper_rad - LEADER_JOINTS[5].lower_rad))
        .clamp(0.0, 1.0);
    FOLLOWER_JOINTS[5].lower_rad
        + t * (FOLLOWER_JOINTS[5].upper_rad - FOLLOWER_JOINTS[5].lower_rad)
}

/// Clamps 6 joint angles to the URDF limits for the specified arm.
pub fn clamp_angles(role: ArmRole, q: [f32; 6]) -> [f32; 6] {
    let specs = match role {
        ArmRole::Follower => &FOLLOWER_JOINTS,
        ArmRole::Leader => &LEADER_JOINTS,
    };
    let mut out = q;
    for i in 0..6 {
        out[i] = out[i].clamp(specs[i].lower_rad, specs[i].upper_rad);
    }
    out
}

/// Forward kinematics output for all 7 links + end-effector TCP in URDF Z-up meters.
#[derive(Clone, Debug)]
pub struct ArmFkState {
    pub links: [RigidTransform; 7],
    pub tcp: RigidTransform,
}

/// Evaluates forward kinematics for all 7 links and the TCP frame in URDF Z-up meters,
/// with the base raised by `BASE_FLOOR_OFFSET_M` so `Base_SO101` sits flush at `z = 0`.
pub fn forward_kinematics(role: ArmRole, raw_q: [f32; 6]) -> ArmFkState {
    let q = clamp_angles(role, raw_q);
    let specs = match role {
        ArmRole::Follower => &FOLLOWER_JOINTS,
        ArmRole::Leader => &LEADER_JOINTS,
    };

    let mut links = [RigidTransform::IDENTITY; 7];
    links[0] = RigidTransform {
        rotation: Quat::IDENTITY,
        translation: Vec3::new(0.0, 0.0, BASE_FLOOR_OFFSET_M),
    };

    for i in 0..6 {
        let j = &specs[i];
        let origin_tf = RigidTransform::from_urdf_xyz_rpy(j.origin_xyz, j.origin_rpy);
        let rot_tf = RigidTransform {
            rotation: Quat::from_rotation_z(q[i]),
            translation: Vec3::ZERO,
        };
        links[i + 1] = links[i].mul(origin_tf).mul(rot_tf);
    }

    let tcp_local = match role {
        ArmRole::Follower => {
            RigidTransform::from_urdf_xyz_rpy([-0.0079, -0.000218121, -0.0981274], [0.0, PI, 0.0])
        }
        ArmRole::Leader => RigidTransform::from_urdf_xyz_rpy(
            [-0.048839837, 4.2470966e-7, -0.06746696],
            [0.0, PI, 0.0],
        ),
    };
    let tcp = links[LinkId::Gripper as usize].mul(tcp_local);

    ArmFkState { links, tcp }
}

/// A 3D printed `.glb` mesh attached to one of the 7 kinematic links.
#[derive(Clone, Copy, Debug)]
pub struct PrintedMeshAttachment {
    pub link: LinkId,
    pub mesh_stem: &'static str,
    pub bom_id: &'static str,
    pub origin_xyz: [f32; 3],
    pub origin_rpy: [f32; 3],
}

/// A procedural STS3215 servo housing attached to one of the links (indexed 1..=6).
#[derive(Clone, Copy, Debug)]
pub struct ServoAttachment {
    pub servo_index: u8,
    pub link: LinkId,
    pub origin_xyz: [f32; 3],
    pub origin_rpy: [f32; 3],
}

/// Returns the exact printed `.glb` visual attachments for the Follower or Leader arm.
pub fn printed_attachments(role: ArmRole) -> Vec<PrintedMeshAttachment> {
    let mut parts = vec![
        // base_link
        PrintedMeshAttachment {
            link: LinkId::Base,
            mesh_stem: "Base_SO101",
            bom_id: "print_base",
            origin_xyz: [-0.00636471, -8.97657e-9, -0.0024],
            origin_rpy: [FRAC_PI_2, 0.0, FRAC_PI_2],
        },
        PrintedMeshAttachment {
            link: LinkId::Base,
            mesh_stem: "Base_motor_holder_SO101",
            bom_id: "print_base_motor_holder",
            origin_xyz: [-0.00636471, -9.94414e-5, -0.0024],
            origin_rpy: [FRAC_PI_2, 0.0, FRAC_PI_2],
        },
        PrintedMeshAttachment {
            link: LinkId::Base,
            mesh_stem: "Seeedstudio_Mounting_Plate_SO101",
            bom_id: "print_seeed_plate",
            origin_xyz: [-0.0309827, -0.000199441, 0.0474],
            origin_rpy: [FRAC_PI_2, 0.0, FRAC_PI_2],
        },
        // shoulder_link
        PrintedMeshAttachment {
            link: LinkId::Shoulder,
            mesh_stem: "Motor_holder_SO101_Base",
            bom_id: "print_motor_holder_base",
            origin_xyz: [-0.0675992, -0.000177759, 0.0158499],
            origin_rpy: [FRAC_PI_2, -FRAC_PI_2, 0.0],
        },
        PrintedMeshAttachment {
            link: LinkId::Shoulder,
            mesh_stem: "Rotation_Pitch_SO101",
            bom_id: "print_rotation_pitch",
            origin_xyz: [0.0122008, 2.22413e-5, 0.0464],
            origin_rpy: [-FRAC_PI_2, 0.0, 0.0],
        },
        // upper_arm_link
        PrintedMeshAttachment {
            link: LinkId::UpperArm,
            mesh_stem: "Upper_arm_SO101",
            bom_id: "print_upper_arm",
            origin_xyz: [-0.065085, 0.012, 0.0182],
            origin_rpy: [PI, 0.0, 0.0],
        },
        // lower_arm_link
        PrintedMeshAttachment {
            link: LinkId::LowerArm,
            mesh_stem: "Under_arm_SO101",
            bom_id: "print_under_arm",
            origin_xyz: [-0.0648499, -0.032, 0.0182],
            origin_rpy: [PI, 0.0, 0.0],
        },
        PrintedMeshAttachment {
            link: LinkId::LowerArm,
            mesh_stem: "Motor_holder_SO101_Wrist",
            bom_id: "print_motor_holder_wrist",
            origin_xyz: [-0.0648499, -0.032, 0.018],
            origin_rpy: [-PI, 0.0, 0.0],
        },
        // wrist_link
        PrintedMeshAttachment {
            link: LinkId::Wrist,
            mesh_stem: "Wrist_Roll_Pitch_SO101",
            bom_id: "print_wrist_roll_pitch",
            origin_xyz: [0.0, -0.028, 0.0181],
            origin_rpy: [-FRAC_PI_2, -FRAC_PI_2, 0.0],
        },
    ];

    match role {
        ArmRole::Follower => {
            parts.push(PrintedMeshAttachment {
                link: LinkId::Gripper,
                mesh_stem: "Wrist_Roll_Follower_SO101",
                bom_id: "print_wrist_roll_follower",
                origin_xyz: [0.0, -0.000218214, 0.000949706],
                origin_rpy: [-PI, 0.0, 0.0],
            });
            parts.push(PrintedMeshAttachment {
                link: LinkId::JawOrTrigger,
                mesh_stem: "Moving_Jaw_SO101",
                bom_id: "print_moving_jaw",
                origin_xyz: [0.0, 0.0, 0.0189],
                origin_rpy: [0.0, 0.0, 0.0],
            });
        }
        ArmRole::Leader => {
            parts.push(PrintedMeshAttachment {
                link: LinkId::Gripper,
                mesh_stem: "Wrist_Roll_SO101",
                bom_id: "print_wrist_roll_leader",
                origin_xyz: [0.0, 0.0, 0.0],
                origin_rpy: [PI, 0.0, 0.0],
            });
            parts.push(PrintedMeshAttachment {
                link: LinkId::Gripper,
                mesh_stem: "Handle_SO101",
                bom_id: "print_handle_leader",
                origin_xyz: [0.0, 0.0, 0.0],
                origin_rpy: [PI, 0.0, 0.0],
            });
            parts.push(PrintedMeshAttachment {
                link: LinkId::JawOrTrigger,
                mesh_stem: "Trigger_SO101",
                bom_id: "print_trigger_leader",
                origin_xyz: [0.0, 0.0, 0.0],
                origin_rpy: [PI, 0.0, 2.443461],
            });
        }
    }

    parts
}

/// Exact URDF positions for the 6 STS3215 servos on each arm.
pub const SERVO_ATTACHMENTS: [ServoAttachment; 6] = [
    ServoAttachment {
        servo_index: 1,
        link: LinkId::Base,
        origin_xyz: [0.0263353, 0.0, 0.0437],
        origin_rpy: [0.0, 0.0, 0.0],
    },
    ServoAttachment {
        servo_index: 2,
        link: LinkId::Shoulder,
        origin_xyz: [-0.0303992, 0.000422241, -0.0417],
        origin_rpy: [FRAC_PI_2, FRAC_PI_2, 0.0],
    },
    ServoAttachment {
        servo_index: 3,
        link: LinkId::UpperArm,
        origin_xyz: [-0.11257, -0.0155, 0.0187],
        origin_rpy: [-PI, 0.0, -FRAC_PI_2],
    },
    ServoAttachment {
        servo_index: 4,
        link: LinkId::LowerArm,
        origin_xyz: [-0.1224, 0.0052, 0.0187],
        origin_rpy: [-PI, 0.0, -PI],
    },
    ServoAttachment {
        servo_index: 5,
        link: LinkId::Wrist,
        origin_xyz: [0.0, -0.0424, 0.0306],
        origin_rpy: [FRAC_PI_2, FRAC_PI_2, 0.0],
    },
    ServoAttachment {
        servo_index: 6,
        link: LinkId::Gripper,
        origin_xyz: [0.0077, 0.0001, -0.0234],
        origin_rpy: [-FRAC_PI_2, 0.0, 0.0],
    },
];

/// Dimensions of an STS3215 servo housing in URDF local meters (`X, Y, Z`) from upstream CAD.
pub const STS3215_SIZE_M: [f32; 3] = [0.0454, 0.0248, 0.0396];
pub const STS3215_CENTER_OFFSET_M: [f32; 3] = [0.0, 0.0, 0.0004];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibrate_mid_pose_stands_upright_above_workbench() {
        let fk = forward_kinematics(ArmRole::Follower, PosePreset::CalibrateMid.follower_angles());
        // In so101_new_calib.urdf, q = 0 is the L-shaped mid-calibration pose (shoulder upright, forearm forward)
        assert!(fk.links[0].translation.z > 0.0);
        assert!(fk.links[1].translation.z > fk.links[0].translation.z);
        assert!(fk.links[2].translation.z > fk.links[1].translation.z);
        assert!(fk.links[3].translation.z > fk.links[2].translation.z);
        assert!(
            fk.tcp.translation.z > 0.20,
            "expected CalibrateMid TCP z > 0.20m, got {}",
            fk.tcp.translation.z
        );
    }

    #[test]
    fn home_and_pick_presets_stay_within_limits_and_above_floor() {
        for preset in [PosePreset::Home, PosePreset::CalibrateMid, PosePreset::Pick] {
            let f = forward_kinematics(ArmRole::Follower, preset.follower_angles());
            let l = forward_kinematics(ArmRole::Leader, preset.leader_angles());
            for link in f.links.iter().chain(l.links.iter()) {
                assert!(
                    link.translation.z > -0.01,
                    "preset {:?} had link below workbench: {:?}",
                    preset,
                    link.translation
                );
            }
            // In Bevy Y-up, vertical height maps to +Y
            let tcp_bevy = f.tcp.to_bevy_for_yup_glb();
            assert!(
                tcp_bevy.translation.y > 0.03,
                "preset {:?} TCP Bevy Y too low: {:?}",
                preset,
                tcp_bevy.translation
            );
        }
    }

    #[test]
    fn shoulder_pan_rotates_tcp_horizontally_around_world_up() {
        let q0 = PosePreset::Home.follower_angles();
        let mut q1 = q0;
        q1[0] += 0.7;
        let fk0 = forward_kinematics(ArmRole::Follower, q0);
        let fk1 = forward_kinematics(ArmRole::Follower, q1);
        // Height Z should remain invariant under pure shoulder_pan rotation
        assert!((fk0.tcp.translation.z - fk1.tcp.translation.z).abs() < 1e-4);
        // Horizontal position must change significantly
        let dx = fk1.tcp.translation.x - fk0.tcp.translation.x;
        let dy = fk1.tcp.translation.y - fk0.tcp.translation.y;
        assert!((dx * dx + dy * dy).sqrt() > 0.05);
    }

    #[test]
    fn conjugation_preserves_composition_and_maps_urdf_z_to_bevy_y() {
        let a = RigidTransform::from_urdf_xyz_rpy([0.1, 0.2, 0.3], [0.3, -0.4, 0.5]);
        let b = RigidTransform::from_urdf_xyz_rpy([-0.05, 0.08, 0.12], [0.7, 0.2, -0.6]);
        let ab_bevy = a.mul(b).to_bevy_for_yup_glb();
        let a_bevy_mul_b_bevy = a.to_bevy_for_yup_glb().mul(b.to_bevy_for_yup_glb());
        assert!((ab_bevy.translation - a_bevy_mul_b_bevy.translation).length() < 1e-5);
        assert!(ab_bevy.rotation.dot(a_bevy_mul_b_bevy.rotation).abs() > 0.99999);

        let up_urdf = RigidTransform {
            rotation: Quat::IDENTITY,
            translation: Vec3::new(0.0, 0.0, 0.5),
        };
        let up_bevy = up_urdf.to_bevy_for_yup_glb();
        assert!((up_bevy.translation - Vec3::new(0.0, 0.5, 0.0)).length() < 1e-6);
    }

    #[test]
    fn follower_and_leader_attachment_counts_match_individual_parts() {
        assert_eq!(printed_attachments(ArmRole::Follower).len(), 11);
        assert_eq!(printed_attachments(ArmRole::Leader).len(), 12);
    }
}
