mod axes;
mod bench;
mod colours;
use colours::{Theme, Palette};
mod route;
mod diagnostics;
mod model;
mod playback;
mod telemetry;
mod ui;

use bevy::{
    camera::{RenderTarget, CameraOutputMode, visibility::RenderLayers},
    light::GlobalAmbientLight,
    prelude::*,
    render::render_resource::{TextureFormat, BlendState},
    window::{WindowResolution, WindowCloseRequested, ExitCondition},
};
use bevy_egui::{EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext};
use playback::Flight;
use std::path::PathBuf;

#[derive(Component)]
struct Aircraft;
#[derive(Component)]
struct SceneCamera;
#[derive(Component)]
struct MapCamera;
#[derive(Resource)]
struct MapImage(Handle<Image>);
#[derive(Component)]
struct MapMarker;
#[derive(Component)]
struct Backdrop;

#[derive(Resource)]
struct ViewState {
    bean: bool,
    scenery: bool,
    split: f32,
    map_yaw: f32,
    map_pitch: f32,
    map_zoom: f32,
    map_aspect: f32,
    attitude_aspect: f32,
    follow: bool,
    model_name: String,
    model_yaw: f32,
    orbit_yaw: f32,
    orbit_pitch: f32,
    distance: f32,
    grid: bool,
    axes: bool,
    body_axes: bool,
    recent: Vec<PathBuf>,
    status: String,
}

impl Default for ViewState {
    fn default() -> Self {
        Self { bean:true, scenery:false, split: 2.0/3.0, map_yaw: 0.75, map_pitch: 0.42, map_zoom: 1.0,
            map_aspect: 1.0, attitude_aspect: 1.0, follow: false, model_name: "Bean".into(),model_yaw:0.0, orbit_yaw:0.72,
            orbit_pitch:0.40,distance:7.0,grid:true,axes:true,body_axes:true,recent:Vec::new(),
            status:"Open a telemetry file to begin.".into() }
    }
}
impl ViewState {
    fn remember(&mut self, path: &PathBuf) {
        if self.recent.first() == Some(path) { return; }
        self.recent.retain(|other| other!=path);
        self.recent.insert(0,path.clone());
        self.recent.truncate(6);
    }
    fn reset_camera(&mut self) { self.reset_map(); self.reset_attitude(); }
    fn reset_map(&mut self) { self.map_zoom=1.0; self.map_yaw=0.75; self.map_pitch=0.42; self.follow=false; }
    fn reset_attitude(&mut self) { self.orbit_yaw=0.72; self.orbit_pitch=0.40; self.distance=7.0; }
}

// This viewer owns one native window. Exit the runner while its render surface
// still exists, instead of waiting for the last window entity to be removed.
fn request_exit(source: &str, exit: &mut MessageWriter<AppExit>) {
    eprintln!("[IRIS] {source} received. Requesting AppExit.");
    exit.write(AppExit::Success);
}

fn window_exit(
    mut close: MessageReader<WindowCloseRequested>,
    mut exit: MessageWriter<AppExit>,
) {
    if close.read().count() > 0 {
        request_exit("Window close", &mut exit);
    }
}

fn trace_exit(mut events: MessageReader<AppExit>) {
    if events.read().count() > 0 {
        eprintln!("[IRIS] AppExit reached the final schedule.");
    }
}

fn main() -> AppExit {
    let mut app=App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        close_when_requested: false,
        exit_condition: ExitCondition::OnPrimaryClosed,
        primary_window: Some(Window { title:"IRIS".into(),resolution:WindowResolution::new(1280,800),
            ..default() }), ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .init_resource::<Theme>()
    .init_resource::<ViewState>()
    .add_systems(Startup,setup)
    .add_systems(PreUpdate,window_exit)
    .add_systems(Last,trace_exit)
    .add_systems(Update,(playback::advance,apply_palette,update_scene,update_backdrop,route::draw).chain())
    .add_systems(EguiPrimaryContextPass, ui::interface);
    if let Some(path)=std::env::args_os().nth(1) {
        match Flight::open(PathBuf::from(path)) {
            Ok(f)=>{app.insert_resource(f);}
            Err(e)=>eprintln!("IRIS: {e}"),
        }
    }
    eprintln!("[IRIS] Starting window loop.");
    let status = app.run();
    eprintln!("[IRIS] Bevy runner returned {status:?}.");
    status
}

fn setup(theme:Res<Theme>,mut commands:Commands,mut images:ResMut<Assets<Image>>,mut egui_settings:ResMut<EguiGlobalSettings>,mut meshes:ResMut<Assets<Mesh>>,mut materials:ResMut<Assets<StandardMaterial>>) {
    // Egui now attaches to a camera. Keep its camera full-window and give the
    // scene camera its own viewport so dragging the divider never clips menus.
    egui_settings.auto_create_primary_context = false;
    // Do not let the attitude camera clear the map. Egui samples this image.
    let image = images.add(Image::new_target_texture(
        960, 720, TextureFormat::Rgba8UnormSrgb, None));
    commands.insert_resource(MapImage(image.clone()));
    let p = theme.current;
    commands.spawn((MapCamera, Camera3d::default(), RenderTarget::Image(image.into()), Camera {
        order: -1, clear_color: ClearColorConfig::Custom(p.map_background.scene()),
        ..default()
    }, Transform::from_xyz(8.0,6.0,8.0).looking_at(Vec3::ZERO,Vec3::Y)));
    commands.spawn((SceneCamera, Camera3d::default(), RenderLayers::layer(1),
        Camera {
            order: 1,
            output_mode: CameraOutputMode::Write {
                blend_state: None,
                clear_color: ClearColorConfig::None,
            },
            clear_color: ClearColorConfig::Custom(p.attitude_background.scene()),
            ..default()
        }, Transform::from_xyz(4.0,3.0,6.0).looking_at(Vec3::ZERO,Vec3::Y)));
    commands.spawn((
        PrimaryEguiContext,
        Camera2d,
        RenderLayers::none(),
        Camera {
            order: 2,
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
    ));
    commands.spawn((Backdrop, Mesh3d(meshes.add(model::backdrop(&p))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color:Color::WHITE, unlit:true, cull_mode:None,
            ..default()
        })), Transform::from_xyz(0.0,-1.5,0.0)));
    let mesh = meshes.add(model::bean(&p));
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE, perceptual_roughness: 0.75,
        cull_mode: None, ..default()
    });
    commands.spawn((Aircraft, RenderLayers::layer(1), Mesh3d(mesh.clone()),
        MeshMaterial3d(material.clone()),Transform::IDENTITY));
    commands.spawn((MapMarker, Mesh3d(mesh), MeshMaterial3d(material),
        Transform::IDENTITY, Visibility::Hidden));
    commands.spawn((RenderLayers::layer(0).with(1),DirectionalLight { color:p.sunlight.scene(), illuminance:9000.0,shadow_maps_enabled:false,..default() },
        Transform::from_xyz(4.0,6.0,3.0).looking_at(Vec3::ZERO,Vec3::Y)));
    commands.insert_resource(GlobalAmbientLight { color:p.ambient.scene(),brightness:250.0,..default() });
}

fn orbit(target: Vec3, yaw: f32, pitch: f32, distance: f32) -> Transform {
    let (s,c) = yaw.sin_cos();
    let (sp,cp) = pitch.sin_cos();
    Transform::from_translation(target + Vec3::new(s*cp,sp,c*cp)*distance)
        .looking_at(target,Vec3::Y)
}

fn update_backdrop(view: Res<ViewState>, flight: Option<Res<Flight>>,
    mut backdrop: Query<(&mut Transform,&mut Visibility),With<Backdrop>>) {
    for (mut t,mut v) in &mut backdrop {
        t.translation.y = flight.as_deref().filter(|f| f.estimate).map_or(-1.5,|f| f.route.floor);
        *v = if view.scenery && view.map_pitch > 0.0 { Visibility::Visible } else { Visibility::Hidden };
    }
}

fn update_scene(
    flight: Option<Res<Flight>>, view: Res<ViewState>,
    mut objects: Query<(&mut Transform, Has<Aircraft>, Has<SceneCamera>, Has<MapCamera>, Has<MapMarker>),
        Or<(With<Aircraft>, With<SceneCamera>, With<MapCamera>, With<MapMarker>)>>,
    mut visibility: Query<&mut Visibility, With<MapMarker>>,
) {
    let cursor = flight.as_deref().and_then(|f| f.route.cursor(f)).map(|(_,p)| p);
    let rotation = flight.as_ref().map_or(Quat::IDENTITY, |f| f.rotation())
        * Quat::from_rotation_y(view.model_yaw.to_radians());
    let target = if view.follow { cursor.unwrap_or_default() } else { Vec3::ZERO };
    let distance = 12.0 * view.map_zoom / view.map_aspect.clamp(0.05,1.0);
    if let Ok(mut v) = visibility.single_mut() {
        *v = if cursor.is_some() { Visibility::Visible } else { Visibility::Hidden };
    }
    for (mut t, aircraft, attitude, map, marker) in &mut objects {
        if aircraft { t.rotation = rotation; }
        if attitude {
            *t = orbit(Vec3::ZERO,view.orbit_yaw,view.orbit_pitch,
                view.distance / view.attitude_aspect.clamp(0.05,1.0));
        }
        if map { *t = orbit(target,view.map_yaw,view.map_pitch,distance); }
        if marker {
            t.translation = cursor.unwrap_or_default();
            t.rotation = rotation;
            t.scale = Vec3::splat(0.24 * view.map_zoom.min(1.0));
        }
    }
}

#[cfg(test)]
mod shutdown_tests {
    use super::*;

    #[test]
    fn window_close_requests_app_exit_in_one_update() {
        let mut app = App::new();
        app.add_message::<WindowCloseRequested>()
            .add_systems(PreUpdate, window_exit);
        let window = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(WindowCloseRequested { window });
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }
}

// Only rebuild tinted geometry when a relevant swatch or model changes.
fn apply_palette(
    theme: Res<Theme>, view: Res<ViewState>, mut previous: Local<Option<(Palette,bool)>>,
    mut cameras: Query<(&mut Camera,Has<MapCamera>),Or<(With<MapCamera>,With<SceneCamera>)>>,
    mut clear: ResMut<ClearColor>, mut ambient: ResMut<GlobalAmbientLight>,
    mut lights: Query<&mut DirectionalLight>,
    aircraft: Query<(&Mesh3d,&MeshMaterial3d<StandardMaterial>),With<Aircraft>>,
    backdrop: Query<&Mesh3d,With<Backdrop>>,
    mut materials: ResMut<Assets<StandardMaterial>>, mut meshes: ResMut<Assets<Mesh>>,
) {
    let p = theme.current;
    if *previous == Some((p,view.bean)) { return; }
    let old = previous.replace((p,view.bean));
    clear.0 = p.window.scene();
    ambient.color = p.ambient.scene();
    for mut light in &mut lights { light.color = p.sunlight.scene(); }
    for (mut camera,map) in &mut cameras {
        camera.clear_color = ClearColorConfig::Custom(if map {
            p.map_background.scene()
        } else { p.attitude_background.scene() });
    }
    if let Ok((mesh,material)) = aircraft.single() {
        if let Some(mut mat) = materials.get_mut(&material.0) {
            mat.base_color = if view.bean { Color::WHITE } else { p.aircraft.scene() };
        }
        if view.bean && old.is_some_and(|(q,_)|
            (p.aircraft,p.nose_band,p.dorsal_stripe)!=(q.aircraft,q.nose_band,q.dorsal_stripe)) {
            if let Some(mut asset) = meshes.get_mut(&mesh.0) { *asset = model::bean(&p); }
        }
    }
    let landscape = |v: Palette| [v.ground,v.ground_edge,v.near_ridge,v.valley,v.far_ridge,
        v.foothills,v.horizon,v.low_sky,v.middle_sky,v.upper_sky,v.zenith];
    if old.is_some_and(|(q,_)| landscape(q)!=landscape(p)) {
        for mesh in &backdrop {
            if let Some(mut asset) = meshes.get_mut(&mesh.0) { *asset = model::backdrop(&p); }
        }
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    #[test]
    fn recent_paths_are_unique_and_capped() {
        let mut v = ViewState::default();
        for i in 0..9 { v.remember(&PathBuf::from(format!("{i}.bin"))); }
        v.remember(&PathBuf::from("4.bin"));
        assert_eq!(v.recent.len(),6);
        assert_eq!(v.recent[0],PathBuf::from("4.bin"));
        assert_eq!(v.recent[1],PathBuf::from("8.bin"));
        assert_eq!(v.recent.iter().filter(|p|p.ends_with("4.bin")).count(),1);
    }
}
