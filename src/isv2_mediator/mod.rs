mod imp;
use std::rc::Rc;
use glib::closure_local;
use gtk::glib;
use gtk::SingleSelection;
use gtk::{ListView, TreeListRow};
use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;
use glib::object::Object;

use crate::operation_history::OperationHistory;
use crate::preview_window::PreviewWindow;
use crate::scenario_node::ScenarioNode;
use crate::scenario_node_object::ScenarioNodeObject;

glib::wrapper! {
    pub struct Isv2Mediator(ObjectSubclass<imp::Isv2Mediator>);
}

impl Isv2Mediator{
    pub(crate) fn refresh_text(&self, node: &Rc<ScenarioNode>) {
        self.refresh_node_summary(node);
        self.redraw_previews();
    }

    pub(crate) fn refresh_node_summary(&self, node: &Rc<ScenarioNode>) {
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
    }

    pub(crate) fn reload_scene_backgrounds(&self) {
        self.imp().preview_window.borrow().downcast_ref::<PreviewWindow>()
            .expect("preview window")
            .reload_scene_background();
        if let Some(preview) = self.imp().full_preview_window.borrow().as_ref() {
            preview.downcast_ref::<PreviewWindow>()
                .expect("preview window")
                .reload_scene_background();
        }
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

    pub(crate) fn watch_tree_history(&self, history: &OperationHistory, selection: &SingleSelection) {
        let refresh_pending = Rc::new(std::cell::Cell::new(false));
        let mediator_ref = self.downgrade();
        let selection_ref = selection.downgrade();
        history.set_tree_changed(move || {
            if refresh_pending.replace(true) {
                return;
            }
            let pending = refresh_pending.clone();
            let mediator = mediator_ref.clone();
            let selection = selection_ref.clone();
            glib::idle_add_local_once(move || {
                pending.set(false);
                if let (Some(mediator), Some(selection)) = (mediator.upgrade(), selection.upgrade()) {
                    mediator.refresh_tree_previews(&selection);
                }
            });
        });
    }

    pub(crate) fn refresh_tree_previews(&self, selection: &SingleSelection) {
        self.imp().preview_window.borrow().emit_by_name::<()>("sno-selected", &[selection]);
        if let Some(preview) = self.imp().full_preview_window.borrow().as_ref() {
            preview.emit_by_name::<()>("sno-selected", &[selection]);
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
                mediator.imp().attr_box.borrow().emit_by_name::<()>("sno-move-resize", &[&s]);
                mediator.redraw_previews();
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
