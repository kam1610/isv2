mod imp;

use std::rc::Rc;

use glib::{clone, closure_local, WeakRef};
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, EventControllerKey, PropagationPhase, SingleSelection, TreeListRow};

use crate::isv2_mediator::Isv2Mediator;
use crate::operation_history::OperationHistory;
use crate::scenario_node::ScenarioNode;
use crate::scenario_node_object::ScenarioNodeObject;

glib::wrapper! {
    pub struct ScenarioTextView(ObjectSubclass<imp::ScenarioTextView>)
        @extends gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl ScenarioTextView {
    pub fn set_mediator(&self, mediator: WeakRef<glib::Object>) {
        *self.imp().mediator.borrow_mut() = mediator;
    }

    pub(crate) fn set_history(&self, history: Rc<OperationHistory>) {
        // Use the same history for the toolbar and keyboard.
        self.buffer().set_enable_undo(false);
        history.set_text_view(self);
        *self.imp().history.borrow_mut() = Some(history);
    }

    pub fn sno_selected(&self, selection: SingleSelection) {
        let sno = selection
            .selected_item()
            .and_downcast::<TreeListRow>()
            .and_then(|row| row.item().and_downcast::<ScenarioNodeObject>());
        let text = sno.as_ref().and_then(|sno| sno.get_node().get_mat_text());
        *self.imp().sno.borrow_mut() = sno;
        self.set_editable(text.is_some());
        self.sync_buffer(text.as_deref().unwrap_or_default());
    }

    fn sync_buffer(&self, text: &str) {
        let buffer = self.buffer();
        if buffer.text(&buffer.start_iter(), &buffer.end_iter(), true) == text {
            return;
        }
        let was_syncing = self.imp().syncing_buffer.replace(true);
        buffer.set_text(text);
        self.imp().syncing_buffer.set(was_syncing);
    }

    pub(crate) fn refresh_text(&self, node: &Rc<ScenarioNode>) {
        let selected_node = self
            .imp()
            .sno
            .borrow()
            .as_ref()
            .map(ScenarioNodeObject::get_node);
        if selected_node.is_some_and(|selected| Rc::ptr_eq(&selected, node)) {
            if let Some(text) = node.get_mat_text() {
                self.sync_buffer(&text);
            }
        }
        if let Some(mediator) = self
            .imp()
            .mediator
            .borrow()
            .upgrade()
            .and_downcast::<Isv2Mediator>()
        {
            mediator.refresh_text(node);
        }
    }

    fn commit_text(&self) {
        if self.imp().syncing_buffer.get() {
            return;
        }
        let Some(node) = self
            .imp()
            .sno
            .borrow()
            .as_ref()
            .map(ScenarioNodeObject::get_node)
        else {
            return;
        };
        let Some(before) = node.get_mat_text() else {
            return;
        };
        let buffer = self.buffer();
        let after = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
        if before == after.as_str() {
            return;
        }

        node.set_mat_text(after.as_str());
        if let Some(history) = self.imp().history.borrow().as_ref() {
            history.push_text(node.clone(), before, after.to_string());
        }
        self.refresh_text(&node);
    }

    pub fn new() -> Self {
        let obj: Self = glib::Object::builder().build();
        obj.set_editable(false);
        obj.connect_closure(
            "sno-selected",
            false,
            closure_local!(|view: Self, selection: SingleSelection| {
                view.sno_selected(selection);
            }),
        );

        let buffer = obj.buffer();
        buffer.connect_begin_user_action(clone!(@weak obj => move |_| {
            obj.imp().user_action.set(true);
        }));
        buffer.connect_end_user_action(clone!(@weak obj => move |_| {
            obj.imp().user_action.set(false);
            obj.commit_text();
        }));
        buffer.connect_changed(clone!(@weak obj => move |_| {
            if !obj.imp().user_action.get() {
                obj.commit_text();
            }
        }));

        let keys = EventControllerKey::new();
        keys.set_propagation_phase(PropagationPhase::Capture);
        keys.connect_key_pressed(clone!(@weak obj => @default-return glib::Propagation::Proceed, move |_, key, _, state| {
            let modifiers = state & gtk::accelerator_get_default_mod_mask();
            let control = gdk::ModifierType::CONTROL_MASK;
            let redo = control | gdk::ModifierType::SHIFT_MASK;
            if key.to_lower() != gdk::Key::z || (modifiers != control && modifiers != redo) {
                return glib::Propagation::Proceed;
            }
            let Some(history) = obj.imp().history.borrow().clone() else {
                return glib::Propagation::Proceed;
            };
            if modifiers == redo {
                history.redo();
            } else {
                history.undo();
            }
            glib::Propagation::Stop
        }));
        obj.add_controller(keys);

        obj
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operation_history::{Operation, OperationHistoryItem};
    use crate::preview_window::PreviewWindow;
    use crate::scenario_node::{Item, Mat};
    use crate::sno_list::build_tree_list_view;

    fn has_label(widget: &gtk::Widget, text: &str) -> bool {
        if widget
            .downcast_ref::<gtk::Label>()
            .is_some_and(|label| label.label() == text)
        {
            return true;
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if has_label(&widget, text) {
                return true;
            }
            child = widget.next_sibling();
        }
        false
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn text_undo_redo_keeps_selection_and_refreshes_the_row() {
        gtk::test_synced(check_text_undo_redo);
    }

    fn check_text_undo_redo() {
        let store = gtk::gio::ListStore::new::<ScenarioNodeObject>();
        let tree = gtk::TreeListModel::new(store.clone(), false, true, |_| None);
        let selection = SingleSelection::new(Some(tree.clone()));
        let history = Rc::new(OperationHistory::default());
        let list = build_tree_list_view(tree, selection.clone(), history.clone());
        history.set_list_view(list.clone());

        let mediator = Isv2Mediator::new();
        mediator.set_property("list_view", &list);
        mediator.set_property("preview_window", PreviewWindow::new());
        let view = ScenarioTextView::new();
        view.set_mediator(mediator.upcast_ref::<glib::Object>().downgrade());
        view.set_history(history.clone());
        selection.connect_selected_item_notify(clone!(@weak view => move |selection| {
            view.sno_selected(selection.clone());
        }));

        let first = Rc::new(ScenarioNode::default());
        first.set_value(Item::Mat(Mat::default()));
        first.set_mat_text("original");
        let sno = ScenarioNodeObject::new_from(first.clone());
        history.push(OperationHistoryItem::new_with_root_store(
            Operation::AddRoot,
            &store,
            &sno,
        ));
        store.append(&sno);

        let second = Rc::new(ScenarioNode::default());
        second.set_value(Item::Pmat(Mat::default()));
        second.set_mat_text("other");
        store.append(&ScenarioNodeObject::new_from(second.clone()));

        let window = gtk::Window::builder().child(&list).build();
        window.present();
        let context = glib::MainContext::default();
        while context.iteration(false) {}

        let buffer = view.buffer();
        let buffer_text = || buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
        let replace = |text| {
            buffer.begin_user_action();
            buffer.delete(&mut buffer.start_iter(), &mut buffer.end_iter());
            buffer.insert(&mut buffer.start_iter(), text);
            buffer.end_user_action();
        };
        assert_eq!(buffer_text(), "original");
        replace("updated");
        assert_eq!(first.get_mat_text().as_deref(), Some("updated"));
        assert!(has_label(list.upcast_ref(), "Mat:updated"));

        selection.set_selected(1);
        assert_eq!(buffer_text(), "other");
        assert!(history.undo());
        assert_eq!(first.get_mat_text().as_deref(), Some("original"));
        assert!(has_label(list.upcast_ref(), "Mat:original"));
        assert_eq!(selection.selected(), 1);
        assert_eq!(buffer_text(), "other");

        selection.set_selected(0);
        assert!(history.redo());
        assert_eq!(buffer_text(), "updated");
        assert!(history.undo());
        assert_eq!(buffer_text(), "original");
        replace("branched");
        assert!(!history.redo());
        assert!(history.undo());
        store.remove(1);
        assert!(history.undo());
        assert_eq!(store.n_items(), 0);
        assert!(!view.is_editable());
        assert_eq!(buffer_text(), "");
        assert!(history.redo());
        assert!(history.redo());
        assert_eq!(first.get_mat_text().as_deref(), Some("branched"));

        history.clear();
        assert!(!history.undo());
        assert!(!history.redo());
        window.close();
    }
}
