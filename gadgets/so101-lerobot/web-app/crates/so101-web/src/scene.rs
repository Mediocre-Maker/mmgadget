//! 3D studio scene construction, URDF FK updates, live 12V/5V bus visuals, and 3D BOM workbench.

use std::collections::HashMap;

use bevy::{
    camera::{CameraOutputMode, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    light::{CascadeShadowConfigBuilder, GlobalAmbientLight, NotShadowCaster},
    prelude::*,
    render::{render_resource::BlendState, renderer::RenderAdapterInfo},
};
use bevy_egui::{EguiGlobalSettings, PrimaryEguiContext};
use so101_core::kinematics::{
    ArmRole, LinkId, RigidTransform, SERVO_ATTACHMENTS, STS3215_CENTER_OFFSET_M, STS3215_SIZE_M,
    forward_kinematics, printed_attachments,
};

use crate::{
    camera::OrbitCamera,
    state::{AppState, AppTab},
};

/// Horizontal offset separating Leader (left) and Follower (right) bases on the studio bench.
pub const LEADER_BASE_X: f32 = -0.175;
pub const FOLLOWER_BASE_X: f32 = 0.175;

#[derive(Component)]
pub struct AssemblySceneRoot;

#[derive(Component)]
pub struct KitSceneRoot;

#[derive(Component)]
pub struct ArmPrintedPart {
    pub role: ArmRole,
    pub link: LinkId,
    pub local_urdf: RigidTransform,
}

#[derive(Component)]
pub struct ArmServoPart {
    pub role: ArmRole,
    pub servo_index: u8,
    pub link: LinkId,
    pub local_urdf: RigidTransform,
}

#[derive(Component)]
pub struct ArmBoardPart {
    pub role: ArmRole,
}

#[derive(Component)]
pub struct KitBomItemVisual {
    pub bom_id: &'static str,
    pub base_material: Handle<StandardMaterial>,
    pub focus_point: Vec3,
}

#[derive(Resource)]
pub struct SharedMaterials {
    pub follower_pla: Handle<StandardMaterial>,
    pub leader_pla: Handle<StandardMaterial>,
    pub servo_body: Handle<StandardMaterial>,
    pub servo_warn_red: Handle<StandardMaterial>,
    pub servo_warn_amber: Handle<StandardMaterial>,
    pub pcb_green: Handle<StandardMaterial>,
    pub accent_red_12v: Handle<StandardMaterial>,
    pub accent_blue_5v: Handle<StandardMaterial>,
    pub metal_steel: Handle<StandardMaterial>,
    pub yellow_tool: Handle<StandardMaterial>,
    pub highlight_cyan: Handle<StandardMaterial>,
    pub muted_kit: Handle<StandardMaterial>,
    pub dark_cable: Handle<StandardMaterial>,
}

fn glb_mesh_handle(asset_server: &AssetServer, stem: &str) -> Handle<Mesh> {
    asset_server.load(
        GltfAssetLabel::Primitive {
            mesh: 0,
            primitive: 0,
        }
        .from_asset(format!("meshes/{stem}.glb")),
    )
}

/// Sets up studio lights, cameras (3D world + Egui overlay), dual-arm assembly, and 3D BOM kit.
pub fn setup_scene(
    mut commands: Commands,
    state: Res<AppState>,
    mut egui_global_settings: ResMut<EguiGlobalSettings>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Manually configure our Egui overlay camera so the 3D camera viewport fits cleanly beside the panel.
    egui_global_settings.auto_create_primary_context = false;

    // 1. Studio lighting
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.86, 0.90, 0.98),
        brightness: 420.0,
        affects_lightmapped_meshes: true,
    });

    let tight_cascades = CascadeShadowConfigBuilder {
        num_cascades: 1,
        minimum_distance: 0.05,
        first_cascade_far_bound: 1.8,
        maximum_distance: 1.8,
        overlap_proportion: 0.2,
    }
    .build();

    commands.spawn((
        DirectionalLight {
            illuminance: 14_000.0,
            color: Color::srgb(1.0, 0.98, 0.94),
            shadow_maps_enabled: true,
            shadow_depth_bias: 0.004,
            shadow_normal_bias: 0.015,
            ..default()
        },
        tight_cascades,
        Transform::from_xyz(1.4, 2.2, 1.6).looking_at(Vec3::new(0.0, 0.12, 0.0), Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 5_500.0,
            color: Color::srgb(0.75, 0.86, 1.0),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-1.6, 1.2, -1.2).looking_at(Vec3::new(0.0, 0.12, 0.0), Vec3::Y),
    ));

    // 2. Primary 3D World Camera (order 0) + Dedicated Egui Overlay Camera (order 1)
    let orbit = OrbitCamera::for_tab(state.active_tab);
    let cam_tf = orbit.compute_transform();
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 0,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.085, 0.105, 0.135)),
            ..default()
        },
        Tonemapping::None,
        Msaa::Off,
        orbit,
        cam_tf,
    ));

    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        RenderLayers::none(),
        Msaa::Off,
        Camera {
            order: 1,
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
    ));

    // 3. Shared PBR materials
    let mats = SharedMaterials {
        follower_pla: materials.add(StandardMaterial {
            base_color: Color::srgb(0.93, 0.94, 0.96),
            perceptual_roughness: 0.45,
            metallic: 0.04,
            ..default()
        }),
        leader_pla: materials.add(StandardMaterial {
            base_color: Color::srgb(0.20, 0.22, 0.26),
            perceptual_roughness: 0.50,
            metallic: 0.08,
            ..default()
        }),
        servo_body: materials.add(StandardMaterial {
            base_color: Color::srgb(0.10, 0.11, 0.13),
            perceptual_roughness: 0.35,
            metallic: 0.25,
            ..default()
        }),
        servo_warn_red: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.12, 0.12),
            emissive: LinearRgba::new(2.8, 0.18, 0.12, 1.0),
            perceptual_roughness: 0.25,
            ..default()
        }),
        servo_warn_amber: materials.add(StandardMaterial {
            base_color: Color::srgb(0.96, 0.58, 0.08),
            emissive: LinearRgba::new(1.8, 0.75, 0.08, 1.0),
            perceptual_roughness: 0.30,
            ..default()
        }),
        pcb_green: materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.44, 0.22),
            perceptual_roughness: 0.35,
            metallic: 0.15,
            ..default()
        }),
        accent_red_12v: materials.add(StandardMaterial {
            base_color: Color::srgb(0.88, 0.16, 0.16),
            emissive: LinearRgba::new(0.45, 0.04, 0.04, 1.0),
            perceptual_roughness: 0.4,
            ..default()
        }),
        accent_blue_5v: materials.add(StandardMaterial {
            base_color: Color::srgb(0.14, 0.48, 0.92),
            emissive: LinearRgba::new(0.04, 0.16, 0.42, 1.0),
            perceptual_roughness: 0.4,
            ..default()
        }),
        metal_steel: materials.add(StandardMaterial {
            base_color: Color::srgb(0.74, 0.77, 0.82),
            perceptual_roughness: 0.28,
            metallic: 0.82,
            ..default()
        }),
        yellow_tool: materials.add(StandardMaterial {
            base_color: Color::srgb(0.94, 0.74, 0.12),
            perceptual_roughness: 0.42,
            metallic: 0.05,
            ..default()
        }),
        highlight_cyan: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.88, 0.96),
            emissive: LinearRgba::new(0.20, 1.35, 1.65, 1.0),
            perceptual_roughness: 0.25,
            metallic: 0.10,
            ..default()
        }),
        muted_kit: materials.add(StandardMaterial {
            base_color: Color::srgb(0.32, 0.35, 0.40),
            perceptual_roughness: 0.75,
            ..default()
        }),
        dark_cable: materials.add(StandardMaterial {
            base_color: Color::srgb(0.13, 0.14, 0.16),
            perceptual_roughness: 0.65,
            ..default()
        }),
    };

    // 4. Studio Workbench Slab (always visible)
    let bench_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.165, 0.20),
        perceptual_roughness: 0.82,
        metallic: 0.04,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.92, 0.014, 0.60))),
        MeshMaterial3d(bench_mat),
        Transform::from_xyz(0.0, -0.007, 0.02),
        NotShadowCaster,
    ));

    // Preload all 17 converted GLB mesh handles
    let mesh_stems = [
        "Base_SO101",
        "Base_motor_holder_SO101",
        "Motor_holder_SO101_Base",
        "Motor_holder_SO101_Wrist",
        "Rotation_Pitch_SO101",
        "Upper_arm_SO101",
        "Under_arm_SO101",
        "Wrist_Roll_Pitch_SO101",
        "Seeedstudio_Mounting_Plate_SO101",
        "Wrist_Roll_Follower_SO101",
        "Moving_Jaw_SO101",
        "Wrist_Roll_SO101",
        "Handle_SO101",
        "Trigger_SO101",
        "mount_helper_v2",
        "SO-ARM101_camera_wrist_mount",
        "Gauge_0",
    ];
    let mut glb_handles: HashMap<&'static str, Handle<Mesh>> = HashMap::new();
    for stem in mesh_stems {
        glb_handles.insert(stem, glb_mesh_handle(&asset_server, stem));
    }

    // Reusable procedural meshes
    let servo_box_mesh = meshes.add(Cuboid::new(
        STS3215_SIZE_M[0] * 0.94,
        STS3215_SIZE_M[1] * 0.94,
        STS3215_SIZE_M[2] * 0.94,
    ));
    let pcb_mesh = meshes.add(Cuboid::new(0.044, 0.003, 0.036));
    let psu_mesh = meshes.add(Cuboid::new(0.072, 0.032, 0.044));
    let badge_mesh = meshes.add(Cuboid::new(0.072, 0.004, 0.010));
    let spool_mesh = meshes.add(Cylinder::new(0.048, 0.028));
    let clamp_mesh = meshes.add(Cuboid::new(0.048, 0.016, 0.022));
    let tool_rod_mesh = meshes.add(Cylinder::new(0.005, 0.095));
    let meter_mesh = meshes.add(Cuboid::new(0.052, 0.020, 0.088));
    let bin_mesh = meshes.add(Cuboid::new(0.042, 0.014, 0.032));
    let tape_mesh = meshes.add(Torus::new(0.011, 0.019));
    let strip_mesh = meshes.add(Cuboid::new(0.115, 0.018, 0.038));

    // =========================================================================
    // 5. DUAL-ARM ASSEMBLY SCENE ROOT (Leader left + Follower right)
    // =========================================================================
    commands
        .spawn((
            AssemblySceneRoot,
            Transform::default(),
            Visibility::Visible,
        ))
        .with_children(|root| {
            for role in [ArmRole::Leader, ArmRole::Follower] {
                let arm_x = match role {
                    ArmRole::Leader => LEADER_BASE_X,
                    ArmRole::Follower => FOLLOWER_BASE_X,
                };
                let pla_mat = match role {
                    ArmRole::Leader => mats.leader_pla.clone(),
                    ArmRole::Follower => mats.follower_pla.clone(),
                };

                // Printed `.glb` meshes along the 7-link URDF chain
                for att in printed_attachments(role) {
                    let mesh_handle = glb_handles[att.mesh_stem].clone();
                    let local_urdf =
                        RigidTransform::from_urdf_xyz_rpy(att.origin_xyz, att.origin_rpy);
                    root.spawn((
                        Mesh3d(mesh_handle),
                        MeshMaterial3d(pla_mat.clone()),
                        Transform::from_xyz(arm_x, 0.0, 0.0),
                        ArmPrintedPart {
                            role,
                            link: att.link,
                            local_urdf,
                        },
                    ));
                }

                // 6 STS3215 servo housings positioned accurately from URDF
                for srv in SERVO_ATTACHMENTS {
                    let base_local =
                        RigidTransform::from_urdf_xyz_rpy(srv.origin_xyz, srv.origin_rpy);
                    let offset_local = RigidTransform {
                        rotation: Quat::IDENTITY,
                        translation: Vec3::from_array(STS3215_CENTER_OFFSET_M),
                    };
                    root.spawn((
                        Mesh3d(servo_box_mesh.clone()),
                        MeshMaterial3d(mats.servo_body.clone()),
                        Transform::from_xyz(arm_x, 0.0, 0.0),
                        ArmServoPart {
                            role,
                            servo_index: srv.servo_index,
                            link: srv.link,
                            local_urdf: base_local.mul(offset_local),
                        },
                    ));
                }

                // Seeed Bus Servo Driver Board perched behind the base mounting plate
                let board_pos = Vec3::new(arm_x - 0.044, 0.056, 0.0);
                root.spawn((
                    Mesh3d(pcb_mesh.clone()),
                    MeshMaterial3d(mats.pcb_green.clone()),
                    Transform::from_translation(board_pos)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    ArmBoardPart { role },
                ));

                // Color-coded PSU Brick on workbench beside each arm
                let (psu_pos, accent_mat) = match role {
                    ArmRole::Leader => (
                        Vec3::new(LEADER_BASE_X - 0.16, 0.016, 0.08),
                        mats.accent_blue_5v.clone(),
                    ),
                    ArmRole::Follower => (
                        Vec3::new(FOLLOWER_BASE_X + 0.16, 0.016, 0.08),
                        mats.accent_red_12v.clone(),
                    ),
                };
                root.spawn((
                    Mesh3d(psu_mesh.clone()),
                    MeshMaterial3d(mats.servo_body.clone()),
                    Transform::from_translation(psu_pos),
                ));
                root.spawn((
                    Mesh3d(badge_mesh.clone()),
                    MeshMaterial3d(accent_mat),
                    Transform::from_translation(psu_pos + Vec3::new(0.0, 0.018, 0.0)),
                ));
            }
        });

    // =========================================================================
    // 6. 3D WORKBENCH KIT SCENE ROOT (BOM & Kit tab)
    // =========================================================================
    commands
        .spawn((KitSceneRoot, Transform::default(), Visibility::Hidden))
        .with_children(|kit| {
            // Zone A (Back & Left): All 17 Converted `.glb` Printed Parts neatly arrayed!
            let printed_layout: &[(&'static str, &'static str, Vec3, bool)] = &[
                ("print_base", "Base_SO101", Vec3::new(-0.30, 0.016, -0.17), true),
                ("print_upper_arm", "Upper_arm_SO101", Vec3::new(-0.14, 0.036, -0.17), true),
                ("print_under_arm", "Under_arm_SO101", Vec3::new(0.03, 0.034, -0.17), true),
                ("print_rotation_pitch", "Rotation_Pitch_SO101", Vec3::new(0.18, 0.024, -0.17), true),
                ("print_seeed_plate", "Seeedstudio_Mounting_Plate_SO101", Vec3::new(0.30, 0.002, -0.17), true),
                ("print_base_motor_holder", "Base_motor_holder_SO101", Vec3::new(-0.30, 0.022, -0.05), true),
                ("print_motor_holder_base", "Motor_holder_SO101_Base", Vec3::new(-0.21, 0.029, -0.05), true),
                ("print_motor_holder_wrist", "Motor_holder_SO101_Wrist", Vec3::new(-0.12, 0.030, -0.05), true),
                ("print_wrist_roll_pitch", "Wrist_Roll_Pitch_SO101", Vec3::new(-0.02, 0.038, -0.05), true),
                ("print_wrist_roll_follower", "Wrist_Roll_Follower_SO101", Vec3::new(0.09, 0.002, -0.05), true),
                ("print_moving_jaw", "Moving_Jaw_SO101", Vec3::new(0.19, 0.024, -0.05), true),
                ("printed_wrist_cam_mount", "SO-ARM101_camera_wrist_mount", Vec3::new(0.30, 0.002, -0.05), true),
                ("print_wrist_roll_leader", "Wrist_Roll_SO101", Vec3::new(-0.28, 0.002, 0.07), false),
                ("print_handle_leader", "Handle_SO101", Vec3::new(-0.17, 0.002, 0.07), false),
                ("print_trigger_leader", "Trigger_SO101", Vec3::new(-0.08, 0.026, 0.07), false),
                ("print_mount_helper", "mount_helper_v2", Vec3::new(0.02, 0.002, 0.07), false),
                ("print_tolerance_gauges", "Gauge_0", Vec3::new(0.12, 0.002, 0.07), true),
            ];

            for &(bom_id, stem, pos, is_white) in printed_layout {
                let mat = if is_white {
                    mats.follower_pla.clone()
                } else {
                    mats.leader_pla.clone()
                };
                kit.spawn((
                    Mesh3d(glb_handles[stem].clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_translation(pos),
                    KitBomItemVisual {
                        bom_id,
                        base_material: mat,
                        focus_point: pos + Vec3::new(0.0, 0.02, 0.0),
                    },
                ));
            }

            // Zone B (Front Left): Owned Motor Kit Pro — Servos, Driver Boards, PSUs, Cables
            // 6x Follower 12V Servos
            for i in 0..6 {
                let pos = Vec3::new(-0.34 + (i as f32) * 0.036, 0.020, 0.18);
                kit.spawn((
                    Mesh3d(servo_box_mesh.clone()),
                    MeshMaterial3d(mats.servo_body.clone()),
                    Transform::from_translation(pos).with_scale(Vec3::splat(0.72)),
                    KitBomItemVisual {
                        bom_id: "servo_f1_f6",
                        base_material: mats.servo_body.clone(),
                        focus_point: Vec3::new(-0.25, 0.02, 0.18),
                    },
                ));
            }
            // Leader Servos (L2, L1/L3, L4-L6)
            let leader_servos: &[(&'static str, Vec3)] = &[
                ("servo_l2", Vec3::new(-0.10, 0.020, 0.18)),
                ("servo_l1_l3", Vec3::new(-0.06, 0.020, 0.18)),
                ("servo_l1_l3", Vec3::new(-0.02, 0.020, 0.18)),
                ("servo_l4_l6", Vec3::new(0.02, 0.020, 0.18)),
                ("servo_l4_l6", Vec3::new(0.06, 0.020, 0.18)),
                ("servo_l4_l6", Vec3::new(0.10, 0.020, 0.18)),
            ];
            for &(bom_id, pos) in leader_servos {
                kit.spawn((
                    Mesh3d(servo_box_mesh.clone()),
                    MeshMaterial3d(mats.accent_blue_5v.clone()),
                    Transform::from_translation(pos).with_scale(Vec3::splat(0.70)),
                    KitBomItemVisual {
                        bom_id,
                        base_material: mats.accent_blue_5v.clone(),
                        focus_point: pos,
                    },
                ));
            }

            // 2x Seeed Driver Boards
            for dx in [0.18_f32, 0.24_f32] {
                let pos = Vec3::new(dx, 0.006, 0.07);
                kit.spawn((
                    Mesh3d(pcb_mesh.clone()),
                    MeshMaterial3d(mats.pcb_green.clone()),
                    Transform::from_translation(pos),
                    KitBomItemVisual {
                        bom_id: "ctrl_board_seeed",
                        base_material: mats.pcb_green.clone(),
                        focus_point: Vec3::new(0.21, 0.01, 0.07),
                    },
                ));
            }

            // 12V & 5V PSUs
            kit.spawn((
                Mesh3d(psu_mesh.clone()),
                MeshMaterial3d(mats.accent_red_12v.clone()),
                Transform::from_xyz(0.21, 0.016, 0.16),
                KitBomItemVisual {
                    bom_id: "psu_12v_follower",
                    base_material: mats.accent_red_12v.clone(),
                    focus_point: Vec3::new(0.21, 0.02, 0.16),
                },
            ));
            kit.spawn((
                Mesh3d(psu_mesh.clone()),
                MeshMaterial3d(mats.accent_blue_5v.clone()),
                Transform::from_xyz(0.30, 0.016, 0.16),
                KitBomItemVisual {
                    bom_id: "psu_5v_leader",
                    base_material: mats.accent_blue_5v.clone(),
                    focus_point: Vec3::new(0.30, 0.02, 0.16),
                },
            ));

            // Zone C (Front Row): Zero-Base Must-Buy Tools, Fasteners & Consumables
            // 2x PLA+ Filament Spools (White + Black)
            kit.spawn((
                Mesh3d(spool_mesh.clone()),
                MeshMaterial3d(mats.follower_pla.clone()),
                Transform::from_xyz(-0.34, 0.014, 0.26),
                KitBomItemVisual {
                    bom_id: "filament_pla_plus",
                    base_material: mats.follower_pla.clone(),
                    focus_point: Vec3::new(-0.28, 0.02, 0.26),
                },
            ));
            kit.spawn((
                Mesh3d(spool_mesh.clone()),
                MeshMaterial3d(mats.leader_pla.clone()),
                Transform::from_xyz(-0.23, 0.014, 0.26),
                KitBomItemVisual {
                    bom_id: "filament_pla_plus",
                    base_material: mats.leader_pla.clone(),
                    focus_point: Vec3::new(-0.28, 0.02, 0.26),
                },
            ));

            // 4x Table Clamps
            for i in 0..4 {
                let pos = Vec3::new(-0.13 + (i as f32) * 0.032, 0.010, 0.26);
                kit.spawn((
                    Mesh3d(clamp_mesh.clone()),
                    MeshMaterial3d(mats.metal_steel.clone()),
                    Transform::from_translation(pos).with_scale(Vec3::splat(0.58)),
                    KitBomItemVisual {
                        bom_id: "table_clamp",
                        base_material: mats.metal_steel.clone(),
                        focus_point: Vec3::new(-0.08, 0.015, 0.26),
                    },
                ));
            }

            // PH #0 / PH #1 Screwdrivers
            kit.spawn((
                Mesh3d(tool_rod_mesh.clone()),
                MeshMaterial3d(mats.accent_blue_5v.clone()),
                Transform::from_xyz(0.02, 0.008, 0.26)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                KitBomItemVisual {
                    bom_id: "driver_ph0_ph1",
                    base_material: mats.accent_blue_5v.clone(),
                    focus_point: Vec3::new(0.02, 0.01, 0.26),
                },
            ));

            // Digital Multimeter
            kit.spawn((
                Mesh3d(meter_mesh.clone()),
                MeshMaterial3d(mats.yellow_tool.clone()),
                Transform::from_xyz(0.10, 0.010, 0.25),
                KitBomItemVisual {
                    bom_id: "multimeter",
                    base_material: mats.yellow_tool.clone(),
                    focus_point: Vec3::new(0.10, 0.015, 0.25),
                },
            ));

            // Fastener Bins: Spare M3x6, Spare M2, Wrist Cam M3x8 & M3 Hex Nuts
            for &(bom_id, pos) in &[
                ("spare_m3x6", Vec3::new(0.18, 0.008, 0.24)),
                ("spare_m2_assortment", Vec3::new(0.23, 0.008, 0.24)),
                ("wrist_cam_m3x8_screw", Vec3::new(0.28, 0.008, 0.24)),
                ("wrist_cam_m3_hex_nut", Vec3::new(0.33, 0.008, 0.24)),
            ] {
                kit.spawn((
                    Mesh3d(bin_mesh.clone()),
                    MeshMaterial3d(mats.metal_steel.clone()),
                    Transform::from_translation(pos),
                    KitBomItemVisual {
                        bom_id,
                        base_material: mats.metal_steel.clone(),
                        focus_point: pos + Vec3::new(0.0, 0.01, 0.0),
                    },
                ));
            }

            // Red & Blue Safety Labeling Tape Rolls
            kit.spawn((
                Mesh3d(tape_mesh.clone()),
                MeshMaterial3d(mats.accent_red_12v.clone()),
                Transform::from_xyz(0.34, 0.012, 0.07),
                KitBomItemVisual {
                    bom_id: "safety_labeling_kit",
                    base_material: mats.accent_red_12v.clone(),
                    focus_point: Vec3::new(0.34, 0.015, 0.07),
                },
            ));

            // Switched Power Strip
            kit.spawn((
                Mesh3d(strip_mesh.clone()),
                MeshMaterial3d(mats.follower_pla.clone()),
                Transform::from_xyz(0.28, 0.010, 0.29),
                KitBomItemVisual {
                    bom_id: "power_strip",
                    base_material: mats.follower_pla.clone(),
                    focus_point: Vec3::new(0.28, 0.015, 0.29),
                },
            ));

            // Optional 32x32 UVC Camera Module Placeholder (front-right corner)
            kit.spawn((
                Mesh3d(bin_mesh.clone()),
                MeshMaterial3d(mats.dark_cable.clone()),
                Transform::from_xyz(0.36, 0.008, -0.05).with_scale(Vec3::new(0.75, 0.8, 0.95)),
                KitBomItemVisual {
                    bom_id: "wrist_cam_uvc_32x32",
                    base_material: mats.dark_cable.clone(),
                    focus_point: Vec3::new(0.36, 0.015, -0.05),
                },
            ));
        });

    commands.insert_resource(mats);
}

/// Captures the live active wgpu backend (`WebGPU` vs `WebGL2` / native) into `AppState`.
pub fn detect_graphics_backend(
    adapter_info: Option<Res<RenderAdapterInfo>>,
    mut state: ResMut<AppState>,
) {
    if state.graphics_backend != "Detecting..." {
        return;
    }
    if let Some(info) = adapter_info {
        let backend_raw = format!("{:?}", info.backend);
        state.graphics_backend = match backend_raw.as_str() {
            "BrowserWebGpu" => "WebGPU".to_owned(),
            "Gl" => "WebGL2".to_owned(),
            other => other.to_owned(),
        };
        state.adapter_name = info.name.clone();
    }
}

/// Switches visibility between Dual-Arm Assembly and 3D Workbench Kit scenes,
/// updates 6-DOF FK link transforms, and renders live 12V/5V power-bus visuals & warnings.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_scene_and_gizmos(
    time: Res<Time>,
    state: Res<AppState>,
    mats: Res<SharedMaterials>,
    mut gizmos: Gizmos,
    mut assembly_root: Query<&mut Visibility, (With<AssemblySceneRoot>, Without<KitSceneRoot>)>,
    mut kit_root: Query<&mut Visibility, (With<KitSceneRoot>, Without<AssemblySceneRoot>)>,
    mut printed_q: Query<(&ArmPrintedPart, &mut Transform), Without<ArmServoPart>>,
    mut servo_q: Query<
        (&ArmServoPart, &mut Transform, &mut MeshMaterial3d<StandardMaterial>),
        (Without<ArmPrintedPart>, Without<KitBomItemVisual>),
    >,
    mut kit_items_q: Query<
        (&KitBomItemVisual, &mut MeshMaterial3d<StandardMaterial>),
        Without<ArmServoPart>,
    >,
) {
    let show_assembly = state.active_tab != AppTab::BomKit;
    if let Ok(mut vis) = assembly_root.single_mut() {
        *vis = if show_assembly {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if let Ok(mut vis) = kit_root.single_mut() {
        *vis = if show_assembly {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }

    // Subtle flat horizontal workbench coordinate grid
    gizmos.grid(
        Isometry3d::new(
            Vec3::new(0.0, 0.0008, 0.02),
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        ),
        UVec2::new(18, 12),
        Vec2::splat(0.05),
        Color::srgba(0.36, 0.48, 0.62, 0.30),
    );

    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 7.5).sin();

    if show_assembly {
        let leader_fk = forward_kinematics(ArmRole::Leader, state.leader_q);
        let follower_fk = forward_kinematics(ArmRole::Follower, state.follower_q);

        // Update all printed `.glb` mesh transforms
        for (part, mut tf) in &mut printed_q {
            let (fk, base_x) = match part.role {
                ArmRole::Leader => (&leader_fk, LEADER_BASE_X),
                ArmRole::Follower => (&follower_fk, FOLLOWER_BASE_X),
            };
            let world_urdf = fk.links[part.link as usize].mul(part.local_urdf);
            let bevy_tf = world_urdf.to_bevy_for_yup_glb();
            tf.translation = bevy_tf.translation + Vec3::new(base_x, 0.0, 0.0);
            tf.rotation = bevy_tf.rotation;
        }

        // Update STS3215 servo transforms + live safety fault coloring
        let mut leader_servo_pos = [Vec3::ZERO; 6];
        let mut follower_servo_pos = [Vec3::ZERO; 6];

        for (srv, mut tf, mut mat_comp) in &mut servo_q {
            let (fk, base_x) = match srv.role {
                ArmRole::Leader => (&leader_fk, LEADER_BASE_X),
                ArmRole::Follower => (&follower_fk, FOLLOWER_BASE_X),
            };
            let world_urdf = fk.links[srv.link as usize].mul(srv.local_urdf);
            let bevy_tf = world_urdf.to_bevy_for_zup_primitive();
            let world_pos = bevy_tf.translation + Vec3::new(base_x, 0.0, 0.0);
            tf.translation = world_pos;
            tf.rotation = bevy_tf.rotation;

            let idx0 = (srv.servo_index - 1) as usize;
            match srv.role {
                ArmRole::Leader => leader_servo_pos[idx0] = world_pos,
                ArmRole::Follower => follower_servo_pos[idx0] = world_pos,
            }

            let is_j5_fault = state.sim_result.j5_bus_fault && srv.servo_index >= 5;
            let is_leader_overv =
                srv.role == ArmRole::Leader && state.sim_result.leader_overvoltage;
            let is_leader_brown =
                srv.role == ArmRole::Leader && state.sim_result.leader_brownout;
            let is_follower_underv =
                srv.role == ArmRole::Follower && state.sim_result.follower_undervoltage;

            if is_leader_overv || is_j5_fault {
                mat_comp.0 = if pulse > 0.25 {
                    mats.servo_warn_red.clone()
                } else {
                    mats.servo_warn_amber.clone()
                };
                gizmos.sphere(
                    Isometry3d::from_translation(world_pos),
                    0.026 + 0.005 * pulse,
                    Color::srgba(1.0, 0.14, 0.14, 0.90),
                );
            } else if is_leader_brown || is_follower_underv {
                mat_comp.0 = if pulse > 0.35 {
                    mats.servo_warn_amber.clone()
                } else {
                    mats.servo_body.clone()
                };
            } else {
                mat_comp.0 = mats.servo_body.clone();
            }
        }

        // Draw live 12V / 5V Power Supply Cables & Serial Daisy-Chain Bus Lines
        if state.show_bus_wires || !state.sim_result.overall_pass {
            let leader_psu = Vec3::new(LEADER_BASE_X - 0.16, 0.024, 0.08);
            let follower_psu = Vec3::new(FOLLOWER_BASE_X + 0.16, 0.024, 0.08);
            let leader_board = Vec3::new(LEADER_BASE_X - 0.044, 0.056, 0.0);
            let follower_board = Vec3::new(FOLLOWER_BASE_X - 0.044, 0.056, 0.0);

            let red_12v = Color::srgb(0.98, 0.18, 0.16);
            let blue_5v = Color::srgb(0.20, 0.62, 1.0);
            let amber_warn = Color::srgb(1.0, 0.68, 0.10);
            let crit_flash = Color::srgb(1.0, 0.10 + 0.25 * pulse, 0.10);

            // Power feed cords from PSU bricks to Seeed driver boards
            if state.sim_result.leader_overvoltage {
                // Visual cross-wire: 12V Follower PSU plugged straight into Leader Seeed board!
                let mid = Vec3::new(0.0, 0.09 + 0.015 * pulse, 0.13);
                gizmos.linestrip([follower_psu, mid, leader_board], crit_flash);
                gizmos.linestrip(
                    [
                        follower_psu + Vec3::Y * 0.004,
                        mid + Vec3::Y * 0.004,
                        leader_board + Vec3::Y * 0.004,
                    ],
                    crit_flash,
                );
            } else {
                let l_col = if state.sim_result.leader_brownout {
                    amber_warn
                } else {
                    blue_5v
                };
                gizmos.line(leader_psu, leader_board, l_col);
            }

            if state.sim_result.follower_undervoltage {
                // Visual cross-wire: 5V Leader PSU plugged into Follower board
                let mid = Vec3::new(0.0, 0.08, 0.12);
                gizmos.linestrip([leader_psu, mid, follower_board], amber_warn);
            } else {
                gizmos.line(follower_psu, follower_board, red_12v);
            }

            // Serial daisy-chain bus lines: Board -> J1 -> J2 -> J3 -> J4 -> J5 -> J6
            let leader_bus_col = if state.sim_result.leader_overvoltage {
                crit_flash
            } else if state.sim_result.leader_brownout {
                amber_warn
            } else {
                blue_5v
            };
            let follower_bus_col = if state.sim_result.follower_undervoltage {
                amber_warn
            } else {
                red_12v
            };

            draw_daisy_chain(
                &mut gizmos,
                leader_board,
                &leader_servo_pos,
                leader_bus_col,
                state.sim_result.j5_bus_fault,
                crit_flash,
            );
            draw_daisy_chain(
                &mut gizmos,
                follower_board,
                &follower_servo_pos,
                follower_bus_col,
                state.sim_result.j5_bus_fault,
                crit_flash,
            );
        }

        // Base ring markers on bench: Blue for Leader (5V), Red for Follower (12V)
        gizmos.circle(
            Isometry3d::new(
                Vec3::new(LEADER_BASE_X, 0.002, 0.0),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            0.075,
            if state.sim_result.leader_overvoltage {
                Color::srgb(1.0, 0.12, 0.12)
            } else {
                Color::srgb(0.20, 0.62, 1.0)
            },
        );
        gizmos.circle(
            Isometry3d::new(
                Vec3::new(FOLLOWER_BASE_X, 0.002, 0.0),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ),
            0.075,
            if state.sim_result.follower_undervoltage {
                Color::srgb(1.0, 0.65, 0.12)
            } else {
                Color::srgb(0.95, 0.22, 0.20)
            },
        );
    } else {
        // 3D Workbench Kit tab: highlight selected BOM item cleanly!
        let selected = state.selected_bom_id.as_deref();
        let mut highlighted_focus: Option<Vec3> = None;

        for (item, mut mat_comp) in &mut kit_items_q {
            if selected == Some(item.bom_id) {
                mat_comp.0 = mats.highlight_cyan.clone();
                highlighted_focus = Some(item.focus_point);
            } else {
                mat_comp.0 = item.base_material.clone();
            }
        }

        if let Some(focus) = highlighted_focus {
            gizmos.circle(
                Isometry3d::new(
                    Vec3::new(focus.x, 0.003, focus.z),
                    Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                ),
                0.052 + 0.006 * pulse,
                Color::srgb(0.18, 0.92, 1.0),
            );
        }
    }
}

fn draw_daisy_chain(
    gizmos: &mut Gizmos,
    board: Vec3,
    servos: &[Vec3; 6],
    ok_col: Color,
    j5_fault: bool,
    fault_col: Color,
) {
    gizmos.line(board, servos[0], ok_col);
    for i in 0..5 {
        let seg_col = if j5_fault && i >= 3 {
            fault_col
        } else {
            ok_col
        };
        gizmos.line(servos[i], servos[i + 1], seg_col);
    }
}
