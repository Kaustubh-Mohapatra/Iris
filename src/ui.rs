use bevy::{prelude::*,camera::Viewport,window::PrimaryWindow};
use bevy_egui::{egui,EguiContexts};
use crate::{model,playback::{self,Flight},Aircraft,SceneCamera,ViewState,MapMarker};

#[derive(Default)]
enum Action { #[default] None, Open, Recent(std::path::PathBuf), Reload, Close, Import, Bean, Quit }

pub fn interface(
    mut theme:ResMut<crate::colours::Theme>,
    map_image:Res<crate::MapImage>,mut images:ResMut<Assets<Image>>,
    mut contexts:EguiContexts,mut commands:Commands,mut flight:Option<ResMut<Flight>>,
    mut view:ResMut<ViewState>,mut meshes:ResMut<Assets<Mesh>>,
    mut aircraft:Query<&mut Mesh3d,Or<(With<Aircraft>,With<MapMarker>)>>,mut camera:Query<&mut Camera,With<SceneCamera>>,
    windows:Query<&Window,With<PrimaryWindow>>,mut exit:MessageWriter<AppExit>,
) {
    let texture = contexts.add_image(bevy_egui::EguiTextureHandle::Strong(map_image.0.clone()));
    let Ok(ctx)=contexts.ctx_mut() else { return; };
    let p = theme.current;
    let mut visuals = egui::Visuals::dark();
    p.style(&mut visuals);
    ctx.set_visuals(visuals);
    let mut root_ui = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("iris_root"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    let mut action=Action::None;
    let mut rebuild=false;
    let loaded=flight.is_some();
    if let Some(f)=flight.as_deref() { view.remember(&f.path); }

    egui::Panel::top("menu").show(&mut root_ui,|ui| {
        egui::MenuBar::new().ui(ui,|ui| {
            ui.strong("IRIS");
            ui.separator();
            ui.menu_button("File",|ui| {
                if ui.button("Open telemetry...    Ctrl+O").clicked(){action=Action::Open;ui.close();}
                if ui.add_enabled(loaded,egui::Button::new("Reload current log    Ctrl+R")).clicked(){
                    action=Action::Reload; ui.close();
                }
                if !view.recent.is_empty() {
                    ui.menu_button("Recent logs",|ui| {
                        for (index,path) in view.recent.iter().enumerate() {
                            let name=path.file_name().unwrap_or_default().to_string_lossy();
                            if ui.button(format!("{}   {}",index+1,name)).on_hover_text(path.display().to_string()).clicked(){
                                action=Action::Recent(path.clone()); ui.close();
                            }
                        }
                    });
                }
                if ui.add_enabled(loaded,egui::Button::new("Close telemetry")).clicked(){action=Action::Close;ui.close();}
                ui.separator();
                if ui.button("Exit").clicked(){action=Action::Quit;ui.close();}
            });
            ui.menu_button("Model",|ui| {
                if ui.button("Import OBJ...").clicked(){action=Action::Import;ui.close();}
                if ui.button("Default bean").clicked(){action=Action::Bean;ui.close();}
                ui.separator();
                ui.label("Model heading offset");
                for angle in [0.0,90.0,180.0,270.0] {
                    if ui.selectable_value(&mut view.model_yaw,angle,format!("{angle:.0}°")).clicked(){ui.close();}
                }
            });
            ui.menu_button("View",|ui| {
                ui.checkbox(&mut view.scenery,"Illustrative landscape");
                ui.checkbox(&mut view.grid,"Ground grid");
                ui.menu_button("Attitude axes",|ui| {
                    ui.checkbox(&mut view.axes,"Show XYZ indicator");
                    ui.radio_value(&mut view.body_axes,true,"Body • follows aircraft");
                    ui.radio_value(&mut view.body_axes,false,"World • fixed reference");
                });
                ui.checkbox(&mut view.follow,"Follow aircraft");
                if ui.button("Reset split to 2:1").clicked(){view.split=2.0/3.0;ui.close();}
                if ui.button("Fit full course    F").clicked(){view.reset_map();ui.close();}
                if ui.button("Reset attitude view").clicked(){view.reset_attitude();ui.close();}
                if ui.button("Reset cameras").clicked(){view.reset_camera();ui.close();}
            });
            ui.menu_button("Playback",|ui| {
                if let Some(f)=flight.as_deref_mut(){
                    if ui.button(if f.playing {"Pause"} else {"Play"}).clicked(){f.toggle();ui.close();}
                    if ui.button("First record    Home").clicked(){f.jump(0.0);ui.close();}
                    if ui.button("Last record    End").clicked(){f.jump(f.duration());ui.close();}
                    if ui.button("Back 5 s    Shift+Left").clicked(){f.jump(f.playhead-5.0);ui.close();}
                    if ui.button("Forward 5 s    Shift+Right").clicked(){f.jump(f.playhead+5.0);ui.close();}
                    if ui.button("Skip calibration").clicked(){
                        if let Some(&t)=f.times.get(f.calibration_count) {
                            f.jump(t); f.manual_frame=Some(f.calibration_count);
                        }
                        ui.close();
                    }
                    ui.separator();
                    for speed in [0.25,0.5,1.0,2.0,4.0,8.0] {
                        if ui.selectable_value(&mut f.speed,speed,format!("{speed}x")).clicked(){ui.close();}
                    }
                } else {ui.label("Open telemetry first.");}
            });
            ui.menu_button("Telemetry",|ui| {
                if let Some(f)=flight.as_deref_mut(){
                    ui.label("Timestamp units");
                    rebuild |= ui.radio_value(&mut f.seconds_per_tick,0.001,"Milliseconds").changed();
                    rebuild |= ui.radio_value(&mut f.seconds_per_tick,0.000001,"Microseconds").changed();
                    ui.separator();
                    rebuild |= ui.checkbox(&mut f.inverse,"Invert recorded quaternion").changed();
                    rebuild |= ui.checkbox(&mut f.estimate,"Inertial position estimate").changed();
                    rebuild |= ui.checkbox(&mut f.ignore_altitude,"Ignore altitude readings").changed();
                    ui.small("Off uses alt_diff for Z when available. Pressure is display only.");
                    rebuild |= ui.checkbox(&mut f.stationary_start,"Stationary start (6 s)").changed();
                    ui.small("Disable if moving during the first six seconds.");
                    if f.stationary_start {
                        rebuild |= ui.checkbox(&mut f.bench,"Bench mode (assume stops)").changed();
                        ui.small("Turn off for flight. Steady travel can look like rest.");
                    }
                    ui.label("Stationary acceleration direction");
                    rebuild |= ui.radio_value(&mut f.gravity_sign,1.0,"+Z").changed();
                    rebuild |= ui.radio_value(&mut f.gravity_sign,-1.0,"-Z").changed();
                } else {ui.label("Open telemetry first.");}
            });
            theme.menu(ui);
            ui.menu_button("Help",|ui| {
                ui.label("Space: Play / Pause");
                ui.label("Left / Right: Previous / next record");
                ui.label("Drag viewport: Orbit");
                ui.label("Scroll viewport: Zoom");
                ui.label("Ctrl+O: Open log / Ctrl+R: Reload");
                ui.label("Shift+Left / Right: Jump 5 seconds");
                ui.label("Home / End: First / last record");
                ui.label("F: Fit full course");
                ui.label("Axes: filled tips face you, hollow tips face away.");
                ui.label("Double-click divider to restore 2:1.");
                ui.label("Circle: start / square: end");
            });
            ui.separator();
            if let Some(f) = flight.as_deref_mut() {
                let name = f.path.file_name().unwrap_or_default().to_string_lossy();
                ui.strong(name.to_string()).on_hover_text(f.path.display().to_string());
                if f.bias.is_some() && ui.available_width() >= 125.0 {
                    rebuild |= ui.checkbox(&mut f.bench,"Bench mode")
                        .on_hover_text("For stationary tests only. Disable for real flights.").changed();
                }
            } else { ui.small("No log open"); }
        });
    });

    if ctx.input(|i|i.modifiers.ctrl && i.key_pressed(egui::Key::O)){action=Action::Open;}
    if !ctx.egui_wants_keyboard_input() {
        if loaded && ctx.input(|i|i.modifiers.ctrl && i.key_pressed(egui::Key::R)){ action=Action::Reload; }
        if ctx.input(|i|!i.modifiers.ctrl && i.key_pressed(egui::Key::F)){ view.reset_map(); }
        if let Some(f)=flight.as_deref_mut() {
            if ctx.input(|i|i.key_pressed(egui::Key::Space)){f.toggle();}
            if ctx.input(|i|i.key_pressed(egui::Key::Home)){f.jump(0.0);}
            if ctx.input(|i|i.key_pressed(egui::Key::End)){f.jump(f.duration());}
            for (key,dir) in [(egui::Key::ArrowLeft,-1),(egui::Key::ArrowRight,1)] {
                if ctx.input(|i|i.key_pressed(key)){
                    if ctx.input(|i|i.modifiers.shift){ f.jump(f.playhead+5.0*dir as f64); }
                    else { f.step(dir); }
                }
            }
        }
    }
    if rebuild {if let Some(f)=flight.as_deref_mut(){f.playing=false;f.rebuild();}}

    theme.panel(&mut root_ui);
    egui::Panel::bottom("timeline").frame(egui::Frame::new().fill(p.timeline.ui()).inner_margin(6)).resizable(true).default_size(94.0).min_size(78.0).show(&mut root_ui,|ui| {
        ui.visuals_mut().override_text_color = Some(p.timeline_text.ui());
        if let Some(f)=flight.as_deref_mut() { controls(ui,f,&p); }
        else { p.slider(ui.visuals_mut()); let mut empty_time=0.0f64; ui.add_enabled(false,egui::Slider::new(&mut empty_time,0.0..=1.0).show_value(false));ui.label("No flight loaded"); }
        ui.separator(); ui.small(view.status.as_str());
        ui.take_available_space();
    });

    let mut panes = [egui::Rect::NOTHING; 2];
    egui::CentralPanel::default().frame(egui::Frame::new()).show(&mut root_ui, |ui| {
        let area = ui.available_rect_before_wrap();
        if area.width() < 36.0 || area.height() < 24.0 { return; }
        let gap = 6.0;
        let usable = area.width() - gap;
        let x = area.left() + view.split * usable;
        let handle = egui::Rect::from_min_max(egui::pos2(x,area.top()),egui::pos2(x+gap,area.bottom()));
        let drag = ui.interact(handle,ui.id().with("split"),egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if drag.double_clicked() { view.split = 2.0/3.0; }
        else if drag.dragged() {
            if let Some(pos) = drag.interact_pointer_pos() {
                view.split = ((pos.x-area.left()-gap/2.0)/usable).clamp(0.32,0.83);
            }
        }
        let x = area.left() + view.split*usable;
        let mid = area.center().y;
        let map = egui::Rect::from_min_max(area.min,egui::pos2(x,area.bottom()));
        let attitude = egui::Rect::from_min_max(egui::pos2(x+gap,area.top()),egui::pos2(area.right(),mid-gap/2.0));
        let feed = egui::Rect::from_min_max(egui::pos2(x+gap,mid+gap/2.0),area.max);
        panes = [map,attitude];
        view.map_aspect = map.width()/map.height();
        view.attitude_aspect = attitude.width()/attitude.height();
        let border = if drag.hovered() || drag.dragged() {p.divider_hover.ui()} else {p.divider.ui()};
        ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x,area.top()),egui::vec2(gap,area.height())),0.0,border);
        ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x+gap,mid-gap/2.0),egui::vec2(feed.width(),gap)),0.0,p.divider.ui());
        for (k,rect) in panes.iter().copied().enumerate() {
            let hit = ui.interact(rect,ui.id().with(("orbit",k)),egui::Sense::drag());
            let delta = if hit.dragged() { ui.input(|i|i.pointer.delta()) } else {egui::Vec2::ZERO};
            let zoom = if hit.hovered() { ui.input(|i|(-i.smooth_scroll_delta.y*0.002).exp()) } else {1.0};
            if k==0 {
                view.map_yaw -= delta.x*0.008;
                view.map_pitch = (view.map_pitch+delta.y*0.008).clamp(-1.52,1.52);
                view.map_zoom = (view.map_zoom*zoom).clamp(0.06,1.55);
            } else {
                view.orbit_yaw -= delta.x*0.008;
                view.orbit_pitch = (view.orbit_pitch+delta.y*0.008).clamp(-1.52,1.52);
                view.distance = (view.distance*zoom).clamp(2.5,35.0);
            }
        }
        let paint = ui.painter().with_clip_rect(map);
        let pixels = map.size() * ctx.pixels_per_point();
        let factor = (3072.0 / pixels.x.max(pixels.y)).min(1.0);
        let width = (pixels.x * factor).round().max(2.0) as u32;
        let height = (pixels.y * factor).round().max(2.0) as u32;
        if images.get(&map_image.0).is_some_and(|img| img.width()!=width || img.height()!=height) {
            if let Some(mut img) = images.get_mut(&map_image.0) {
                img.resize(bevy::render::render_resource::Extent3d {
                    width, height, depth_or_array_layers: 1
                });
            }
        }
        paint.image(texture,map,egui::Rect::from_min_max(egui::pos2(0.0,0.0),egui::pos2(1.0,1.0)),egui::Color32::WHITE);
        let label = |at,align,text:&str| {
            paint.text(at,align,text,egui::FontId::proportional(14.0),p.map_label.ui());
        };
        label(map.left_top()+egui::vec2(14.0,12.0),egui::Align2::LEFT_TOP,&format!("3D flight path  /  {}",flight.as_deref().map_or("Overview",Flight::drift_mode)));
        let caption = match flight.as_deref() {
            None => "File > Open telemetry to load a flight".to_owned(),
            Some(f) if !f.estimate => "Enable inertial position in Telemetry".to_owned(),
            Some(f) if f.route.scale<=0.0 || f.records.len()==f.calibration_count => "No usable position data".to_owned(),
            Some(f) => format!("{}   •   1 grid cell = {:.2} m   •   Subject to drift",
                if view.follow {"Following aircraft"} else {"Full course"},0.5/f.route.scale),
        };
        label(map.left_bottom()+egui::vec2(14.0,-12.0),egui::Align2::LEFT_BOTTOM,&caption);
        ui.painter().with_clip_rect(attitude).text(attitude.left_top()+egui::vec2(12.0,10.0),
            egui::Align2::LEFT_TOP,format!("Attitude  /  {}",view.model_name),
            egui::FontId::proportional(14.0),p.attitude_label.ui());
        if view.axes {
            let body = flight.as_deref().map_or(Quat::IDENTITY,Flight::rotation);
            crate::axes::draw(ui,attitude,&view,body,p);
        }
        ui.painter().rect_filled(feed,0.0,p.telemetry.ui());
        let mut raw = ui.new_child(egui::UiBuilder::new().max_rect(feed.shrink(8.0))
            .layout(egui::Layout::top_down(egui::Align::Min)));
        raw.set_clip_rect(feed);
        if let Some(f) = flight.as_deref() {
            egui::ScrollArea::both().auto_shrink([false,false]).show(&mut raw,|ui|telemetry_panel(ui,f));
        } else { raw.heading("Raw telemetry"); raw.label("No flight loaded"); }
    });

    if let Ok(win)=windows.single() {
        let dpi=ctx.pixels_per_point();
        let w=win.physical_width(); let h=win.physical_height();
        for mut cam in &mut camera {
            let rect = panes[1];
            let x=(rect.min.x*dpi).round().max(0.0) as u32;
            let y=(rect.min.y*dpi).round().max(0.0) as u32;
            let right=((rect.max.x*dpi).round().max(0.0) as u32).min(w);
            let bottom=((rect.max.y*dpi).round().max(0.0) as u32).min(h);
            cam.is_active = right>x && bottom>y;
            if cam.is_active {
                cam.viewport=Some(Viewport {physical_position:UVec2::new(x,y),
                    physical_size:UVec2::new(right-x,bottom-y),..default()});
            }
        }
    }

    match action {
        source @ (Action::Open | Action::Recent(_) | Action::Reload)=>{
            let reload = matches!(&source,Action::Reload);
            let path = match source {
                Action::Recent(path) => Some(path),
                Action::Reload => flight.as_deref().map(|f|f.path.clone()),
                _ => rfd::FileDialog::new().add_filter("Aether telemetry",&["bin"]).pick_file(),
            };
            if let Some(path)=path {
                match Flight::open(path){
                    Ok(mut f)=>{
                        if let Some(old) = flight.as_deref() {
                            f.bench = old.bench;
                            f.stationary_start = old.stationary_start;
                            if reload {
                                f.inverse = old.inverse;
                                f.estimate = old.estimate;
                                f.ignore_altitude = old.ignore_altitude;
                                f.gravity_sign = old.gravity_sign;
                                f.seconds_per_tick = old.seconds_per_tick;
                                f.speed = old.speed;
                            }
                            f.rebuild();
                            if reload {
                                f.jump(old.playhead);
                                f.manual_frame=old.manual_frame.filter(|&i| i<f.records.len() &&
                                    f.times[i]==old.times[i]);
                            }
                        }
                        view.status=format!("Loaded {} records. {}",f.records.len(),f.path.display());
                        commands.insert_resource(f);
                    }
                    Err(e)=>view.status=format!("Open failed: {e}"),
                }
            }
        }
        Action::Close=>{commands.remove_resource::<Flight>();view.status="Flight closed.".into();}
        Action::Import=>{
            if let Some(f)=flight.as_deref_mut(){f.playing=false;}
            if let Some(path)=rfd::FileDialog::new().add_filter("Wavefront OBJ",&["obj"]).pick_file() {
                match model::load_obj(&path){
                    Ok(mesh)=>{{
                        view.bean=false;
                        let asset=meshes.add(mesh);for mut handle in &mut aircraft {handle.0=asset.clone();}
                        view.model_name=path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        view.model_yaw=0.0;view.status=format!("Imported {}",path.display());
                    }}
                    Err(e)=>view.status=format!("OBJ import failed: {e}"),
                }
            }
        }
        Action::Bean=>{{view.bean=true;let asset=meshes.add(model::bean(&theme.current));for mut handle in &mut aircraft {handle.0=asset.clone();}view.model_name="Bean".into();view.model_yaw=0.0;}}
        Action::Quit=>{crate::request_exit("File > Exit", &mut exit);}
        Action::None=>{}
    }
}

fn controls(ui:&mut egui::Ui,f:&mut Flight,p:&crate::colours::Palette) {
    ui.horizontal_wrapped(|ui| {
        if ui.button("|<").on_hover_text("Restart").clicked(){f.jump(0.0);}
        if ui.button("<").on_hover_text("Previous record").clicked(){f.step(-1);}
        if ui.button(if f.playing {"Pause"} else {"Play"}).clicked(){f.toggle();}
        if ui.button(">").on_hover_text("Next record").clicked(){f.step(1);}
        if ui.button(">|").on_hover_text("End").clicked(){f.jump(f.duration());}
        ui.separator();
        egui::ComboBox::from_id_salt("speed").selected_text(format!("{}x",f.speed)).show_ui(ui,|ui|{
            for s in [0.25,0.5,1.0,2.0,4.0,8.0]{ui.selectable_value(&mut f.speed,s,format!("{s}x"));}
        });
        ui.label(format!("{:.3} / {:.3} s",f.playhead,f.duration()));
        if let Some(i)=f.index(){ui.label(format!("Record {} / {}",i+1,f.records.len()));}
    });
    let duration=f.duration();
    let mut t=f.playhead;
    ui.spacing_mut().slider_width=(ui.available_width()-14.0).max(1.0);
    p.slider(ui.visuals_mut());
    let response=ui.add_enabled(duration>0.0,egui::Slider::new(&mut t,0.0..=duration.max(0.000001)).show_value(false));
    if response.changed() || response.dragged(){f.playing=false;f.seek(t);}
}

fn telemetry_panel(ui:&mut egui::Ui,f:&Flight) {
    let Some(i)=f.index() else { ui.label("Empty flight log"); return; };
    let r=&f.records[i];
    ui.strong("Raw telemetry");
    ui.monospace(format!("Elapsed   {:.6} s",f.times[i]));
    egui::Grid::new("primary_readings").striped(true).show(ui,|ui| {
        for h in ["Axis","Angle (°)","Rate (°/s)"] { ui.small(h); }
        ui.end_row();
        for (name,angle,rate) in [("Pitch",r.pitch,r.pr),("Yaw",r.yaw,r.yr),("Roll",r.roll,r.rr)] {
            ui.label(name);
            ui.monospace(format!("{angle:.4}"));
            ui.monospace(format!("{rate:.4}"));
            ui.end_row();
        }
    });
    if i < f.calibration_count { ui.small("Calibration • timestamp unavailable"); }
    else if playback::orientation(r,f.inverse).is_none() { ui.small("Invalid orientation"); }
    ui.separator();
    ui.monospace(format!("Timestamp   {}",r.timestamp));
    ui.small(format!("Header start {}  /  v{}", f.header.start_time, f.header.version));
    ui.small(format!("{} calibration rows  /  {} repeats",f.calibration_count,f.duplicates));
    if f.estimate && i>=f.calibration_count {
        let p=f.positions[i];
        ui.separator();
        ui.strong(if f.resting.is_empty() { "Estimated position" } else { "Bench estimate • disable Bench mode for flight" });
        ui.monospace(format!("X {:.2}  Y {:.2}  Z {:.2} m",p.x,p.y,p.z));
        ui.monospace(format!("Estimated speed {:.2} m/s",f.velocities[i].length()));
        ui.small(format!("{} • {}",f.height_source(),f.drift_mode()));
        if f.resting.get(i).copied().unwrap_or(false) {
            ui.small("Assumed stationary • IMU velocity held at zero");
        }
        if f.stationary_start {
            match f.bias {
                Some((start,_)) if i < start => { ui.small("Holding origin during stationary start"); }
                Some((_,b)) => { ui.small(format!("Start correction [{:.3}, {:.3}, {:.3}] m/s²", b.x,b.y,b.z)); }
                None => { ui.small("Start check failed. Using uncorrected IMU."); }
            }
        }
    }
    ui.separator();
    ui.strong("Sensors");
    egui::Grid::new("sensor_values").striped(true).show(ui,|ui|{
        for (label,value) in [
            ("ax",r.ax),("ay",r.ay),("az",r.az),
            ("gx",r.gx),("gy",r.gy),("gz",r.gz),
            ("mx",r.mx),("my",r.my),("mz",r.mz),
            ("q0",r.q0),("q1",r.q1),("q2",r.q2),("q3",r.q3),
            ("Pressure (raw)",r.pressure),("Altitude diff (raw)",r.alt_diff)]{
            ui.label(label);ui.monospace(format!("{value:.6}"));ui.end_row();
        }
    });
    ui.separator();
    crate::diagnostics::panel(ui,f);
}
