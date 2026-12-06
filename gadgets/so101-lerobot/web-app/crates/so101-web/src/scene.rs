//! 3D studio scene construction, real multi-material `.glb` BOM assets, URDF FK updates,
//! live 12V/5V bus visuals, and exact ray-OBB 3D mouse hover & click picking.

use std::collections::HashMap;

use bevy::{
    camera::{CameraOutputMode, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfAssetLabel,
    light::{CascadeShadowConfigBuilder, GlobalAmbientLight, NotShadowCaster},
    prelude::*,
    render::{render_resource::BlendState, renderer::RenderAdapterInfo},
    window::PrimaryWindow,
};
use bevy_egui::{EguiGlobalSettings, PrimaryEguiContext};
use so101_core::{
    bom_assets::BOM_WORKBENCH_PLACEMENTS,
    kinematics::{
        ArmRole, LinkId, RigidTransform, SERVO_ATTACHMENTS, STS3215_CENTER_OFFSET_M,
        forward_kinematics, printed_attachments,
    },
    picking::{CLICK_MAX_DRAG_PX, LocalAabb, Ray3, WorldObb, is_click_gesture, pick_nearest_obb},
};

use crate::{
    camera::OrbitCamera,
    state::{AppState, AppTab, AssemblyHoverInfo},
};

/// Horizontal offset separating Leader (left) and Follower (right) bases on the studio bench.
pub const LEADER_BASE_X: f32 = -0.175;
pub const FOLLOWER_BASE_X: f32 = 0.175;

/// Half-height of `sts3215_servo_*.glb` (grounded at Y=0, total height 39.6 mm -> center at 19.8 mm).
const STS3215_HALF_HEIGHT_M: f32 = 0.0198;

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

/// Interactive 3D pickable BOM item on the Tab 2 workbench.
#[derive(Component, Clone, Debug)]
pub struct BomPickable {
    pub item_id: &'static str,
    pub local_min: Vec3,
    pub local_max: Vec3,
    pub focus_point: Vec3,
}

impl BomPickable {
    pub fn local_aabb(&self) -> LocalAabb {
        LocalAabb::new(self.local_min, self.local_max)
    }
}

/// Interactive 3D hardware hover target in Tab 1 (Assembly) & Tab 3 (Safety).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssemblyPickKind {
    Servo { role: ArmRole, servo_index: u8 },
    DriverBoard(ArmRole),
    Psu(ArmRole),
    ArmBase(ArmRole),
}

#[derive(Component, Clone, Debug)]
pub struct AssemblyPickable {
    pub kind: AssemblyPickKind,
    pub local_min: Vec3,
    pub local_max: Vec3,
}

impl AssemblyPickable {
    pub fn local_aabb(&self) -> LocalAabb {
        LocalAabb::new(self.local_min, self.local_max)
    }
}

/// Preserves a child mesh's authentic original PBR `StandardMaterial` so hover/selection/warning
/// highlights restore cleanly without mutating shared glTF material assets.
#[derive(Component)]
pub struct OriginalMaterial(pub Handle<StandardMaterial>);

/// Marker set once a `SceneRoot` or mesh root has tagged all of its descendant meshes with `OriginalMaterial`.
#[derive(Component)]
pub struct MaterialsIndexed;

/// Lazily caches warm amber (hover) and bright cyan (selected) emissive-tinted material clones
/// keyed by each original `StandardMaterial` asset ID.
#[derive(Resource, Default)]
pub struct MaterialHighlightCache {
    variants: HashMap<AssetId<StandardMaterial>, (Handle<StandardMaterial>, Handle<StandardMaterial>)>,
}

impl MaterialHighlightCache {
    fn get_or_create(
        &mut self,
        orig_handle: &Handle<StandardMaterial>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Option<(Handle<StandardMaterial>, Handle<StandardMaterial>)> {
        let id = orig_handle.id();
        if let Some(pair) = self.variants.get(&id) {
            return Some(pair.clone());
        }
        let orig = materials.get(orig_handle)?.clone();

        // Warm amber/gold hover tint (preserves original PBR texture/metallic/roughness)
        let mut hover_mat = orig.clone();
        hover_mat.base_color = blend_srgb(orig.base_color, Color::srgb(1.0, 0.78, 0.22), 0.24);
        hover_mat.emissive = LinearRgba::new(
            orig.emissive.red + 0.85,
            orig.emissive.green + 0.46,
            orig.emissive.blue + 0.05,
            1.0,
        );

        // Bright cyan selection tint
        let mut select_mat = orig;
        select_mat.base_color = blend_srgb(select_mat.base_color, Color::srgb(0.16, 0.90, 1.0), 0.28);
        select_mat.emissive = LinearRgba::new(
            select_mat.emissive.red + 0.12,
            select_mat.emissive.green + 0.95,
            select_mat.emissive.blue + 1.25,
            1.0,
        );

        let pair = (materials.add(hover_mat), materials.add(select_mat));
        self.variants.insert(id, pair.clone());
        Some(pair)
    }
}

fn blend_srgb(a: Color, b: Color, t: f32) -> Color {
    let sa = a.to_srgba();
    let sb = b.to_srgba();
    Color::srgba(
        sa.red + (sb.red - sa.red) * t,
        sa.green + (sb.green - sa.green) * t,
        sa.blue + (sb.blue - sa.blue) * t,
        sa.alpha,
    )
}

/// Tracks left-button press position to separate intentional 3D clicks (< 5 px) from orbit drags.
#[derive(Resource, Default)]
pub struct PickDragTracker {
    pub left_press_pos: Option<Vec2>,
}

#[derive(Resource)]
pub struct SharedMaterials {
    pub follower_pla: Handle<StandardMaterial>,
    pub leader_pla: Handle<StandardMaterial>,
    pub servo_warn_red: Handle<StandardMaterial>,
    pub servo_warn_amber: Handle<StandardMaterial>,
}

fn printed_glb_mesh_handle(asset_server: &AssetServer, glb_path: &str) -> Handle<Mesh> {
    asset_server.load(
        GltfAssetLabel::Primitive {
            mesh: 0,
            primitive: 0,
        }
        .from_asset(glb_path.to_owned()),
    )
}

fn scene_glb_handle(asset_server: &AssetServer, glb_path: &str) -> Handle<WorldAsset> {
    asset_server.load(GltfAssetLabel::Scene(0).from_asset(glb_path.to_owned()))
}

/// Sets up studio lights, cameras (3D world + Egui overlay), dual-arm assembly with real
/// `.glb` electronics, and the complete 55-item 3D BOM workbench.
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
        color: Color::srgb(0.88, 0.91, 0.98),
        brightness: 480.0,
        affects_lightmapped_meshes: true,
    });

    let tight_cascades = CascadeShadowConfigBuilder {
        num_cascades: 1,
        minimum_distance: 0.05,
        first_cascade_far_bound: 2.2,
        maximum_distance: 2.2,
        overlap_proportion: 0.2,
    }
    .build();

    commands.spawn((
        DirectionalLight {
            illuminance: 14_500.0,
            color: Color::srgb(1.0, 0.98, 0.94),
            shadow_maps_enabled: true,
            shadow_depth_bias: 0.004,
            shadow_normal_bias: 0.015,
            ..default()
        },
        tight_cascades,
        Transform::from_xyz(1.4, 2.3, 1.6).looking_at(Vec3::new(0.0, 0.10, 0.0), Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 6_000.0,
            color: Color::srgb(0.76, 0.87, 1.0),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-1.6, 1.3, -1.2).looking_at(Vec3::new(0.0, 0.10, 0.0), Vec3::Y),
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

    // 3. Shared PBR materials (printed PLA+ colors & active electrical fault overrides)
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
    };

    // 4. Studio Workbench Slab (sized generously for the full 55-item true-scale kit)
    let bench_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.165, 0.20),
        perceptual_roughness: 0.82,
        metallic: 0.04,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.48, 0.016, 0.94))),
        MeshMaterial3d(bench_mat),
        Transform::from_xyz(0.0, -0.008, 0.0),
        NotShadowCaster,
    ));

    // Preload real `.glb` scenes for Assembly/Safety non-printed electronics
    let servo_12v_scene = scene_glb_handle(&asset_server, "meshes/bom/sts3215_servo_12v.glb");
    let servo_7v4_scene = scene_glb_handle(&asset_server, "meshes/bom/sts3215_servo_7v4.glb");
    let seeed_board_scene = scene_glb_handle(&asset_server, "meshes/bom/seeed_driver_board.glb");
    let psu_12v_scene = scene_glb_handle(&asset_server, "meshes/bom/psu_12v_brick.glb");
    let psu_5v_scene = scene_glb_handle(&asset_server, "meshes/bom/psu_5v_brick.glb");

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
                let servo_scene = match role {
                    ArmRole::Leader => servo_7v4_scene.clone(),
                    ArmRole::Follower => servo_12v_scene.clone(),
                };

                // Printed `.glb` meshes along the 7-link URDF chain
                for att in printed_attachments(role) {
                    let path = format!("meshes/{}.glb", att.mesh_stem);
                    let mesh_handle = printed_glb_mesh_handle(&asset_server, &path);
                    let local_urdf =
                        RigidTransform::from_urdf_xyz_rpy(att.origin_xyz, att.origin_rpy);
                    let mut ent = root.spawn((
                        Mesh3d(mesh_handle),
                        MeshMaterial3d(pla_mat.clone()),
                        Transform::from_xyz(arm_x, 0.0, 0.0),
                        ArmPrintedPart {
                            role,
                            link: att.link,
                            local_urdf,
                        },
                    ));
                    if att.mesh_stem == "Base_SO101" {
                        ent.insert(AssemblyPickable {
                            kind: AssemblyPickKind::ArmBase(role),
                            local_min: Vec3::new(-0.056, -0.016, -0.072),
                            local_max: Vec3::new(0.056, 0.071, 0.0),
                        });
                    }
                }

                // 6 real multi-material `.glb` STS3215 servos positioned accurately from URDF
                for srv in SERVO_ATTACHMENTS {
                    let base_local =
                        RigidTransform::from_urdf_xyz_rpy(srv.origin_xyz, srv.origin_rpy);
                    // Shift Z by -STS3215_HALF_HEIGHT_M so the grounded `.glb` (Y=0..0.0396)
                    // centers identically on STS3215_CENTER_OFFSET_M and aligns the brass spline with the joint axis.
                    let offset_local = RigidTransform {
                        rotation: Quat::IDENTITY,
                        translation: Vec3::new(
                            STS3215_CENTER_OFFSET_M[0],
                            STS3215_CENTER_OFFSET_M[1],
                            STS3215_CENTER_OFFSET_M[2] - STS3215_HALF_HEIGHT_M,
                        ),
                    };
                    root.spawn((
                        WorldAssetRoot(servo_scene.clone()),
                        Transform::from_xyz(arm_x, 0.0, 0.0),
                        Visibility::Inherited,
                        ArmServoPart {
                            role,
                            servo_index: srv.servo_index,
                            link: srv.link,
                            local_urdf: base_local.mul(offset_local),
                        },
                        AssemblyPickable {
                            kind: AssemblyPickKind::Servo {
                                role,
                                servo_index: srv.servo_index,
                            },
                            local_min: Vec3::new(-0.0227, 0.0, -0.01245),
                            local_max: Vec3::new(0.0227, 0.0396, 0.01245),
                        },
                    ));
                }

                // Real multi-material `.glb` Seeed Bus Servo Driver Board behind the base mounting plate
                let board_pos = Vec3::new(arm_x - 0.043, 0.056, 0.0);
                root.spawn((
                    WorldAssetRoot(seeed_board_scene.clone()),
                    Transform::from_translation(board_pos)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    Visibility::Inherited,
                    ArmBoardPart { role },
                    AssemblyPickable {
                        kind: AssemblyPickKind::DriverBoard(role),
                        local_min: Vec3::new(-0.022, 0.0, -0.01825),
                        local_max: Vec3::new(0.022, 0.0126, 0.01825),
                    },
                ));

                // Real multi-material `.glb` 5V / 12V PSU Brick grounded flush beside each arm
                let (psu_pos, psu_rot, psu_scene) = match role {
                    ArmRole::Leader => (
                        Vec3::new(LEADER_BASE_X - 0.16, 0.0, 0.08),
                        Quat::IDENTITY,
                        psu_5v_scene.clone(),
                    ),
                    ArmRole::Follower => (
                        Vec3::new(FOLLOWER_BASE_X + 0.16, 0.0, 0.08),
                        Quat::from_rotation_y(std::f32::consts::PI),
                        psu_12v_scene.clone(),
                    ),
                };
                root.spawn((
                    WorldAssetRoot(psu_scene),
                    Transform::from_translation(psu_pos).with_rotation(psu_rot),
                    Visibility::Inherited,
                    AssemblyPickable {
                        kind: AssemblyPickKind::Psu(role),
                        local_min: Vec3::new(-0.0507, 0.0, -0.0223),
                        local_max: Vec3::new(0.0507, 0.0304, 0.0223),
                    },
                ));
            }
        });

    // =========================================================================
    // 6. 3D WORKBENCH KIT SCENE ROOT (Tab 2: ALL 55 BOM items with real `.glb`s!)
    // =========================================================================
    commands
        .spawn((KitSceneRoot, Transform::default(), Visibility::Hidden))
        .with_children(|kit| {
            for placement in BOM_WORKBENCH_PLACEMENTS {
                let grounded = placement.grounded_world_translation();
                let rot = Quat::from_rotation_y(placement.rot_y_deg.to_radians());
                let tf = Transform::from_translation(Vec3::from_array(grounded))
                    .with_rotation(rot)
                    .with_scale(Vec3::splat(placement.scale));

                let local_min = Vec3::from_array(placement.local_min);
                let local_max = Vec3::from_array(placement.local_max);
                let focus_point = Vec3::new(
                    placement.bench_xz[0],
                    0.5 * (placement.local_max[1] - placement.local_min[1]) * placement.scale,
                    placement.bench_xz[1],
                );
                let pickable = BomPickable {
                    item_id: placement.bom_id,
                    local_min,
                    local_max,
                    focus_point,
                };

                if placement.is_printed_pla {
                    let pla_mat = if placement.printed_is_white {
                        mats.follower_pla.clone()
                    } else {
                        mats.leader_pla.clone()
                    };
                    kit.spawn((
                        Mesh3d(printed_glb_mesh_handle(&asset_server, placement.glb_path)),
                        MeshMaterial3d(pla_mat.clone()),
                        OriginalMaterial(pla_mat),
                        MaterialsIndexed,
                        tf,
                        pickable,
                    ));
                } else {
                    kit.spawn((
                        WorldAssetRoot(scene_glb_handle(&asset_server, placement.glb_path)),
                        tf,
                        Visibility::Inherited,
                        pickable,
                    ));
                }
            }
        });

    commands.insert_resource(mats);
    commands.insert_resource(MaterialHighlightCache::default());
    commands.insert_resource(PickDragTracker::default());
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

/// Collects all descendant entities of `root` (including `root` itself) iteratively.
fn collect_subtree(root: Entity, children_q: &Query<&Children>, out: &mut Vec<Entity>) {
    out.clear();
    out.push(root);
    let mut cursor = 0;
    while cursor < out.len() {
        let cur = out[cursor];
        cursor += 1;
        if let Ok(children) = children_q.get(cur) {
            for child in children.iter() {
                out.push(child);
            }
        }
    }
}

/// Lazily caches `OriginalMaterial` on descendant meshes of newly loaded glTF `SceneRoot`s
/// so hover/click highlights and electrical fault warnings always restore cleanly.
#[allow(clippy::type_complexity)]
pub fn attach_original_materials(
    mut commands: Commands,
    unindexed_roots: Query<
        Entity,
        (
            Or<(With<BomPickable>, With<ArmServoPart>)>,
            Without<MaterialsIndexed>,
        ),
    >,
    children_q: Query<&Children>,
    mat_q: Query<&MeshMaterial3d<StandardMaterial>, Without<OriginalMaterial>>,
) {
    let mut stack = Vec::new();
    for root in &unindexed_roots {
        collect_subtree(root, &children_q, &mut stack);
        let mut tagged_any = false;
        for &ent in &stack {
            if let Ok(mat_comp) = mat_q.get(ent) {
                commands.entity(ent).insert(OriginalMaterial(mat_comp.0.clone()));
                tagged_any = true;
            }
        }
        if tagged_any {
            commands.entity(root).insert(MaterialsIndexed);
        }
    }
}

/// Performs exact ray-OBB 3D mouse hover and left-click picking against visible `BomPickable`
/// items (Tab 2) and `AssemblyPickable` hardware (Tabs 1 & 3), strictly ignoring pointer events
/// owned by Egui panels.
#[allow(clippy::too_many_arguments)]
pub fn pick_3d_scene_system(
    mut state: ResMut<AppState>,
    mut tracker: ResMut<PickDragTracker>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    bom_pick_q: Query<(&BomPickable, &GlobalTransform, &InheritedVisibility)>,
    asm_pick_q: Query<(&AssemblyPickable, &GlobalTransform, &InheritedVisibility)>,
) {
    let Ok(window) = window_q.single() else {
        return;
    };
    let cursor_pos = window.cursor_position();
    state.cursor_logical_pos = cursor_pos;

    let Some(cursor_pos) = cursor_pos else {
        state.hovered_3d_bom_id = None;
        state.hovered_assembly = None;
        return;
    };

    if state.egui_pointer_blocked {
        state.hovered_3d_bom_id = None;
        state.hovered_assembly = None;
        if mouse_buttons.just_released(MouseButton::Left) {
            tracker.left_press_pos = None;
        }
        return;
    }

    let Ok((camera, cam_gtf)) = cam_q.single() else {
        return;
    };

    // Ensure pointer lies strictly inside the 3D camera viewport rectangle (not sidebar/bars)
    let Some(vp_rect) = camera.logical_viewport_rect() else {
        return;
    };
    if !vp_rect.contains(cursor_pos) {
        state.hovered_3d_bom_id = None;
        state.hovered_assembly = None;
        if mouse_buttons.just_released(MouseButton::Left) {
            tracker.left_press_pos = None;
        }
        return;
    }

    if mouse_buttons.just_pressed(MouseButton::Left) {
        tracker.left_press_pos = Some(cursor_pos);
    }

    let Ok(bevy_ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else {
        return;
    };
    let Some(ray) = Ray3::new(bevy_ray.origin, bevy_ray.direction.as_vec3()) else {
        return;
    };

    if state.active_tab == AppTab::BomKit {
        state.hovered_assembly = None;

        let candidates = bom_pick_q.iter().filter_map(|(pick, gtf, vis)| {
            if !vis.get() {
                return None;
            }
            let (scale, rotation, translation) = gtf.to_scale_rotation_translation();
            let aabb = pick.local_aabb().padded_for_picking(0.004, 0.020);
            Some((pick.item_id, WorldObb::new(translation, rotation, scale, aabb)))
        });

        let hit = pick_nearest_obb(ray, candidates);
        state.hovered_3d_bom_id = hit.as_ref().map(|h| h.id.to_owned());

        if mouse_buttons.just_released(MouseButton::Left) {
            if let Some(press_pos) = tracker.left_press_pos.take()
                && is_click_gesture(press_pos, cursor_pos, CLICK_MAX_DRAG_PX)
            {
                state.select_bom_from_3d(hit.map(|h| h.id.to_owned()));
            }
        }
    } else {
        state.hovered_3d_bom_id = None;
        if mouse_buttons.just_released(MouseButton::Left) {
            tracker.left_press_pos = None;
        }

        let candidates = asm_pick_q.iter().filter_map(|(pick, gtf, vis)| {
            if !vis.get() {
                return None;
            }
            let (scale, rotation, translation) = gtf.to_scale_rotation_translation();
            let aabb = pick.local_aabb().padded_for_picking(0.005, 0.024);
            Some((pick.kind, WorldObb::new(translation, rotation, scale, aabb)))
        });

        state.hovered_assembly = pick_nearest_obb(ray, candidates)
            .map(|hit| describe_assembly_hover(hit.id, &state));
    }
}

fn describe_assembly_hover(kind: AssemblyPickKind, state: &AppState) -> AssemblyHoverInfo {
    let sim = &state.sim_result;
    match kind {
        AssemblyPickKind::Servo { role, servo_index } => {
            let (arm_name, gear_ratio, rail_v, ok, status_txt) = match role {
                ArmRole::Leader => {
                    let ratio = match servo_index {
                        2 => "1:345 (C001 Shoulder Lift)",
                        1 | 3 => "1:191 (C044 Pan / Elbow)",
                        _ => "1:147 (C046 Wrist / Trigger)",
                    };
                    let j5_open = sim.j5_bus_fault && servo_index >= 5;
                    let ok = !sim.leader_overvoltage && !sim.leader_brownout && !j5_open;
                    let txt = if j5_open {
                        "FAIL — J5 OPEN BUS (0.00V)".to_owned()
                    } else if sim.leader_overvoltage {
                        format!("CRITICAL FAIL — {:.2}V > 8.4V MAX", sim.leader_bus_v)
                    } else if sim.leader_brownout {
                        format!("FAIL — BROWNOUT ({:.2}V)", sim.leader_bus_v)
                    } else {
                        format!("PASS — {:.2}V (4.8..8.4V)", sim.leader_bus_v)
                    };
                    ("Leader 7.4V/5V Servo", ratio, sim.leader_bus_v, ok, txt)
                }
                ArmRole::Follower => {
                    let j5_open = sim.j5_bus_fault && servo_index >= 5;
                    let ok = !sim.follower_undervoltage && !j5_open;
                    let txt = if j5_open {
                        "FAIL — J5 OPEN BUS (0.00V)".to_owned()
                    } else if sim.follower_undervoltage {
                        format!("FAIL — UNDERVOLTAGE ({:.2}V < 9.0V)", sim.follower_bus_v)
                    } else {
                        format!("PASS — {:.2}V (9.0..12.6V)", sim.follower_bus_v)
                    };
                    (
                        "Follower 12V Pro Servo",
                        "1:345 Pro (~30 kg*cm)",
                        sim.follower_bus_v,
                        ok,
                        txt,
                    )
                }
            };
            AssemblyHoverInfo {
                title: format!("{arm_name} J{servo_index} (STS3215)"),
                rail_label: format!("Bus Rail: {rail_v:.2} V | Gear: {gear_ratio}"),
                detail: "JST-5264-3P half-duplex UART daisy-chain bus".to_owned(),
                status_label: status_txt,
                status_ok: ok,
            }
        }
        AssemblyPickKind::DriverBoard(role) => match role {
            ArmRole::Leader => {
                let ok = !sim.leader_overvoltage && !sim.leader_brownout;
                AssemblyHoverInfo {
                    title: "Seeed Bus Servo Driver Board (Leader)".to_owned(),
                    rail_label: format!("Direct DC Passthrough: {:.2} V", sim.leader_bus_v),
                    detail: "WARNING: Zero buck regulation — DC_IN goes straight to 7.4V servo VDD"
                        .to_owned(),
                    status_label: if sim.leader_overvoltage {
                        "CRITICAL FAIL — 12V ON 7.4V LEADER BUS".to_owned()
                    } else if sim.leader_brownout {
                        "FAIL — 5V RAIL BROWNOUT".to_owned()
                    } else {
                        "PASS — 5V Leader Rail Nominal".to_owned()
                    },
                    status_ok: ok,
                }
            }
            ArmRole::Follower => {
                let ok = !sim.follower_undervoltage;
                AssemblyHoverInfo {
                    title: "Seeed Bus Servo Driver Board (Follower)".to_owned(),
                    rail_label: format!("Direct DC Passthrough: {:.2} V", sim.follower_bus_v),
                    detail: "USB-C UART bridge + 5.5x2.1mm DC barrel passthrough to 12V Pro servos"
                        .to_owned(),
                    status_label: if ok {
                        "PASS — 12V Follower Rail Nominal".to_owned()
                    } else {
                        "FAIL — Follower Bus Undervoltage (< 9.0V)".to_owned()
                    },
                    status_ok: ok,
                }
            }
        },
        AssemblyPickKind::Psu(role) => match role {
            ArmRole::Leader => {
                let ok = !sim.leader_overvoltage && !sim.leader_brownout;
                AssemblyHoverInfo {
                    title: "5V DC Power Supply (Leader Arm Only)".to_owned(),
                    rail_label: format!(
                        "Bus: {:.2} V | Load: {:.0} mA",
                        sim.leader_bus_v, sim.leader_load_ma
                    ),
                    detail: "BLUE coded 5V >=4A center-positive barrel supply for 7.4V Leader"
                        .to_owned(),
                    status_label: if ok {
                        "PASS — 5V Supply Healthy".to_owned()
                    } else {
                        "FAIL — Leader Power Fault".to_owned()
                    },
                    status_ok: ok,
                }
            }
            ArmRole::Follower => {
                let ok = !sim.follower_undervoltage && !sim.leader_overvoltage;
                AssemblyHoverInfo {
                    title: "12V DC Power Supply (Follower Arm Only)".to_owned(),
                    rail_label: format!(
                        "Bus: {:.2} V | Load: {:.0} mA",
                        sim.follower_bus_v, sim.follower_load_ma
                    ),
                    detail: "RED coded 12V >=5A supply — NEVER connect to 7.4V Leader board!"
                        .to_owned(),
                    status_label: if sim.leader_overvoltage {
                        "HAZARD — SWAPPED INTO LEADER BOARD!".to_owned()
                    } else if sim.follower_undervoltage {
                        "FAIL — Undervoltage".to_owned()
                    } else {
                        "PASS — 12V Supply Healthy".to_owned()
                    },
                    status_ok: ok,
                }
            }
        },
        AssemblyPickKind::ArmBase(role) => match role {
            ArmRole::Leader => AssemblyHoverInfo {
                title: "SO-101 Leader Arm (Charcoal PLA+, 5V/7.4V)".to_owned(),
                rail_label: format!("Rail: {:.2} V | Gears: J2 1:345, J1/3 1:191, J4-6 1:147", sim.leader_bus_v),
                detail: "Low-backdrive teleoperation leader arm (abs max 8.4V)".to_owned(),
                status_label: if !sim.leader_overvoltage && !sim.leader_brownout && !sim.j5_bus_fault {
                    "PASS".to_owned()
                } else {
                    "FAULT ACTIVE".to_owned()
                },
                status_ok: !sim.leader_overvoltage && !sim.leader_brownout && !sim.j5_bus_fault,
            },
            ArmRole::Follower => AssemblyHoverInfo {
                title: "SO-101 Follower Arm (White PLA+, 12V Pro)".to_owned(),
                rail_label: format!("Rail: {:.2} V | All 6 Servos: 1:345 Pro (30 kg*cm)", sim.follower_bus_v),
                detail: "High-torque 12V Pro follower manipulator arm (9.0..12.6V)".to_owned(),
                status_label: if !sim.follower_undervoltage && !sim.j5_bus_fault {
                    "PASS".to_owned()
                } else {
                    "FAULT ACTIVE".to_owned()
                },
                status_ok: !sim.follower_undervoltage && !sim.j5_bus_fault,
            },
        },
    }
}

/// Switches visibility between Dual-Arm Assembly and 3D Workbench Kit scenes,
/// updates 6-DOF FK link transforms, renders live 12V/5V power-bus visuals & warnings,
/// and applies clean multi-material hover/selection highlights on all 3D BOM items.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_scene_and_gizmos(
    time: Res<Time>,
    state: Res<AppState>,
    mats: Res<SharedMaterials>,
    mut hl_cache: ResMut<MaterialHighlightCache>,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut gizmos: Gizmos,
    mut assembly_root: Query<&mut Visibility, (With<AssemblySceneRoot>, Without<KitSceneRoot>)>,
    mut kit_root: Query<&mut Visibility, (With<KitSceneRoot>, Without<AssemblySceneRoot>)>,
    mut printed_q: Query<(&ArmPrintedPart, &mut Transform), Without<ArmServoPart>>,
    mut servo_q: Query<(Entity, &ArmServoPart, &mut Transform), Without<ArmPrintedPart>>,
    kit_pick_q: Query<(Entity, &BomPickable, &GlobalTransform)>,
    children_q: Query<&Children>,
    mut mesh_mat_q: Query<(&OriginalMaterial, &mut MeshMaterial3d<StandardMaterial>)>,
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
            Vec3::new(0.0, 0.0008, 0.0),
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        ),
        UVec2::new(28, 18),
        Vec2::splat(0.05),
        Color::srgba(0.36, 0.48, 0.62, 0.28),
    );

    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 7.5).sin();
    let mut subtree = Vec::new();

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

        // Update real `.glb` STS3215 servo transforms + live safety fault coloring on child meshes
        let mut leader_servo_pos = [Vec3::ZERO; 6];
        let mut follower_servo_pos = [Vec3::ZERO; 6];

        for (ent, srv, mut tf) in &mut servo_q {
            let (fk, base_x) = match srv.role {
                ArmRole::Leader => (&leader_fk, LEADER_BASE_X),
                ArmRole::Follower => (&follower_fk, FOLLOWER_BASE_X),
            };
            let world_urdf = fk.links[srv.link as usize].mul(srv.local_urdf);
            let bevy_tf = world_urdf.to_bevy_for_yup_glb();
            let root_pos = bevy_tf.translation + Vec3::new(base_x, 0.0, 0.0);
            tf.translation = root_pos;
            tf.rotation = bevy_tf.rotation;

            // Center of servo housing (half-height above grounded bottom) for bus wires & hazard halos
            let center_world = root_pos + bevy_tf.rotation * Vec3::new(0.0, STS3215_HALF_HEIGHT_M, 0.0);
            let idx0 = (srv.servo_index - 1) as usize;
            match srv.role {
                ArmRole::Leader => leader_servo_pos[idx0] = center_world,
                ArmRole::Follower => follower_servo_pos[idx0] = center_world,
            }

            let is_j5_fault = state.sim_result.j5_bus_fault && srv.servo_index >= 5;
            let is_leader_overv =
                srv.role == ArmRole::Leader && state.sim_result.leader_overvoltage;
            let is_leader_brown =
                srv.role == ArmRole::Leader && state.sim_result.leader_brownout;
            let is_follower_underv =
                srv.role == ArmRole::Follower && state.sim_result.follower_undervoltage;

            let override_mat: Option<Handle<StandardMaterial>> = if is_leader_overv || is_j5_fault {
                gizmos.sphere(
                    Isometry3d::from_translation(center_world),
                    0.026 + 0.005 * pulse,
                    Color::srgba(1.0, 0.14, 0.14, 0.90),
                );
                Some(if pulse > 0.25 {
                    mats.servo_warn_red.clone()
                } else {
                    mats.servo_warn_amber.clone()
                })
            } else if is_leader_brown || is_follower_underv {
                if pulse > 0.35 {
                    Some(mats.servo_warn_amber.clone())
                } else {
                    None
                }
            } else {
                None
            };

            collect_subtree(ent, &children_q, &mut subtree);
            for &child in &subtree {
                if let Ok((orig, mut mat_comp)) = mesh_mat_q.get_mut(child) {
                    mat_comp.0 = match &override_mat {
                        Some(warn) => warn.clone(),
                        None => orig.0.clone(),
                    };
                }
            }
        }

        // Draw live 12V / 5V Power Supply Cables & Serial Daisy-Chain Bus Lines
        if state.show_bus_wires || !state.sim_result.overall_pass {
            let leader_psu = Vec3::new(LEADER_BASE_X - 0.11, 0.015, 0.08);
            let follower_psu = Vec3::new(FOLLOWER_BASE_X + 0.11, 0.015, 0.08);
            let leader_board = Vec3::new(LEADER_BASE_X - 0.048, 0.056, 0.0);
            let follower_board = Vec3::new(FOLLOWER_BASE_X - 0.048, 0.056, 0.0);

            let red_12v = Color::srgb(0.98, 0.18, 0.16);
            let blue_5v = Color::srgb(0.20, 0.62, 1.0);
            let amber_warn = Color::srgb(1.0, 0.68, 0.10);
            let crit_flash = Color::srgb(1.0, 0.10 + 0.25 * pulse, 0.10);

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
                let mid = Vec3::new(0.0, 0.08, 0.12);
                gizmos.linestrip([leader_psu, mid, follower_board], amber_warn);
            } else {
                gizmos.line(follower_psu, follower_board, red_12v);
            }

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
        // 3D Workbench Kit tab: multi-material amber hover + cyan selection highlighting!
        let selected = state.selected_bom_id.as_deref();
        let hovered = state.hovered_bom_id();

        for (ent, pick, gtf) in &kit_pick_q {
            let is_selected = selected == Some(pick.item_id);
            let is_hovered = hovered == Some(pick.item_id);

            collect_subtree(ent, &children_q, &mut subtree);
            for &child in &subtree {
                if let Ok((orig, mut mat_comp)) = mesh_mat_q.get_mut(child) {
                    if is_selected {
                        if let Some((_, sel_h)) = hl_cache.get_or_create(&orig.0, &mut std_materials) {
                            mat_comp.0 = sel_h;
                        }
                    } else if is_hovered {
                        if let Some((hov_h, _)) = hl_cache.get_or_create(&orig.0, &mut std_materials) {
                            mat_comp.0 = hov_h;
                        }
                    } else if mat_comp.0 != orig.0 {
                        mat_comp.0 = orig.0.clone();
                    }
                }
            }

            if is_selected || is_hovered {
                let (scale, rotation, translation) = gtf.to_scale_rotation_translation();
                let obb = WorldObb::new(translation, rotation, scale, pick.local_aabb());
                let center = obb.world_center();
                let base_r = (obb.footprint_radius_xz() + 0.012).max(0.032);

                if is_selected {
                    gizmos.circle(
                        Isometry3d::new(
                            Vec3::new(center.x, 0.0032, center.z),
                            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                        ),
                        base_r + 0.005 * pulse,
                        Color::srgb(0.16, 0.92, 1.0),
                    );
                    gizmos.circle(
                        Isometry3d::new(
                            Vec3::new(center.x, 0.0036, center.z),
                            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                        ),
                        base_r + 0.010 + 0.005 * pulse,
                        Color::srgba(0.16, 0.92, 1.0, 0.55),
                    );
                }
                if is_hovered {
                    let ring_r = if is_selected { base_r + 0.018 } else { base_r + 0.004 * pulse };
                    gizmos.circle(
                        Isometry3d::new(
                            Vec3::new(center.x, 0.0040, center.z),
                            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                        ),
                        ring_r,
                        Color::srgb(1.0, 0.74, 0.14),
                    );
                    gizmos.circle(
                        Isometry3d::new(
                            Vec3::new(center.x, 0.0042, center.z),
                            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                        ),
                        ring_r + 0.006,
                        Color::srgba(1.0, 0.78, 0.22, 0.65),
                    );
                }
            }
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
