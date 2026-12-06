//! `so101-web` — Interactive Bevy 0.20.1 + `bevy_egui` 0.43.1 WASM/WebGPU digital twin
//! for the dual-arm LeRobot SO-101 (Seeed Studio Arm Motor Kit Pro).

pub mod camera;
pub mod scene;
pub mod state;
pub mod ui;

use bevy::{
    light::DirectionalLightShadowMap,
    prelude::*,
};
#[cfg(target_arch = "wasm32")]
use bevy::render::{
    RenderPlugin,
    settings::{Backends, RenderCreation, WgpuSettings},
};
use bevy_egui::{
    EguiPlugin, EguiPrimaryContextPass,
    input::egui_wants_any_pointer_input,
};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

use camera::{orbit_camera_input, orbit_camera_sync};
use scene::{
    attach_original_materials, detect_graphics_backend, pick_3d_scene_system, setup_scene,
    update_scene_and_gizmos,
};
use state::AppState;
use ui::render_ui_system;

/// Core plugin registering the SO-101 3D scene, URDF FK kinematics, 3D picking, and Egui panels.
pub struct So101DigitalTwinPlugin {
    pub initial_query: Option<String>,
}

impl Plugin for So101DigitalTwinPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DirectionalLightShadowMap { size: 2048 })
            .insert_resource(AppState::new(self.initial_query.as_deref()))
            .add_plugins(EguiPlugin::default())
            .add_systems(Startup, setup_scene)
            .add_systems(EguiPrimaryContextPass, render_ui_system)
            .add_systems(
                Update,
                (
                    detect_graphics_backend,
                    attach_original_materials,
                    orbit_camera_input.run_if(not(egui_wants_any_pointer_input)),
                    orbit_camera_sync,
                    pick_3d_scene_system,
                    update_scene_and_gizmos,
                )
                    .chain(),
            );
    }
}

/// Builds the Bevy `App` targeting either a web `<canvas>` selector or a native desktop window.
pub fn build_app(canvas_selector: Option<String>, initial_query: Option<String>) -> App {
    let mut app = App::new();

    let primary_window = Window {
        title: "LeRobot SO-101 Dual-Arm Digital Twin (Seeed Pro)".to_owned(),
        canvas: canvas_selector,
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        ..default()
    };

    let plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(primary_window),
            ..default()
        })
        .set(AssetPlugin {
            // Static web hosts do not serve `.meta` sidecar files
            meta_check: bevy::asset::AssetMetaCheck::Never,
            ..default()
        });

    #[cfg(target_arch = "wasm32")]
    let plugins = {
        #[cfg(feature = "webgpu")]
        let backends = Some(Backends::BROWSER_WEBGPU);
        #[cfg(all(feature = "webgl2", not(feature = "webgpu")))]
        let backends = Some(Backends::GL);
        #[cfg(not(any(feature = "webgpu", feature = "webgl2")))]
        let backends = Some(Backends::GL);

        plugins.set(RenderPlugin {
            render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                backends,
                ..default()
            })),
            ..default()
        })
    };

    app.add_plugins(plugins)
        .add_plugins(So101DigitalTwinPlugin { initial_query });

    app
}

/// WebAssembly entrypoint invoked by `web/app.js` to mount the Bevy canvas.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn start_so101_app(canvas_selector: &str, query_string: &str) {
    let initial_query = if query_string.trim().is_empty() {
        web_sys::window()
            .and_then(|w| w.location().search().ok())
            .filter(|s| !s.is_empty())
    } else {
        Some(query_string.to_owned())
    };
    build_app(Some(canvas_selector.to_owned()), initial_query).run();
}
