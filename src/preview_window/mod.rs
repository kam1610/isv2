mod imp;

use glib::Object;
use glib::WeakRef;
use glib::closure_local;
use glib::subclass::types::ObjectSubclassIsExt;
use glib_sys;
use glib::clone;
use gtk::Align;
use gtk::Box;
use gtk::Button;
use gtk::Orientation;
use gtk::Label;
use gtk::Accessible;
use gtk::AlertDialog;
use gtk::Buildable;
use gtk::ConstraintTarget;
use gtk::EventControllerMotion;
use gtk::GestureClick;
use gtk::SingleSelection;
use gtk::TreeListRow;
use gtk::Window;
use gtk::cairo::Antialias;
//use gtk::cairo::Context;
use gtk::cairo::FontOptions;
use gtk::cairo::Format;
use gtk::cairo::ImageSurface;
use gtk::gdk_pixbuf::InterpType;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::glib;
use gtk::pango::FontDescription;
use gtk::pango::Layout;
use gtk::pango::Style;
use gtk::prelude::*;

use std::cell::Cell;
use std::fs::OpenOptions;
use std::fs::File;
use std::path::PathBuf;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::SystemTime;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::collections::HashMap;
use anyhow::Context;
use anyhow::Result;
use std::time::Duration;


use crate::drawing_util::util::CursorState;
use crate::drawing_util::util;
use crate::isv2_parameter::Isv2Parameter;
use crate::scenario_node::Item;
use crate::scenario_node::LabelType;
use crate::scenario_node::ScenarioNode;
use crate::scenario_node_object::ScenarioNodeObject;
use crate::status_bar::StatusBar;

glib::wrapper! {
    pub struct PreviewWindow(ObjectSubclass<imp::PreviewWindow>)
        @extends gtk::DrawingArea, gtk::Widget,
        @implements Accessible, Buildable, ConstraintTarget;
}

// PreviewWindow ///////////////////////////////////////////
impl PreviewWindow {
    pub fn set_mediator(&self, m: WeakRef<Object>){ *self.imp().mediator.borrow_mut() = m; }
    pub fn set_parameter(&self, p: WeakRef<Isv2Parameter>){ *self.imp().parameter.borrow_mut() = p; }
    pub fn set_status_bar(&self, sb: Option<Rc<StatusBar>>){ *self.imp().status_bar.borrow_mut() = sb; }
    // draw_func_for_scene /////////////////////////////////
    fn draw_func_for_scene(sn         : &Rc<ScenarioNode>,
                           pbuf       : &Option<Pixbuf>,
                           scale_pbuf : &Option<Pixbuf>,
                           target_w   : i32,
                           target_h   : i32,
                           cr         : &cairo::Context,
                           param      : Option<Isv2Parameter>
    ){
        if let Some(s) = ScenarioNode::get_belong_scene(sn){
            // resolve label
            let label_sno = {
                if let Some(s_resolved) = ScenarioNode::search_def_label(s.clone()) { s_resolved }
                else { s }}; // resolve ref label

            // fill background
            let c: Vec<_> =
                label_sno.get_scene_bgcol().unwrap().iter().map(|c|{ (*c as f64) / 255.0 }).collect();
            cr.set_source_rgb( c[0], c[1], c[2] );
            cr.rectangle(0.0, 0.0, target_w as f64, target_h as f64);
            if cr.fill().is_err(){
                println!("fill background on PreviewWindow failed");
                return; }

            // draw image
            if !label_sno.get_scene_bg_en().unwrap() { return; }
            if let Some(param) = param {
                if !param.property::<bool>("bgimg_en") { return; } }
            if let (Some(pbuf), Some(scale_crop_pixbuf)) = (pbuf, scale_pbuf) {
                let (_, _, mut crop_w, mut crop_h, crop_en) = label_sno.get_scene_crop_pos_dim().unwrap();
                if !crop_en {
                    crop_w = pbuf.width();
                    crop_h = pbuf.height();
                }
                let (_, crop_target_w, crop_target_h, crop_target_ofst_x, crop_target_ofst_y) =
                    util::get_scale_offset(crop_w, crop_h, target_w, target_h);
                cr.set_source_pixbuf(scale_crop_pixbuf,
                                     crop_target_ofst_x as f64, crop_target_ofst_y as f64);
                cr.rectangle(crop_target_ofst_x as f64, crop_target_ofst_y as f64,
                             crop_target_w      as f64, crop_target_h      as f64);
                if cr.fill().is_err(){
                    println!("draw image on PreviewWindow failed!");
                }
            }
        } else {
            println!("belong scene is not found for {:?}!", sn);
        }

    }
    // new /////////////////////////////////////////////////
    pub fn new() -> Self {
        let obj: PreviewWindow = Object::builder().build();
        obj.set_hexpand(true);
        obj.set_vexpand(true);
        // obj.set_content_height(1);
        // obj.set_content_width(1);

        // Gesture /////////////////////////////////////////
        let gesture_ctrl = GestureClick::new();
        gesture_ctrl.connect_begin(|gesture, _|{
            let pwin = gesture.widget().downcast::<PreviewWindow>().expect("preview window");
            if pwin.imp().area_state.get() != CursorState::None {
                let rect = pwin.imp().target_sn.borrow().as_ref()
                    .and_then(|node| node.get_mat_pos_dim());
                let (Some(rect), Some((px, py))) = (rect, gesture.point(None)) else {
                    return;
                };
                let scale = 1.0 / pwin.imp().tgt_to_pwin_scale.get();
                pwin.imp().begin_point.set(((px * scale) as i32, (py * scale) as i32));
                pwin.imp().mat_orig_rect.set(Some(rect));
                pwin.set_transforming(true);
            }
        });
        gesture_ctrl.connect_update(|gesture, _|{
            let pwin = gesture.widget().downcast::<PreviewWindow>().expect("preview window");
            let scale = 1.0 / pwin.imp().tgt_to_pwin_scale.get();
            let Some((px, py)) = gesture.point(None) else { return; };
            let (px,py) = ((px * scale), (py * scale));
            let px = px as i32;
            let py = py as i32;

            if pwin.get_transforming() {
                let sn = pwin.imp().target_sn.borrow().as_ref().unwrap().clone();
                if let Some((x, y, w, h)) = sn.get_mat_pos_dim(){
                    let (begin_x, begin_y) = pwin.imp().begin_point.get();
                    let (mat_orig_x, mat_orig_y, _, _) = pwin.imp().mat_orig_rect.get().unwrap();
                    let (new_x, new_y, new_w, new_h) =
                        util::gesture_update_rect(x, y, w, h,
                                                  begin_x, begin_y,
                                                  mat_orig_x, mat_orig_y,
                                                  px, py,
                                                  0, 9999, 0, 9999, // TODO: area limit info: temporary value!
                                                  pwin.imp().area_state.get());
                    sn.set_mat_pos_dim(new_x, new_y, new_w, new_h);
                    pwin.queue_draw();
                }
            }
        });
        gesture_ctrl.connect_end(|gesture, _| {
            let preview = gesture.widget().downcast::<PreviewWindow>().expect("preview window");
            preview.finish_transform(false);
        });
        gesture_ctrl.connect_cancel(|gesture, _| {
            let preview = gesture.widget().downcast::<PreviewWindow>().expect("preview window");
            preview.finish_transform(true);
        });
        obj.add_controller(gesture_ctrl);

        // motion controller ///////////////////////////////
        let motion_ctrl = EventControllerMotion::new();
        motion_ctrl.connect_motion(|a,x,y|{
            let pwin = a.widget().downcast::<PreviewWindow>().expect("preview window");
            pwin.detect_edge_of_area(x as i32, y as i32);
        });
        obj.add_controller(motion_ctrl);

        // resize //////////////////////////////////////////
        obj.connect_resize(|pwin, _w, _h|{
            if let Some(ref sno) = &*pwin.imp().sno.borrow() {

                let scene_node =
                    if let Some(s) = ScenarioNode::get_belong_scene(&sno.get_node()){ s }
                else { println!("(resize) the scene to which this node belongs was not found!"); return; };
                let scene_node = {
                    if let Some(s) = ScenarioNode::search_def_label(scene_node.clone()) { s }
                    else { scene_node }}; // resolve ref label

                pwin.prepare_scale_crop_buf(scene_node);
            }
        });

        // draw func ///////////////////////////////////////
        obj.set_draw_func(move |pwin, cr, _w, _h|{
            let pwin = pwin.clone().downcast::<PreviewWindow>().expect("preview window");

            let param = pwin.imp().parameter.borrow().upgrade().unwrap();
            let target_w = param.property::<i32>("target_width");
            let target_h = param.property::<i32>("target_height");

            // scale from target to pwin
            let (tgt_to_pwin_scale, _, _, _, _) =
               util::get_scale_offset(target_w, target_h, pwin.width(), pwin.height());
            cr.scale(tgt_to_pwin_scale, tgt_to_pwin_scale);
            pwin.imp().tgt_to_pwin_scale.set(tgt_to_pwin_scale);

            let pixbuf = pwin.get_buf();

            if let Some(sn) = pwin.imp().sno.borrow().as_ref() {
                Self::draw_func_for_scene(&sn.get_node(),
                                          &pixbuf,
                                          &*pwin.imp().scale_crop_buf.borrow(),
                                          target_w,
                                          target_h,
                                          cr,
                                          Some(param.clone())
                );
            }
            pwin.draw_mats(cr, _w, _h);
            if cr.fill().is_err(){
                println!("fill in draw_func on PreviewWindow failed!"); return; }
        });

        // signal handler(sno-selected) ////////////////////
        obj.connect_closure(
            "sno-selected",
            false,
            closure_local!(|w: Self, s: SingleSelection| {
                if let Some(row) = s.selected_item() {
                    let tree_list_row = row.downcast::<TreeListRow>().expect("expect row");
                    let sno= tree_list_row.item().unwrap().downcast::<ScenarioNodeObject>().expect("sno");
                    w.set_sno(sno);
                } else {
                    w.unset_sno();
                }
                w.queue_draw();
            }),
        );
        // signal handler(mat-attribute-changed) ///////////
        obj.connect_closure(
            "mat-attribute-changed",
            false,
            closure_local!(|w: Self, sno: ScenarioNodeObject| {
                w.update_mat(sno);
                w.queue_draw();
            }),
        );
        // signal handler(scene-attribute-changed) /////////
        obj.connect_closure(
            "scene-attribute-changed",
            false,
            closure_local!(|w: Self, sno: ScenarioNodeObject| {
                w.update_pixbuf(sno.clone(), true); // force update
                w.queue_draw();
            }),
        );
        // signal handler(unset-sno) ///////////////////////
        obj.connect_closure(
            "unset-sno",
            false,
            closure_local!(|w: Self, _sno: ScenarioNodeObject| {
                w.unset_sno();
                w.queue_draw();
            }),
        );

        obj
    }
    pub(crate) fn set_history(&self, history: &Rc<crate::operation_history::OperationHistory>) {
        *self.imp().history.borrow_mut() = Rc::downgrade(history);
    }

    fn finish_transform(&self, cancelled: bool) {
        if !self.get_transforming() {
            return;
        }
        self.set_transforming(false);
        self.imp().area_state.set(CursorState::None);
        self.set_cursor_from_name(None);
        let target = self.imp().target_sn.borrow_mut().take();
        let original = self.imp().mat_orig_rect.take();
        let (Some(node), Some(before)) = (target, original) else { return; };
        let Some(after) = node.get_mat_pos_dim() else { return; };
        if before == after {
            return;
        }

        if cancelled {
            let (x, y, w, h) = before;
            node.set_mat_pos_dim(x, y, w, h);
        } else if let Some(history) = self.imp().history.borrow().upgrade() {
            history.push_pos_dim(node.clone(), before, after);
        }

        self.queue_draw();
        if let Some(mediator) = self.imp().mediator.borrow().upgrade() {
            let sno = ScenarioNodeObject::new_from(node);
            mediator.emit_by_name::<()>("sno-move-resize", &[&sno]);
        }
    }

    pub fn get_buf(&self) -> Option<Pixbuf>{
        if let Some(ref p) = &*self.imp().buf.borrow() {
            Some( p.clone() )
        } else {
            None
        }
    }
    pub fn set_buf_from_path(&self, path: &std::path::Path) {
        println!("(PreviewWindow) loading new pixbuf file: {}", path.display());
        self.imp().scale_crop_buf.borrow_mut().take();
        *self.imp().buf.borrow_mut() = Pixbuf::from_file(path).ok();
    }
    // prepare_scale_crop_buf //////////////////////////////
    fn prepare_scale_crop_buf_sub(param: &Isv2Parameter,
                                  scene: &Rc<ScenarioNode>,
                                  pbuf : &Pixbuf) -> Option<Pixbuf>{
        let target_w = param.property::<i32>("target_width");
        let target_h = param.property::<i32>("target_height");

        let (mut crop_x, mut crop_y, mut crop_w, mut crop_h, crop_en)
            = scene.get_scene_crop_pos_dim().unwrap();
        if !crop_en {
            crop_x = 0; crop_y = 0;
            crop_w = pbuf.width();
            crop_h = pbuf.height();
        }
        if crop_x < 0 || crop_y < 0 || crop_w <= 0 || crop_h <= 0
            || crop_x > pbuf.width() - crop_w || crop_y > pbuf.height() - crop_h
        {
            return None;
        }
        let crop_pbuf = {
            if let Some (p) = Pixbuf::new( pbuf.colorspace(),
                                           true,
                                           pbuf.bits_per_sample(),
                                           crop_w,
                                           crop_h ) { p }
            else { return None; } };
        pbuf.copy_area( crop_x, crop_y, crop_w, crop_h, &crop_pbuf, 0, 0 );
        let (_, crop_target_w, crop_target_h, _, _) =
            util::get_scale_offset(crop_w, crop_h, target_w, target_h);
        if crop_target_w <= 0 || crop_target_h <= 0 {
            return None;
        }
        let crop_pbuf = crop_pbuf.scale_simple(crop_target_w, crop_target_h, InterpType::Bilinear)?;

        crop_pbuf.copy()
    }
    pub fn prepare_scale_crop_buf(&self, scene: Rc<ScenarioNode>){
        let pbuf = {
            if let Some(ref p) = *self.imp().buf.borrow() { p.clone() }
            else { return; }};
        *self.imp().scale_crop_buf.borrow_mut() = Self::prepare_scale_crop_buf_sub(
            &(self.imp().parameter.borrow().upgrade().unwrap()),
            &scene,
            &pbuf
        );
        //println!("(prepare_scale_crop_buf) scaled buffer is prepared");
    }
    pub fn set_transforming(&self, t: bool) { self.imp().is_area_transforming.set(t); }
    pub fn get_transforming(&self) -> bool { self.imp().is_area_transforming.get() }
    // confirm_exists_dir
    async fn confirm_exists_dir(root       : impl IsA<Window>,
                                overwrite  : Rc<Cell<bool>>,
                                path_buf   : PathBuf
    ) {
        let dialog = AlertDialog::builder().modal(true).build();
        dialog.set_buttons(&["Overwrite", "Cancel exporting"]);
        dialog.set_message(
            &format!("\"{}\" already exists. If a exporting file exists in the directory, it will be overwritten.",
                     path_buf.to_str().unwrap()));
        dialog.set_default_button(0);
        dialog.set_cancel_button(1);
        let result = dialog.choose_future(Some(&root)).await;
        if let Ok(result) = result {
            if result == 0 {
                overwrite.set(true); }
            else {
                overwrite.set(false); }
        }
    }
    // export_images ///////////////////////////////////////
    pub fn export_images(&self,
                         n     : &Rc<ScenarioNode>,
                         param : &Isv2Parameter,
                         root  : &impl IsA<Window>){

        let status_bar = (&*self.imp().status_bar.borrow()).clone().unwrap();

        let target_w = param.property::<i32>("target_width");
        let target_h = param.property::<i32>("target_height");

        // find root
        let mut p = n.clone();
        loop{
            let pp = p.parent.borrow().upgrade();
            if pp.is_none() {
                break; }
            p = pp.unwrap();
        }
        // traverse
        let mut img_seq    = 0;
        let mut pbuf       = None::<Pixbuf>;
        let mut scale_pbuf = None::<Pixbuf>;
        let mut vec        = vec![p.clone()]; // for ScenarioNdoe traversal
        let mut area: Vec<(Rc<ScenarioNode>, Option<Rc<ScenarioNode>>)> = Vec::new();

        // check export dir
        let mut path_buf = param.property::<PathBuf>("project_dir");
        path_buf.push( param.property::<String>("export_dir") );
        // file exists -> show message and abort
        if path_buf.exists() && path_buf.is_file() {
            let dialog = AlertDialog::builder().modal(true).build();
            dialog.set_buttons(&["Cancel exporting"]);
            dialog.set_message(
                &format!("\"{}\" is already exists as file. Please move or remove the file.",
                         path_buf.to_str().unwrap()));
            dialog.show(Some(root));
            println!("(export_images) abort: target dir already exists as file");
            return;
        }
        // dir exists -> show confirm message
        if path_buf.exists() && path_buf.is_dir() {
            let overwrite: Rc<Cell<bool>> = Rc::new(Cell::new(false));
            gtk::glib::MainContext::default().block_on(
                Self::confirm_exists_dir(root.clone(), overwrite.clone(), path_buf.clone()) );
            if !(overwrite.get()) {
                println!("(export_images) abort: target dir already exists");
                return;
            }
        }
        if !path_buf.exists(){
            let mut path_buf = param.property::<PathBuf>("project_dir");
            path_buf.push( param.property::<String>("export_dir") );
            std::fs::create_dir(path_buf).expect("create_dir in export_images");
        }

        // count page/pmat
        let mut total_num = 0;
        loop{
            if let Some(sn) = ScenarioNode::traverse(&mut vec){
                match &*sn.value.borrow() {
                    Item::Page(_) | Item::Pmat(_) => { total_num+= 1; },
                    _ => ()
                }
            } else {
                break;
            }
        }

        let export_cansel_flag_ctrl :Arc<Mutex<bool>> = Arc::new(Mutex::from(false));
        let export_cansel_flag_ref = Arc::clone(&export_cansel_flag_ctrl);

        // sender   : exporing loop,
        // receiver : progress window
        let (sender, receiver) = async_channel::bounded(1);

        // sender : exporing loop //////////////////////////
        let prev_win = self.clone();
        glib::spawn_future_local(glib::clone!(@strong sender,
                                              @strong param,
                                              @strong p,
                                              @strong prev_win,
                                              @strong status_bar => async move {

            gtk::glib::timeout_future_seconds(1).await; // wait for progress window

            let mut vec = vec![p];
            loop{
                if *export_cansel_flag_ref.lock().unwrap() {
                    println!("export is canceled");
                    break; }

                if let Some(sn) = ScenarioNode::traverse(&mut vec){
                    match &*sn.value.borrow() {
                        Item::Scene(_) => { // prepare scaled image
                            let sn_ref = {
                                if let Some(s) = ScenarioNode::search_def_label(sn.clone()) { s }
                                else { sn.clone() }};
                            let bgimg = {
                                if let Some(b) = sn_ref.get_scene_bgimg() { b }
                                else { println!("the node is not scene"); PathBuf::new() } };
                            let mut img_path = param.property::<PathBuf>("project_dir");
                            img_path.push( bgimg );
                            if let Ok(p) = Pixbuf::from_file( img_path ) {
                                pbuf = Some(p); }
                            else {
                                pbuf = None; }
                            if pbuf.is_some(){
                                scale_pbuf = Self::prepare_scale_crop_buf_sub(&param,
                                                                              &sn_ref,
                                                                              &pbuf.clone().unwrap()) };
                        },
                        Item::Page(_) | Item::Pmat(_) => {
                            area.clear();

                            let scene_node =
                                if let Some(p) = ScenarioNode::get_belong_scene(&sn) { p } // detects scene
                            else { println!("the scene to which new node belongs was not found!"); return; };
                            Self::collect_mats_in_scene(&scene_node, &mut area);

                            Self::collect_mats(&sn, &mut area);
                            // 0. prepare surface
                            let surface = {
                                if let Ok(sf) = ImageSurface::create(Format::ARgb32, target_w, target_h) { sf }
                                else { println!("(export_images) creating surface failed"); return; } };
                            let cr = {
                                if let Ok(ctx) = cairo::Context::new(&surface) { ctx }
                                else { println!("(export_images) creating context failed"); return; } };
                            // 1. draw scene
                            Self::draw_func_for_scene(&sn, &pbuf.clone(), &scale_pbuf, target_w, target_h, &cr, None);
                            // 2. draw mats
                            //prev_win.draw_mats_sub(&area, &prev_win.pango_context(), &cr, 0/* w */, 0/* h */);
                            prev_win.draw_mats_sub(&area, &prev_win.pango_context(), &cr, 0/* w */, 0/* h */);

                            // TODO:ディレクトリがなければ作成する
                            let mut path_buf = param.property::<PathBuf>("project_dir");
                            path_buf.push( param.property::<String>("export_dir") );
                            path_buf.push( format!("{:04}.png", img_seq) );

                            let mut out_file  = {
                                if let Ok(f) = OpenOptions::new()
                                    .read(false)
                                    .write(true)
                                    .create(true)
                                    .open(&path_buf) { f }
                                else { println!("(export_images) can not open: {}",
                                                path_buf.to_str().unwrap()); return; } };

                            surface.write_to_png(&mut out_file).expect("write_to_png in export_images");

                            status_bar.set_status(&format!("{}/{}:{}", img_seq+1, total_num, path_buf.to_str().unwrap()));

                            sender.send(false).await.expect("The channel needs to be open.");
                            gtk::glib::timeout_future(Duration::from_millis(50)).await; // for async debug

                            img_seq+= 1;
                        },
                        _ => (),
                    }
                } else {
                    break;
                }
            };
            sender.send(true).await.expect("The channel needs to be open.");
        }));

        // receiver : progress window //////////////////////
        glib::spawn_future_local(async move {
            let mut count = 1;
            let prog_win = Window::builder().title( String::from("export images") ).modal(true).build();
            let vbox     = Box::builder().orientation(Orientation::Vertical).build();
            let label    = Label::builder().label(&format!("{}/{}", count, total_num)).halign(Align::Start).build();
            let cancel_button = Button::with_label("cancel");

            cancel_button.connect_clicked(clone!(@strong prog_win => move|_b|{
                *export_cansel_flag_ctrl.lock().unwrap() = true;
            }));

            vbox.append(&label);
            vbox.append(&cancel_button);
            prog_win.set_child(Some(&vbox));
            prog_win.present();

            loop{
                let result = receiver.recv().await;
                println!("result => {:?}, count = {}", result, count);
                label.set_label(&format!("{}/{} was written", count, total_num));
                count += 1;
                if result.is_err(){
                    break;
                }
            }
            prog_win.close();
        });

    }
    // detect_edge_of_area /////////////////////////////////
    pub fn detect_edge_of_area(&self, px: i32, py: i32) {

        let scale = self.imp().tgt_to_pwin_scale.get();
        let px = ((px as f64) * (1.0 / scale)) as i32;
        let py = ((py as f64) * (1.0 / scale)) as i32;

        for area_item in &*self.imp().area.borrow() {

            if self.imp().is_area_transforming.get() {
                return; }

            let (sn_source, sn_ref) = area_item;
            let mut sn = if let Some(ref_target) = sn_ref { ref_target } else { sn_source };
            if sn_source.get_label_type() == Some(LabelType::RefNoRect){ sn = sn_source; }

            if let Some((ax, ay, aw, ah)) = sn.get_mat_pos_dim(){
                let (result, cursor, ope) = util::detect_edge(px, py, ax, ay, aw, ah, scale);
                if result {
                    *self.imp().target_sn.borrow_mut() = Some(sn.clone());
                } else {
                    *self.imp().target_sn.borrow_mut() = None;
                    continue;
                }
                self.imp().area_state.set(cursor);
                self.set_cursor_from_name( Some(&ope.as_ref().unwrap().clone()) );
                return;
            }
        }
        // other
        self.imp().area_state.set(CursorState::None);
        self.set_cursor_from_name( None );
    }
    // draw_bg_mat_img /////////////////////////////////////
    fn draw_bg_mat_img(param       : &Isv2Parameter,
                       sn          : &ScenarioNode,
                       img_mat_buf : &mut HashMap<u64, Pixbuf>,
                       cr          : &cairo::Context,
                       x: f64, y: f64, w: f64, h: f64
    ) -> Result<()>{
        // todo: use anyhow

        let mut prj_path = param.property::<PathBuf>("project_dir");
        if let Some(bgimg_path) = sn.get_mat_bgimg(){
            prj_path.push(&bgimg_path); }

        if !prj_path.is_file(){ anyhow::bail!("prj_path is not file"); }

        let bg_file = File::open(prj_path.clone())
            .with_context(||format!("opening {prj_path:?} failed"))?;
        let m_data = bg_file.metadata()
            .with_context(||format!("obtaining metadata of {prj_path:?} failed"))?;
        let mod_time = m_data.modified()
            .with_context(||format!("getting mod_tile of {prj_path:?} failed"))?;
        let epoch = mod_time.duration_since(SystemTime::UNIX_EPOCH)
            .with_context(||format!("getting epoch of {prj_path:?} failed"))?;

        // generate hash of file name with timestamp
        let mut hasher = DefaultHasher::new();
        prj_path.hash(&mut hasher);
        hasher.write(&epoch.as_secs().to_ne_bytes());
        hasher.write(&epoch.as_nanos().to_ne_bytes());
        let hash_u64 = hasher.finish();

        let bg_buf_sub;
        let bg_pbuf = if let Some(b) = img_mat_buf.get(&hash_u64){ b } else {
            let ref pbuf = Pixbuf::from_file( prj_path.clone() )
                .with_context(||format!("creating pixbuf of {prj_path:?} failed"))?;
            img_mat_buf.insert(hash_u64, pbuf.clone());
            bg_buf_sub = pbuf.clone();
            &bg_buf_sub
        };
        // TODO: resize cache mount of img_mat_buf when it becomes too large

        let scale_pbuf = {
            if let Some(p) = bg_pbuf.scale_simple(w as i32, h as i32,
                                                  InterpType::Bilinear) { p }
            else { println!("scale_simple failed in {}:{}", file!(), line!()); anyhow::bail!(""); }
        };
        cr.set_source_pixbuf(&scale_pbuf, x, y);
        cr.rectangle(x, y, w, h);
        if cr.fill().is_err(){
            println!("draw image on PreviewWindow failed!"); }

        Ok(())
    }
    // draw_mats ///////////////////////////////////////////
    fn draw_mats_sub(&self,
                     area: &Vec<(Rc<ScenarioNode>, Option<Rc<ScenarioNode>>)>,
                     pc  : &gtk::pango::Context,
                     cr  : &cairo::Context,
                     _w: i32, _h: i32){
        let mut area = area.clone();
        area.reverse();

        for ref area_item in area {
            let (sn_source, sn_ref) = area_item;
            let sn = if let Some(ref_target) = sn_ref { ref_target } else { sn_source };

            // mat /////////////////////////////////////////
            let (mut x, mut y, w, h) = {
                if sn_source.get_label_type() == Some(LabelType::RefNoRect) {
                    if let Some( tuple )  = sn_source.get_mat_pos_dim_f64() { tuple } else { return; }
                } else {
                    if let Some( tuple )  = sn.get_mat_pos_dim_f64() { tuple } else { return; }
                }
            };
            let (pad_x, pad_y) = {
                if let Some( tuple )  = sn.get_mat_text_pos_f64() { tuple } else { return; }
            };
            let (r, g, b, a) =
                if let Some( tuple )  = sn.get_mat_rgba_tuple_f64() { tuple } else { return; };

            if sn.get_mat_bg_en().unwrap() { // image mat
                if let Err(e) = Self::draw_bg_mat_img( &self.imp().parameter.borrow().upgrade().unwrap(),
                                                        &sn,
                                                        &mut self.imp().img_mat_buf.borrow_mut(),
                                                        cr,
                                                        x, y, w, h) {
                    println!("{:?}", e);
                }
            } else { // draw rectangle
                cr.set_line_width(2.0); // TODO parameterize
                cr.set_source_rgba( r, g, b, a );

                let round = sn.get_mat_r().unwrap();
                if round <= 0 {
                    cr.rectangle(x, y, w, h);
                } else {
                    let round = round as f64;
                    let m_pi = glib_sys::G_PI;
                    cr.move_to(x-round,   y);
                    cr.arc    (x,     y,        round,  1.0*m_pi,  1.5*m_pi);
                    cr.line_to(x+w,   y-round);
                    cr.arc    (x+w,   y,        round,  1.5*m_pi,  2.0*m_pi);
                    cr.line_to(x+w+round, y+h+r);
                    cr.arc    (x+w,   y+h,      round,  0.0*m_pi,  0.5*m_pi);
                    cr.line_to(x,     y+h+round);
                    cr.arc    (x,     y+h,      round,  0.5*m_pi,  1.0*m_pi);
                    cr.close_path();
                }
                if cr.fill().is_err() {
                    println!("fill draw_mats_sub failed!");
                    return; }
            }
            // text ////////////////////////////////////////
            let layout = Layout::new(pc);

            if sn.get_mat_vertical().unwrap() {
                layout.set_width ((h as i32) * pango::SCALE);     // swap when
                layout.set_height((w as i32) * 3 * pango::SCALE); // vertical writing
            } else {
                layout.set_width ((w as i32) * pango::SCALE);
                layout.set_height((h as i32) * 3 * pango::SCALE);
            }
            // note: Expand the height (width in vertical writing)
            // to avoid unintentional omission of display.
            // This is useful when line-spacing is set to 1 or less.
            // The expanded width (x3) is provisional.
            layout.set_markup(&sn_source.get_mat_text().unwrap());

            // line spacing
            layout.set_line_spacing(sn.get_mat_line_spacing().unwrap());

            cr.set_source_rgba( r, g, b, a );
            let mut fopt = FontOptions::new().expect("fopt");
            fopt.set_antialias(Antialias::Good);
            pangocairo::context_set_font_options(pc, Some(&fopt));

            let mut font_desc= FontDescription::new();
            font_desc.set_family( &sn.get_mat_font_family().unwrap() );
            font_desc.set_style( Style::Normal );
            font_desc.set_size( sn.get_mat_font_size().unwrap() * pango::SCALE);
            if sn.get_mat_vertical().unwrap() {
                font_desc.set_gravity(gtk::pango::Gravity::East); }

            let w1 = util::StrumWeight::from_str( &(sn.get_mat_font_weight().unwrap()) ).expect("weight expression");
            font_desc.set_weight(w1.0);

            layout.set_font_description(Some(&font_desc));

            // text mat
            if sn.get_mat_vertical().unwrap() {
                x = x + w - pad_x;
            }
            else {
                x = x + pad_x;
            }
            y = y + pad_y;

            cr.set_line_join(cairo::LineJoin::Round);

            cr.save().expect("save context before stroke text decoration");
            cr.move_to(x, y);
            if sn.get_mat_vertical().unwrap() {
                cr.rotate(0.5 * glib_sys::G_PI); }
            pangocairo::layout_path(cr, &layout);
            let (r, g, b, a) =
                if let Some( tuple )  = sn.get_mat_font_rgba_tuple_f64_2() { tuple } else { return; };
            cr.set_source_rgba( r, g, b, a );
            let font_outl_2 =
                if let Some( w )  = sn.get_mat_font_outl_2() { w } else { return; };
            cr.set_line_width(font_outl_2);
            cr.stroke().expect("stroke text");
            cr.restore().expect("restore context for stroke text decorateion");

            // text foreground
            cr.save().expect("save context before stroke text");
            cr.move_to(x, y);
            if sn.get_mat_vertical().unwrap() {
                cr.rotate(0.5 * glib_sys::G_PI); }
            let (r, g, b, a) =
                if let Some( tuple )  = sn.get_mat_font_rgba_tuple_f64() { tuple } else { return; };
            cr.set_source_rgba( r, g, b, a );
            pangocairo::show_layout(cr, &layout);
            cr.restore().expect("restore context for stroke text");
        }

    }
    pub fn draw_mats(&self, cr: &cairo::Context, _w: i32, _h: i32){
        self.draw_mats_sub(&*self.imp().area.borrow(),
                            &self.pango_context(),
                            cr, _w, _h);
    }
    pub(crate) fn refresh_mat_references(&self) {
        let sno = self.imp().sno.borrow().clone();
        if let Some(sno) = sno {
            self.update_mat(sno);
        }
        self.queue_draw();
    }

    pub(crate) fn reload_scene_background(&self) {
        let sno = self.imp().sno.borrow().clone();
        if let Some(sno) = sno {
            self.update_pixbuf(sno, true);
        }
        self.queue_draw();
    }

    // update_pixbuf ///////////////////////////////////////
    fn update_pixbuf(&self, sno: ScenarioNodeObject, force_update: bool) -> bool{
        let scene_node =
            if let Some(s) = ScenarioNode::get_belong_scene(&sno.get_node()){ s }
            else { println!("the scene to which this node belongs was not found!"); return false; };
        let scene_node = {
            if let Some(s) = ScenarioNode::search_def_label(scene_node.clone()) { s }
            else { scene_node }}; // resolve ref label

        if let Some(current_sno) = self.imp().sno.borrow().as_ref() {
            let current_scene_sn =
                if let Some(c) = ScenarioNode::get_belong_scene(&current_sno.get_node()){ c }
            else { println!("the scene to which this node belongs was not found!"); return false; };

            let current_scene_sn = {
                if let Some(s) = ScenarioNode::search_def_label(current_scene_sn.clone()) { s }
                else { current_scene_sn }};

            if Rc::ptr_eq( &current_scene_sn, &scene_node ) && !force_update{
                println!("the same scene is detected");
                return false;
            }
        }
        // handles bgimage /////////////////////////////////
        let mut prj_path = (&*self.imp().parameter.borrow()).upgrade().unwrap().property::<PathBuf>("project_dir");
        let bgimg = {
            if let Some(b) = scene_node.get_scene_bgimg() { b }
            else { println!("the node is not scene");
                   self.imp().buf.borrow_mut().take();
                   self.imp().scale_crop_buf.borrow_mut().take();
                   return true; } };
        prj_path.push(&bgimg);
        self.set_buf_from_path(&prj_path);
        self.prepare_scale_crop_buf(scene_node.clone());
        true
    }
    // update_mat //////////////////////////////////////////
    fn collect_mats(page_node : &Rc<ScenarioNode>,
                    area      : &mut Vec::<(Rc<ScenarioNode>, Option<Rc<ScenarioNode>>)>) {
        let mut p = page_node.clone();
        loop {
            // - it collects mat or pmat
            // - While collecting mat, pmat will not be mixed
            //    (guaranteed by tree manipulation constraints)
            let p1;
            match *p.value.borrow() {
                Item::Page(_) => {
                    p1 = p.child.borrow().clone();
                }
                Item::Mat(_) => {
                    let lbl_ref_node = ScenarioNode::search_def_label(p.clone()); // reference if it has label-ref
                    area.push( (p.clone(), lbl_ref_node) );
                    p1 = p.neighbor.borrow().clone();
                }
                Item::Pmat(_) => {
                    let lbl_ref_node = ScenarioNode::search_def_label(p.clone()); // reference if it has label-ref
                    area.push( (p.clone(), lbl_ref_node) );
                    p1 = None; /* exit when Pmat */
                }
                _ => { p1 = None; }
            }
            if p1.is_some() { /* child or neighbor is set if exists */
                p = p1.unwrap();
            } else {
                break;
            }
        }
    }
    fn collect_mats_in_scene(scene_node : &Rc<ScenarioNode>,
                             area      : &mut Vec::<(Rc<ScenarioNode>, Option<Rc<ScenarioNode>>)>) {
        let mut p = scene_node.clone();
        loop {
            let p1;
            match *p.value.borrow() {
                Item::Scene(_) => {
                    p1 = p.child.borrow().clone();
                }
                Item::Mat(_) => {
                    let lbl_ref_node = ScenarioNode::search_def_label(p.clone()); // reference if it has label-ref
                    area.push( (p.clone(), lbl_ref_node) );
                    p1 = p.neighbor.borrow().clone();
                }
                Item::Page(_) | Item::Pmat(_) => {
                    p1 = p.neighbor.borrow().clone();
                }
                _ => { p1 = None; }
            }
            if p1.is_some() { /* child or neighbor is set if exists */
                p = p1.unwrap();
            } else {
                break;
            }
        }
    }
    fn update_mat(&self, sno: ScenarioNodeObject) {
        let node = sno.get_node();
        let mut area = self.imp().area.borrow_mut();
        area.clear();
        if let (Some(scene), Some(page)) = (
            ScenarioNode::get_belong_scene(&node),
            ScenarioNode::get_belong_page(&node),
        ) {
            Self::collect_mats_in_scene(&scene, &mut area);
            Self::collect_mats(&page, &mut area);
        }
    }

    pub fn set_sno(&self, sno: ScenarioNodeObject) {
        self.update_pixbuf(sno.clone(), false);
        self.update_mat(sno.clone());
        *self.imp().sno.borrow_mut() = Some(sno);
        self.queue_draw();
    }

    // unset_sno ///////////////////////////////////////////
    pub fn unset_sno(&self){
        self.imp().sno.borrow_mut().take();
        self.imp().area.borrow_mut().clear();
        *self.imp().buf.borrow_mut() = None;
        *self.imp().scale_crop_buf.borrow_mut() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isv2_mediator::Isv2Mediator;
    use crate::operation_history::{history_keys, OperationHistory};
    use crate::sno_list::build_tree_list_view;
    use crate::tree_util::tree_manipulate::{act_tree_node_add, ActTreeNodeAddCmd};

    #[test]
    #[ignore = "requires a GTK display"]
    fn visible_label_reference_is_rebuilt_after_definition_changes() {
        gtk::test_synced(|| {
            let scene = Rc::new(ScenarioNode::default());
            scene.set_value(Item::Scene(Default::default()));
            let page = Rc::new(ScenarioNode::default());
            page.set_value(Item::Page(Default::default()));
            assert!(ScenarioNode::mv_to_child(scene.clone(), page.clone()));
            let definition = Rc::new(ScenarioNode::default());
            definition.set_value(Item::Mat(Default::default()));
            definition.set_label_type(LabelType::Def);
            let reference = Rc::new(ScenarioNode::default());
            reference.set_value(Item::Mat(Default::default()));
            reference.set_label_type(LabelType::Ref);
            reference.set_label(Some("shared".to_owned()));
            assert!(ScenarioNode::mv_to_child(page, definition.clone()));
            assert!(ScenarioNode::mv_to_neighbor(definition.clone(), reference.clone()));

            let parameter = Isv2Parameter::new();
            let preview = PreviewWindow::new();
            preview.set_parameter(parameter.downgrade());
            preview.set_sno(ScenarioNodeObject::new_from(reference.clone()));
            let resolved = || {
                preview.imp().area.borrow().iter()
                    .find(|(node, _)| Rc::ptr_eq(node, &reference))
                    .and_then(|(_, target)| target.clone())
            };
            assert!(resolved().is_none()); // A nameless definition is skipped.
            definition.set_label(Some("shared".to_owned()));
            preview.refresh_mat_references();
            assert!(Rc::ptr_eq(&resolved().unwrap(), &definition));
            definition.set_label_type(LabelType::None);
            preview.refresh_mat_references();
            assert!(resolved().is_none());
            assert!(Rc::ptr_eq(&preview.imp().sno.borrow().as_ref().unwrap().get_node(), &reference));
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn deleted_background_image_is_ignored_even_after_caching() {
        gtk::test_synced(|| {
            let (file, stream) = gtk::gio::File::new_tmp(Some("isv2-background-XXXXXX")).unwrap();
            stream.close(None::<&gtk::gio::Cancellable>).unwrap();
            let path = file.path().unwrap();
            let pixbuf = Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 2, 2).unwrap();
            pixbuf.fill(0xff0000ff);
            pixbuf.savev(&path, "png", &[]).unwrap();

            let parameter = Isv2Parameter::new();
            parameter.set_property("target_width", 32);
            parameter.set_property("target_height", 32);
            let preview = PreviewWindow::new();
            preview.set_parameter(parameter.downgrade());
            let scene = Rc::new(ScenarioNode::default());
            scene.set_value(Item::Scene(Default::default()));
            scene.set_scene_bgimg(Some(path.clone()));
            let sno = ScenarioNodeObject::new_from(scene.clone());
            preview.set_sno(sno.clone());
            assert!(preview.get_buf().is_some());
            assert!(preview.imp().scale_crop_buf.borrow().is_some());

            let mat = ScenarioNode::default();
            mat.set_value(Item::Mat(Default::default()));
            mat.set_mat_bgimg(Some(path));
            let surface = ImageSurface::create(Format::ARgb32, 2, 2).unwrap();
            let mut cache = HashMap::new();
            let cr = cairo::Context::new(&surface).unwrap();
            PreviewWindow::draw_bg_mat_img(&parameter, &mat, &mut cache, &cr, 0., 0., 2., 2.).unwrap();
            assert_eq!(cache.len(), 1);

            file.delete(None::<&gtk::gio::Cancellable>).unwrap();
            preview.update_pixbuf(sno, true);
            assert!(preview.get_buf().is_none());
            assert!(preview.imp().scale_crop_buf.borrow().is_none());
            assert!(PreviewWindow::draw_bg_mat_img(&parameter, &mat, &mut cache, &cr, 0., 0., 2., 2.).is_err());
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn transform_records_one_edit_and_returns_the_affected_node() {
        gtk::test_synced(|| {
            let preview = PreviewWindow::new();
            let history = Rc::new(OperationHistory::default());
            preview.set_history(&history);
            let status = StatusBar::build();
            status.watch_history(&history);
            let mat = Rc::new(ScenarioNode::default());
            mat.set_value(Item::Mat(Default::default()));
            mat.set_mat_pos_dim(1, 2, 30, 40);
            let begin = || {
                *preview.imp().target_sn.borrow_mut() = Some(mat.clone());
                preview.imp().mat_orig_rect.set(mat.get_mat_pos_dim());
                preview.set_transforming(true);
            };

            begin();
            mat.set_mat_pos_dim(5, 6, 32, 43);
            mat.set_mat_pos_dim(7, 8, 35, 45);
            preview.finish_transform(false);
            assert!(Rc::ptr_eq(&history.undo().unwrap(), &mat));
            assert_eq!(mat.get_mat_pos_dim(), Some((1, 2, 30, 40)));
            assert!(history.undo().is_none());
            assert_eq!(status.entry.text(), "Undo  Mat:text (1,2 30×40)");
            assert!(Rc::ptr_eq(&history.redo().unwrap(), &mat));
            assert_eq!(mat.get_mat_pos_dim(), Some((7, 8, 35, 45)));
            assert_eq!(status.entry.text(), "Redo  Mat:text (7,8 35×45)");

            begin();
            preview.finish_transform(false);
            begin();
            mat.set_mat_pos_dim(9, 10, 40, 50);
            preview.finish_transform(true);
            assert_eq!(mat.get_mat_pos_dim(), Some((7, 8, 35, 45)));
            assert!(history.undo().is_some());
            assert_eq!(mat.get_mat_pos_dim(), Some((1, 2, 30, 40)));
            assert!(history.undo().is_none());
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn first_mat_is_visible_and_disappears_after_undo() {
        gtk::test_synced(|| {
            let store = gtk::gio::ListStore::new::<ScenarioNodeObject>();
            let scene = Rc::new(ScenarioNode::default());
            scene.set_value(Item::Scene(Default::default()));
            store.append(&ScenarioNodeObject::new_from(scene));
            let tree = gtk::TreeListModel::new(store, false, true, crate::my_creator);
            let selection = SingleSelection::new(Some(tree.clone()));
            let history = Rc::new(OperationHistory::default());
            let list = build_tree_list_view(tree, selection.clone(), history.clone());
            history.set_list_view(list.clone());
            let keys = history_keys(&history);
            list.add_controller(keys.clone());
            let parameter = crate::isv2_parameter::Isv2Parameter::new();
            let preview = PreviewWindow::new();
            preview.set_parameter(parameter.downgrade());
            let mediator = Isv2Mediator::new();
            mediator.set_property("preview_window", &preview);
            mediator.watch_tree_history(&history, &selection);
            let flush = || while glib::MainContext::default().iteration(false) {};
            let press = |modifiers| {
                assert!(keys.emit_by_name::<bool>("key-pressed", &[&gtk::gdk::Key::z, &0u32, &modifiers]));
            };
            let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
            let redo = ctrl | gtk::gdk::ModifierType::SHIFT_MASK;
            let add = act_tree_node_add(selection.clone(), history.clone());

            flush();
            add.activate(Some(&(ActTreeNodeAddCmd::Page as i32).to_variant()));
            flush();
            add.activate(Some(&(ActTreeNodeAddCmd::Mat as i32).to_variant()));
            flush();
            assert_eq!(preview.imp().area.borrow().len(), 1);

            add.activate(Some(&(ActTreeNodeAddCmd::Page as i32).to_variant()));
            selection.set_selected(1);
            press(ctrl);
            press(ctrl);
            flush();
            assert_eq!(selection.n_items(), 2);
            assert!(preview.imp().area.borrow().is_empty());

            press(redo);
            press(redo);
            selection.set_selected(1);
            flush();
            assert_eq!(selection.n_items(), 4);
            assert_eq!(preview.imp().area.borrow().len(), 1);
        });
    }
}
