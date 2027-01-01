use std::rc::Rc;
use gtk::prelude::*;
use gtk::Entry;
use gtk::EntryBuffer;

use crate::operation_history::OperationHistory;

// StatusBar ///////////////////////////////////////////////
pub struct StatusBar{
    pub entry : Entry,
}
impl StatusBar{
    // build ///////////////////////////////////////////////
    pub fn build() -> Rc<Self>{
        let entry = Entry::builder().buffer(&EntryBuffer::new(Some("init..."))).build();
        entry.set_editable(false);
        let sbar = StatusBar{ entry };
        Rc::new(sbar)
    }
    pub(crate) fn watch_history(self: &Rc<Self>, history: &OperationHistory) {
        let status = Rc::downgrade(self);
        history.set_applied(move |node, redo| {
            let Some(status) = status.upgrade() else { return; };
            let action = if redo { "Redo" } else { "Undo" };
            let summary = node.summary_str();
            let mut chars = summary.chars();
            let mut target: String = chars.by_ref().take(48).collect();
            if chars.next().is_some() {
                target.push('…');
            }
            let geometry = node.get_mat_pos_dim()
                .map(|(x, y, w, h)| format!(" ({x},{y} {w}×{h})"))
                .unwrap_or_default();
            status.entry.set_text(&format!("{action}  {target}{geometry}"));
            status.entry.set_position(0);
        });
    }

    // set_status //////////////////////////////////////////
    pub fn set_status(&self, s: &str){
        println!("{}", s);
        self.entry.buffer().set_text(s);
    }
}
