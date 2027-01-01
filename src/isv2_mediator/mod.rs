mod imp;
use std::rc::Rc;
use glib::closure_local;
use gtk::glib;
use gtk::SingleSelection;
use gtk::{ListView, TreeListRow};
use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;
use glib::object::Object;

use crate::preview_window::PreviewWindow;
use crate::scenario_node::ScenarioNode;
use crate::scenario_node_object::ScenarioNodeObject;
use crate::sno_list::get_belong_model;

glib::wrapper! {
    pub struct Isv2Mediator(ObjectSubclass<imp::Isv2Mediator>);
}

impl Isv2Mediator{
    pub(crate) fn refresh_text(&self, node: &Rc<ScenarioNode>) {
        let list_view = self.imp().list_view.borrow().clone().downcast::<ListView>().expect("listview");
        if let Some(model) = list_view.model() {
            let row = (0..model.n_items()).find_map(|index| {
                let row = model.item(index).and_downcast::<TreeListRow>()?;
                let sno = row.item().and_downcast::<ScenarioNodeObject>()?;
                Rc::ptr_eq(&sno.get_node(), node).then_some(sno)
            });
            if let Some(sno) = row {
                sno.notify("summary");
            }
        }

        self.redraw_previews();
    }

    pub(crate) fn redraw_previews(&self) {
        // Previews read text and geometry from the model when drawing the current page.
        self.imp().preview_window.borrow().downcast_ref::<PreviewWindow>()
            .expect("preview window")
            .queue_draw();
        if let Some(preview) = self.imp().full_preview_window.borrow().as_ref() {
            preview.downcast_ref::<PreviewWindow>()
                .expect("preview window")
                .queue_draw();
        }
    }

    pub fn new() -> Self {
        let obj = glib::Object::new::<Isv2Mediator>();
        // sno-selected ////////////////////////////////////
         obj.connect_closure(
             "sno-selected",
             false,
             closure_local!(|mediator: Self, s: SingleSelection| {
                 mediator.imp().scenario_text_view.borrow().emit_by_name::<()>("sno-selected", &[&s]);
                 mediator.imp().attr_box.borrow().emit_by_name::<()>("sno-selected", &[&s]);
                 mediator.imp().preview_window.borrow().emit_by_name::<()>("sno-selected", &[&s]);
                 mediator.imp().node_add_box.borrow().emit_by_name::<()>("sno-selected", &[&s]);
                 let full_preview = &*mediator.imp().full_preview_window.borrow();
                 if let Some(full_preview) = full_preview {
                     full_preview.emit_by_name::<()>("sno-selected", &[&s]);
                 }
             })
         );
        // mat-attribute-changed ///////////////////////////
        obj.connect_closure(
            "mat-attribute-changed",
            false,
            closure_local!(|mediator: Self, s: ScenarioNodeObject| {
                mediator.imp().preview_window.borrow().emit_by_name::<()>("mat-attribute-changed", &[&s]);
            }));
        // sno-move-resize /////////////////////////////////
        obj.connect_closure(
            "sno-move-resize",
            false,
            closure_local!(|mediator: Self, s: ScenarioNodeObject| {
                let lv = mediator.imp().list_view.borrow().clone().downcast::<ListView>().expect("listview");
                let (model, pos) = get_belong_model( lv, s.get_node(), false );
                if let Some(m) = model {
                    m.items_changed(pos, 1, 1);
                }
                mediator.imp().attr_box.borrow().emit_by_name::<()>("sno-move-resize", &[&s]);
            }));
        // scene-attribute-changed /////////////////////////
        obj.connect_closure(
            "scene-attribute-changed",
            false,
            closure_local!(|mediator: Self, s: ScenarioNodeObject| {
                mediator.imp().preview_window.borrow().emit_by_name::<()>("scene-attribute-changed", &[&s]);
            }));
        // unset-sno ///////////////////////////////////////
        obj.connect_closure(
            "unset-sno",
            false,
            closure_local!(|mediator: Self, s: ScenarioNodeObject| {
                mediator.imp().attr_box.borrow().emit_by_name::<()>("unset-sno", &[&s]);
                mediator.imp().preview_window.borrow().emit_by_name::<()>("unset-sno", &[&s]);
                mediator.imp().node_add_box.borrow().emit_by_name::<()>("unset-sno", &[&s]);
            }));
        // close-full-screen-preview ///////////////////////
        obj.connect_closure(
            "close-full-screen-preview",
            false,
            closure_local!(|mediator: Self|{
                mediator.set_property("full_preview_window", None::<Object>);
            }));
        ////////////////////////////////////////////////////
        obj
    }
}
