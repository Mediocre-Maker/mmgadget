//! Smooth orbit / pan / zoom camera controller for the 3D viewport.

use bevy::{
    input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel},
    prelude::*,
};

use crate::state::{AppState, AppTab};

/// Orbital camera state mounted on the primary `Camera3d`.
#[derive(Component, Clone, Debug)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
    pub desired_yaw: f32,
    pub desired_pitch: f32,
    pub desired_distance: f32,
    pub desired_target: Vec3,
}

impl OrbitCamera {
    pub fn for_tab(tab: AppTab) -> Self {
        let mut cam = Self {
            yaw: 0.34,
            pitch: 0.34,
            distance: 0.98,
            target: Vec3::new(0.06, 0.14, 0.02),
            desired_yaw: 0.34,
            desired_pitch: 0.34,
            desired_distance: 0.98,
            desired_target: Vec3::new(0.06, 0.14, 0.02),
        };
        cam.set_tab_view(tab);
        cam.yaw = cam.desired_yaw;
        cam.pitch = cam.desired_pitch;
        cam.distance = cam.desired_distance;
        cam.target = cam.desired_target;
        cam
    }

    pub fn set_tab_view(&mut self, tab: AppTab) {
        match tab {
            AppTab::AssemblyFk => {
                self.desired_yaw = 0.34;
                self.desired_pitch = 0.34;
                self.desired_distance = 0.98;
                self.desired_target = Vec3::new(0.06, 0.14, 0.02);
            }
            AppTab::BomKit => {
                self.desired_yaw = 0.12;
                self.desired_pitch = 0.78;
                self.desired_distance = 1.05;
                self.desired_target = Vec3::new(0.0, 0.02, 0.03);
            }
            AppTab::SafetyScenarios => {
                self.desired_yaw = 0.28;
                self.desired_pitch = 0.38;
                self.desired_distance = 1.02;
                self.desired_target = Vec3::new(0.05, 0.14, 0.03);
            }
        }
    }

    pub fn compute_transform(&self) -> Transform {
        let cos_p = self.pitch.cos();
        let offset = Vec3::new(
            self.distance * cos_p * self.yaw.sin(),
            self.distance * self.pitch.sin(),
            self.distance * cos_p * self.yaw.cos(),
        );
        Transform::from_translation(self.target + offset).looking_at(self.target, Vec3::Y)
    }
}

/// Processes orbit/pan/zoom pointer controls when Egui does not own the pointer.
pub fn orbit_camera_input(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut motion_reader: MessageReader<MouseMotion>,
    mut wheel_reader: MessageReader<MouseWheel>,
    mut cam_q: Query<&mut OrbitCamera>,
) {
    let Ok(mut cam) = cam_q.single_mut() else {
        return;
    };

    let mut delta = Vec2::ZERO;
    for ev in motion_reader.read() {
        delta += ev.delta;
    }

    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let panning = mouse_buttons.pressed(MouseButton::Right)
        || mouse_buttons.pressed(MouseButton::Middle)
        || (mouse_buttons.pressed(MouseButton::Left) && shift);
    let orbiting = mouse_buttons.pressed(MouseButton::Left) && !shift;

    if orbiting && delta.length_squared() > 0.0 {
        cam.desired_yaw -= delta.x * 0.0065;
        cam.desired_pitch = (cam.desired_pitch + delta.y * 0.0065).clamp(0.08, 1.45);
    } else if panning && delta.length_squared() > 0.0 {
        let tf = cam.compute_transform();
        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let pan_scale = cam.desired_distance * 0.0014;
        cam.desired_target += (-right * delta.x + up * delta.y) * pan_scale;
        cam.desired_target.y = cam.desired_target.y.clamp(-0.05, 0.60);
    }

    for ev in wheel_reader.read() {
        let scroll = match ev.unit {
            MouseScrollUnit::Line => ev.y * 0.10,
            MouseScrollUnit::Pixel => ev.y * 0.0015,
        };
        cam.desired_distance = (cam.desired_distance * (1.0 - scroll)).clamp(0.28, 2.20);
    }
}

/// Applies tab transitions, focus requests, and exponential smoothing to `OrbitCamera`.
pub fn orbit_camera_sync(
    time: Res<Time>,
    mut state: ResMut<AppState>,
    mut cam_q: Query<(&mut OrbitCamera, &mut Transform)>,
) {
    let Ok((mut cam, mut tf)) = cam_q.single_mut() else {
        return;
    };

    if state.active_tab != state.previous_tab {
        cam.set_tab_view(state.active_tab);
        state.previous_tab = state.active_tab;
    }
    if state.camera_reset_request {
        cam.set_tab_view(state.active_tab);
        state.camera_reset_request = false;
    }
    if let Some(focus) = state.camera_focus_request.take() {
        cam.desired_target = focus;
        cam.desired_distance = 0.56;
        cam.desired_pitch = 0.62;
    }

    let alpha = 1.0 - (-10.0 * time.delta_secs()).exp();
    cam.yaw += (cam.desired_yaw - cam.yaw) * alpha;
    cam.pitch += (cam.desired_pitch - cam.pitch) * alpha;
    cam.distance += (cam.desired_distance - cam.distance) * alpha;
    cam.target = cam.target.lerp(cam.desired_target, alpha);
    *tf = cam.compute_transform();
}
