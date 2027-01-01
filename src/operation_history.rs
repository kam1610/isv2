use std::rc::Rc;
use std::cell::{RefCell,Cell};
use gtk::{gdk, gio, glib, EventControllerKey, PropagationPhase};
use gtk::prelude::EventControllerExt;
use gtk::ListView;
use gtk::SingleSelection;
use gtk::TreeListModel;
use gtk::TreeListRow;
use gtk::prelude::Cast;
use gtk::prelude::ListModelExt;
use crate::scenario_node::BranchType;
use crate::scenario_text_view::ScenarioTextView;
use crate::scenario_node_attribute_box::ScenarioNodeAttributeBox;
use crate::scenario_node::ScenarioNode;
use crate::scenario_node_object::ScenarioNodeObject;
use crate::scenario_node_object::add_child;
use crate::scenario_node_object::add_neighbor;
use crate::scenario_node_object::adj_seq;
use crate::scenario_node_object::remove_node;

pub(crate) fn history_keys(history: &Rc<OperationHistory>) -> EventControllerKey {
    let keys = EventControllerKey::new();
    keys.set_propagation_phase(PropagationPhase::Capture);
    let history = Rc::downgrade(history);
    keys.connect_key_pressed(move |_, key, _, state| {
        let modifiers = state & gtk::accelerator_get_default_mod_mask();
        let control = gdk::ModifierType::CONTROL_MASK;
        let redo = control | gdk::ModifierType::SHIFT_MASK;
        if key.to_lower() != gdk::Key::z || (modifiers != control && modifiers != redo) {
            return glib::Propagation::Proceed;
        }
        let Some(history) = history.upgrade() else { return glib::Propagation::Proceed; };
        if modifiers == redo {
            history.redo();
        } else {
            history.undo();
        }
        glib::Propagation::Stop
    });
    keys
}

// operation_history
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operation{
    Remove,
    AddNeighbor,
    AddChild,
    AddRoot,
    MvToParentChild,
    MvToDestChild,
    MvToParentNeighbor,
    MvToDestNeighbor,
    MvToParent,
    Nop,
}

#[derive(Clone, Debug)]
pub struct TreeManipulationHandle{
    pub bt           : Cell<BranchType>,
    pub row          : Option<Rc<TreeListRow>>,
    pub sno          : Option<Rc<ScenarioNodeObject>>,
    pub store        : Option<Rc<gio::ListStore>>,
    pub depth        : Cell<u32>,
    pub size         : Cell<u32>,
    pub parent_row   : Option<Rc<TreeListRow>>,
    pub parent_sno   : Option<Rc<ScenarioNodeObject>>,
    pub parent_store : Option<Rc<gio::ListStore>>,
}
impl Default for TreeManipulationHandle{
    fn default() -> Self{
        TreeManipulationHandle{
            bt           : Cell::new(BranchType::Child),
            row          : None,
            sno          : None,
            store        : None,
            depth        : Cell::new(0),
            size         : Cell::new(0),
            parent_row   : None,
            parent_sno   : None,
            parent_store : None
        }
    }
}

#[derive(Clone)]
pub struct OperationHistoryItem{
    pub ope     : Cell<Operation>,
    pub src     : TreeManipulationHandle,
    pub dest    : TreeManipulationHandle,
    pub new_sno : Option<Rc<ScenarioNodeObject>>,
}
impl OperationHistoryItem{
    pub fn default() -> Self{
        OperationHistoryItem{
            ope            : Cell::new(Operation::Nop),
            src            : TreeManipulationHandle::default(),
            dest           : TreeManipulationHandle::default(),
            new_sno        : None,
        }
    }
    pub fn new_with_root_store(ope  : Operation,
                               store: &gio::ListStore,
                               sno  : &ScenarioNodeObject ) -> OperationHistoryItem{

        let mut src_hdl = TreeManipulationHandle::default();
        src_hdl.bt    = Cell::new(BranchType::Child);
        src_hdl.sno   = Some(sno.clone().into());
        src_hdl.store = Some(store.clone().into());

        OperationHistoryItem{
            ope            : Cell::new(ope),
            src            : src_hdl,
            dest           : TreeManipulationHandle::default(),
            new_sno        : None,
        }
    }
    pub fn new_from_handle(
        ope: Operation,
        hdl: TreeManipulationHandle) -> OperationHistoryItem{
        OperationHistoryItem{
            ope            : Cell::new(ope),
            src            : hdl,
            dest           : TreeManipulationHandle::default(),
            new_sno        : None,
        }
    }
    pub fn set_ope(&self, ope:Operation){
        self.ope.set(ope);
    }
}

pub(crate) type MatPosDim = (i32, i32, i32, i32);

struct ValueChange<T> {
    before: T,
    after: T,
}

impl<T> ValueChange<T> {
    fn value(&self, redo: bool) -> &T {
        if redo { &self.after } else { &self.before }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AttributeField {
    PageName,
    LabelKind,
    LabelText,
    SceneBackgroundColor,
    SceneCrop,
    BackgroundPath,
    BackgroundEnabled,
    Color,
    Round,
    TextPosition,
    Font,
    FontColor,
    FontWeight,
    StrokeColor,
    StrokeWidth,
    LineSpacing,
    Vertical,
}

type ApplyAttribute = dyn Fn(&ScenarioNode, bool);

enum NodeChange {
    Text(ValueChange<String>),
    PosDim(ValueChange<MatPosDim>),
    Attribute(AttributeField, Box<ApplyAttribute>),
}

struct NodeEdit {
    node: Rc<ScenarioNode>,
    change: NodeChange,
}

enum HistoryEntry {
    Tree(OperationHistoryItem),
    Node(NodeEdit),
}

type HistoryApplied = dyn Fn(&ScenarioNode, bool);

#[derive(Default)]
pub struct OperationHistory {
    history: RefCell<Vec<Rc<HistoryEntry>>>,
    index: Cell<usize>,
    lv: RefCell<Option<Rc<ListView>>>,
    text_view: gtk::glib::WeakRef<ScenarioTextView>,
    attribute_box: gtk::glib::WeakRef<ScenarioNodeAttributeBox>,
    tree_changed: RefCell<Option<Box<dyn Fn()>>>,
    applied: RefCell<Option<Box<HistoryApplied>>>,
}

// undo_remove /////////////////////////////////////////////
fn undo_remove(h: &OperationHistoryItem){
    let src_store        = h.src.store.as_ref().unwrap();
    let src_sno          = h.src.sno.as_ref().unwrap();
    let src_parent_sno   = h.src.parent_sno.as_ref().unwrap();
    let src_parent_row   = h.src.parent_row.as_ref().unwrap();
    let src_parent_store = h.src.parent_store.as_ref().unwrap();

    if h.src.bt.get() == BranchType::Neighbor { // like add_neighbor_button
        add_neighbor(&src_parent_sno, &src_sno, &src_store);
    } else if (h.src.bt.get() == BranchType::Child) && (h.src.depth.get() > 0) {
        add_child( &src_parent_sno, &src_sno, &src_parent_row, &src_parent_store);
    } else { // root-root
        if h.src.size.get() <= 1 { // last one
            // do nothing
        } else {
            adj_seq( &src_store, 0, 1 );
            let dest_sn= src_store.item(0).unwrap().downcast_ref::<ScenarioNodeObject>().expect("sno").get_node();
            ScenarioNode::mv_to_parent(dest_sn, src_sno.get_node());
        }
        src_store.insert( 0, src_sno.as_ref() );
    }
}
// undo_add_neighbor ///////////////////////////////////////
fn undo_add_neighbor(h: &OperationHistoryItem){
    let new_sno   = h.new_sno.as_ref().unwrap();
    let src_store = h.src.store.as_ref().unwrap();

    remove_node(src_store, new_sno);
}
// undo_add_child ///////////////////////////////////////
fn undo_add_child(h: &OperationHistoryItem){
    let new_sno = h.new_sno.as_ref().unwrap();

    if h.src.row.as_ref().unwrap().children().is_none() { // 追加で子なし→ありになった場合
        let src_store = h.src.store.as_ref().unwrap();
        let src_sno   = h.src.sno.as_ref().unwrap();
        new_sno.get_node().remove();
        src_store.upcast_ref::<gio::ListModel>().items_changed(src_sno.get_seq() as u32, 1, 1);
    } else { // 既に子がいるところに追加した場合
        let src_store = h.src.row.as_ref().unwrap().children().unwrap().downcast::<gio::ListStore>().expect("ListStore");
        remove_node(&src_store, new_sno);
    }
}
// undo_add_root ///////////////////////////////////////////
fn undo_add_root(h: &OperationHistoryItem){
    let src_store   = h.src.store.as_ref().unwrap();
    let src_sno     = h.src.sno.as_ref().unwrap();

    remove_node(&src_store, src_sno);
}
// undo_moved_source ///////////////////////////////////////
fn undo_moved_source(h: &OperationHistoryItem){
    let src_bt           = h.src.bt.get();
    let src_parent_sno   = h.src.parent_sno.as_ref().unwrap();
    let new_sno          = h.new_sno.as_ref().unwrap();
    let src_store        = h.src.store.as_ref().unwrap();
    let src_depth        = h.src.depth.get();
    let src_parent_store = h.src.parent_store.as_ref().unwrap();
    let src_parent_row   = h.src.parent_row.as_ref().unwrap();

    if src_bt == BranchType::Neighbor {
        add_neighbor(&src_parent_sno, &new_sno, &src_store);
    } else {
        if  src_depth > 0 {
            add_child(&src_parent_sno,
                      &new_sno,
                      &src_parent_row,
                      &src_parent_store);
        } else { // from root
            adj_seq( &src_store, 0, 1 );
            let dest_sn= src_store.item(0).unwrap()
                .downcast_ref::<ScenarioNodeObject>().expect("sno").get_node();
            ScenarioNode::mv_to_parent(dest_sn, new_sno.get_node());
            new_sno.set_seq(0);
            src_store.insert( 0, new_sno.as_ref() );
        }
    }

}
// undo_mv_to_parent_neighbor //////////////////////////////
fn undo_mv_to_parent_neighbor(h: &OperationHistoryItem){
    let new_sno    = h.new_sno.as_ref().unwrap();
    let dest_store = h.dest.store.as_ref().unwrap();

    remove_node(&dest_store, &new_sno);

    undo_moved_source(h);
}
// undo_mv_to_dest_neighbor ////////////////////////////////
fn undo_mv_to_dest_neighbor(h: &OperationHistoryItem){
    let new_sno    = h.new_sno.as_ref().unwrap();
    let dest_store = h.dest.store.as_ref().unwrap();

    remove_node(&dest_store, &new_sno);

    undo_moved_source(h);
}
// undo_mv_to_parent_child /////////////////////////////////
fn undo_mv_to_parent_child(h: &OperationHistoryItem){
    let new_sno    = h.new_sno.as_ref().unwrap();
    let dest_store = h.dest.store.as_ref().unwrap();

    remove_node(&dest_store, &new_sno);

    undo_moved_source(h);
}
// undo_mv_to_dest_child ///////////////////////////////////
fn undo_mv_to_dest_child(h: &OperationHistoryItem){
    let new_sno  = h.new_sno.as_ref().unwrap();
    let dest_row = h.dest.row.as_ref().unwrap();

    if dest_row.children().is_some() {
        let dest_children = &dest_row.children().unwrap().downcast::<gio::ListStore>().expect("ListStore");
        remove_node(&dest_children, &new_sno);
    }

    undo_moved_source(h);
}
// undo_mv_to_parent ///////////////////////////////////////
fn undo_mv_to_parent(h: &OperationHistoryItem){
    let new_sno    = h.new_sno.as_ref().unwrap();
    let dest_store = h.dest.store.as_ref().unwrap();

    remove_node(&dest_store, &new_sno);

    undo_moved_source(h);
}
// redo_remove /////////////////////////////////////////////
fn redo_remove(h: &OperationHistoryItem){
    let src_store   = h.src.store.as_ref().unwrap();
    let src_sno     = h.src.sno.as_ref().unwrap();

    remove_node(&src_store, src_sno);
}
// redo_add_neighbor ///////////////////////////////////////
fn redo_add_neighbor(h: &OperationHistoryItem){
    let src_store = h.src.store.as_ref().unwrap();
    let new_sno   = h.new_sno.as_ref().unwrap();
    let src_sno   = h.src.sno.as_ref().unwrap();
    add_neighbor(&src_sno, &new_sno, &src_store);
}
// redo_add_child //////////////////////////////////////////
fn redo_add_child(h: &OperationHistoryItem){
    let src_store = h.src.store.as_ref().unwrap();
    let new_sno   = h.new_sno.as_ref().unwrap();
    let src_sno   = h.src.sno.as_ref().unwrap();
    let src_row   = h.src.row.as_ref().unwrap();
    add_child( &src_sno, &new_sno, &src_row, &src_store);
}
// redo_add_root ///////////////////////////////////////////
fn redo_add_root(h: &OperationHistoryItem){
    let src_store = h.src.store.as_ref().unwrap();
    let src_sno   = h.src.sno.as_ref().unwrap();
    src_store.insert( 0, src_sno.as_ref() );
}
// redo_mv_to_neighbor /////////////////////////////////////
fn redo_mv_to_parent_neighbor(h: &OperationHistoryItem){
    let dest_store      = h.dest.store.as_ref().unwrap();
    let dest_parent_sno = h.dest.parent_sno.as_ref().unwrap();
    let src_store       = h.src.store.as_ref().unwrap();
    let src_sno         = h.src.sno.as_ref().unwrap();
    let new_sno         = h.new_sno.as_ref().unwrap();

    remove_node(&src_store, &src_sno);
    add_neighbor(&dest_parent_sno, &new_sno, &dest_store);
}
fn redo_mv_to_dest_neighbor(h: &OperationHistoryItem){
    let dest_store      = h.dest.store.as_ref().unwrap();
    let dest_sno        = h.dest.sno.as_ref().unwrap();
    let src_store       = h.src.store.as_ref().unwrap();
    let src_sno         = h.src.sno.as_ref().unwrap();
    let new_sno         = h.new_sno.as_ref().unwrap();

    remove_node(&src_store, &src_sno);
    add_neighbor(&dest_sno, &new_sno, &dest_store);
}
fn redo_mv_to_parent_child(h: &OperationHistoryItem){
    let dest_parent_sno   = h.dest.parent_sno.as_ref().unwrap();
    let dest_parent_store = h.dest.parent_store.as_ref().unwrap();
    let dest_parent_row   = h.dest.parent_row.as_ref().unwrap();
    let src_store         = h.src.store.as_ref().unwrap();
    let src_sno           = h.src.sno.as_ref().unwrap();
    let new_sno           = h.new_sno.as_ref().unwrap();

    remove_node(&src_store, &src_sno);
    add_child(&dest_parent_sno, &new_sno, &dest_parent_row, &dest_parent_store);
}
fn redo_mv_to_dest_child(h: &OperationHistoryItem){
    let dest_sno   = h.dest.sno.as_ref().unwrap();
    let dest_store = h.dest.store.as_ref().unwrap();
    let dest_row   = h.dest.row.as_ref().unwrap();
    let src_store  = h.src.store.as_ref().unwrap();
    let src_sno    = h.src.sno.as_ref().unwrap();
    let new_sno    = h.new_sno.as_ref().unwrap();

    remove_node(&src_store, &src_sno);
    add_child(&dest_sno, &new_sno, &dest_row, &dest_store);
}
fn redo_mv_to_parent(h: &OperationHistoryItem){
    let src_store  = h.src.store.as_ref().unwrap();
    let dest_store = h.dest.store.as_ref().unwrap();
    let dest_sno   = h.dest.sno.as_ref().unwrap();
    let new_sno    = h.new_sno.as_ref().unwrap();

    remove_node(&src_store, &new_sno);
    adj_seq( &dest_store, 0, 1 );
    ScenarioNode::mv_to_parent(dest_sno.get_node(), new_sno.get_node());
    new_sno.set_seq(0);
    dest_store.insert( 0, new_sno.as_ref() );
}
// OperationHistory ////////////////////////////////////////
impl OperationHistory{
    // new /////////////////////////////////////////////////
    pub fn new(lv: ListView) -> OperationHistory{
        let history = Self::default();
        history.set_list_view(lv);
        history
    }
    pub fn set_list_view(&self, lv: ListView){
        *self.lv.borrow_mut() = Some(Rc::new(lv));
    }

    pub(crate) fn set_text_view(&self, view: &ScenarioTextView) {
        self.text_view.set(Some(view));
    }

    pub(crate) fn set_attribute_box(&self, view: &ScenarioNodeAttributeBox) {
        self.attribute_box.set(Some(view));
    }

    pub(crate) fn set_tree_changed(&self, callback: impl Fn() + 'static) {
        *self.tree_changed.borrow_mut() = Some(Box::new(callback));
    }

    fn notify_tree_changed(&self) {
        if let Some(callback) = self.tree_changed.borrow().as_ref() {
            callback();
        }
    }

    pub fn push(&self, item: OperationHistoryItem) {
        self.push_entry(HistoryEntry::Tree(item));
        self.notify_tree_changed();
    }

    pub(crate) fn push_text(&self, node: Rc<ScenarioNode>, before: String, after: String) {
        self.push_node_edit(node, NodeChange::Text(ValueChange { before, after }));
    }

    pub(crate) fn push_pos_dim(&self, node: Rc<ScenarioNode>, before: MatPosDim, after: MatPosDim) {
        self.push_node_edit(node, NodeChange::PosDim(ValueChange { before, after }));
    }

    pub(crate) fn push_attribute<T: Clone + 'static>(
        &self,
        node: Rc<ScenarioNode>,
        field: AttributeField,
        before: T,
        after: T,
        set: fn(&ScenarioNode, T),
    ) {
        let change = ValueChange { before, after };
        self.push_node_edit(node, NodeChange::Attribute(field, Box::new(move |node, redo| {
            set(node, change.value(redo).clone());
        })));
    }

    fn push_node_edit(&self, node: Rc<ScenarioNode>, change: NodeChange) {
        self.push_entry(HistoryEntry::Node(NodeEdit { node, change }));
    }

    fn push_entry(&self, entry: HistoryEntry) {
        let mut history = self.history.borrow_mut();
        history.truncate(self.index.get());
        history.push(Rc::new(entry));
        self.index.set(history.len());
    }

    pub(crate) fn clear(&self) {
        self.history.borrow_mut().clear();
        self.index.set(0);
    }

    fn apply_node_edit(&self, edit: &NodeEdit, index: usize, redo: bool) -> bool {
        let compatible = match edit.change {
            NodeChange::Attribute(AttributeField::PageName, _) => edit.node.is_page(),
            NodeChange::Attribute(AttributeField::SceneBackgroundColor | AttributeField::SceneCrop, _) => edit.node.is_scene(),
            NodeChange::Attribute(AttributeField::BackgroundPath | AttributeField::BackgroundEnabled | AttributeField::LabelKind | AttributeField::LabelText, _) =>
                edit.node.is_scene() || edit.node.is_mat() || edit.node.is_pmat(),
            _ => edit.node.is_mat() || edit.node.is_pmat(),
        };
        if !compatible {
            return false;
        }

        match &edit.change {
            NodeChange::Attribute(_, apply) => apply(&edit.node, redo),
            NodeChange::Text(change) => edit.node.set_mat_text(change.value(redo)),
            NodeChange::PosDim(change) => {
                let &(x, y, w, h) = change.value(redo);
                edit.node.set_mat_pos_dim(x, y, w, h);
            }
        }
        self.index.set(index);

        match &edit.change {
            NodeChange::Text(_) => {
                if let Some(view) = self.text_view.upgrade() {
                    view.refresh_text(&edit.node);
                }
            }
            NodeChange::Attribute(field, _) => {
                if let Some(view) = self.attribute_box.upgrade() {
                    view.refresh_attribute(&edit.node, *field);
                }
            }
            NodeChange::PosDim(_) => {
                if let Some(view) = self.attribute_box.upgrade() {
                    view.refresh_pos_dim(&edit.node);
                }
            }
        }
        true
    }

    // redraw_all //////////////////////////////////////////
    pub fn redraw_all(&self){
        let list_model= self.lv.borrow().as_ref().unwrap().as_ref().model().unwrap() // SelectionModel
            .downcast::<SingleSelection>().expect("SingleSelection")
            .model().unwrap() // TreeListModel
            .downcast::<TreeListModel>().expect("TreeListModel")
            .model();          // ListModel
        for i in 0..list_model.n_items() {
            list_model.items_changed(i, 1, 1);
        }
    }

    pub(crate) fn set_applied(&self, callback: impl Fn(&ScenarioNode, bool) + 'static) {
        *self.applied.borrow_mut() = Some(Box::new(callback));
    }

    fn report_applied(&self, node: Rc<ScenarioNode>, redo: bool) -> Rc<ScenarioNode> {
        if let Some(callback) = self.applied.borrow().as_ref() {
            callback(&node, redo);
        }
        node
    }

    // undo ////////////////////////////////////////////////
    pub fn undo(&self) -> Option<Rc<ScenarioNode>>{
        let index = self.index.get().checked_sub(1)?;
        let entry = self.history.borrow()[index].clone();
        let h = match entry.as_ref() {
            HistoryEntry::Node(edit) => return self.apply_node_edit(edit, index, false).then(|| self.report_applied(edit.node.clone(), false)),
            HistoryEntry::Tree(item) => item,
        };
        match h.ope.get() {
            Operation::Remove             => undo_remove(h),
            Operation::AddNeighbor        => undo_add_neighbor(h),
            Operation::AddChild           => undo_add_child(h),
            Operation::AddRoot            => undo_add_root(h),
            Operation::MvToParentNeighbor => undo_mv_to_parent_neighbor(h),
            Operation::MvToDestNeighbor   => undo_mv_to_dest_neighbor(h),
            Operation::MvToParentChild    => undo_mv_to_parent_child(h),
            Operation::MvToDestChild      => undo_mv_to_dest_child(h),
            Operation::MvToParent         => undo_mv_to_parent(h),
            _ => ()
        }

        self.index.set(index);
        self.redraw_all();
        self.notify_tree_changed();

        h.new_sno.as_ref().or(h.src.sno.as_ref())
            .map(|sno| self.report_applied(sno.get_node(), false))
    }
    // redo ////////////////////////////////////////////////
    pub fn redo(&self) -> Option<Rc<ScenarioNode>>{
        let index = self.index.get();
        let entry = self.history.borrow().get(index).cloned()?;
        let h = match entry.as_ref() {
            HistoryEntry::Node(edit) => return self.apply_node_edit(edit, index + 1, true).then(|| self.report_applied(edit.node.clone(), true)),
            HistoryEntry::Tree(item) => item,
        };
        match h.ope.get() {
            Operation::Remove             => redo_remove(h),
            Operation::AddNeighbor        => redo_add_neighbor(h),
            Operation::AddChild           => redo_add_child(h),
            Operation::AddRoot            => redo_add_root(h),
            Operation::MvToParentNeighbor => redo_mv_to_parent_neighbor(h),
            Operation::MvToDestNeighbor   => redo_mv_to_dest_neighbor(h),
            Operation::MvToParentChild    => redo_mv_to_parent_child(h),
            Operation::MvToDestChild      => redo_mv_to_dest_child(h),
            Operation::MvToParent         => redo_mv_to_parent(h),
            _ => ()
        }
        self.index.set(index + 1);

        self.redraw_all();
        self.notify_tree_changed();

        h.new_sno.as_ref().or(h.src.sno.as_ref())
            .map(|sno| self.report_applied(sno.get_node(), true))
    }
}
