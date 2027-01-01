pub mod tree_manipulate{
    use std::rc::Rc;
    use std::cell::Cell;
    use std::sync::atomic::{AtomicI32, Ordering};

    use gtk::glib::VariantTy;
    use gtk::gio::SimpleAction;
    use gtk::TreeListModel;
    use gtk::TreeListRow;
    use gtk::SingleSelection;
    use gtk::gio::ListStore;
    use gtk::gio;
    use gtk::prelude::*;

    use crate::isv2_button::Isv2Button;
    use crate::operation_history::Operation;
    use crate::operation_history::OperationHistory;
    use crate::operation_history::OperationHistoryItem;
    use crate::operation_history::TreeManipulationHandle;
    use crate::scenario_node::ScenarioNode;
    use crate::scenario_node::{Scene, Page, Mat, Ovimg};
    use crate::scenario_node;
    use crate::scenario_node_object::ScenarioNodeObject;
    use crate::scenario_node_object::add_child;
    use crate::scenario_node_object::add_neighbor;
    use crate::sno_list::get_parent_sno;
    use crate::sno_list::row_to_parent_row;
    use crate::sno_list::row_to_parent_store;
    use crate::tree_util::tree_manipulate;
    use crate::isv2_mediator::Isv2Mediator;
    use crate::scenario_node_object::remove_node;

    pub const ACT_TREE_NODE_ADD   : &str = "tree_node_add";
    #[derive(Debug, Clone, Copy)]
    pub enum ActTreeNodeAddCmd {
        Group, Scene,
        Page,  Mat,
        Ovimg, Pmat,
    }

    pub const ACT_TREE_NODE_RM     : &str = "tree_node_rm";

    // act_tree_mode_rm ////////////////////////////////////
    pub fn act_tree_node_rm(sel     : SingleSelection,
                            hist    : Rc<OperationHistory>,
                            mediator: Isv2Mediator
    ) -> SimpleAction{
        let act = SimpleAction::new(ACT_TREE_NODE_RM, None);
        act.connect_activate(move|_, _| {
            if let Ok(hdl) = singleselection_to_dest_member(&sel){
                let h= OperationHistoryItem::new_from_handle(Operation::Remove, hdl);
                hist.push(h.clone());
                remove_node(h.src.store.unwrap().as_ref(), h.src.sno.unwrap().as_ref());
                mediator.emit_by_name::<()>("sno-selected", &[&sel]);
            } else {
                println!("empty!");
            }
        });
        act
    }

    // act_tree_node_add ///////////////////////////////////
    pub fn act_tree_node_add(sel: SingleSelection, hist: Rc<OperationHistory>) -> SimpleAction{
        let act = SimpleAction::new(ACT_TREE_NODE_ADD, Some(&VariantTy::INT32));
        act.connect_activate(move|_act, val|{
            let val = val
                .expect("expect val")
                .get::<i32>()
                .expect("couldn't get i32 val");

            // prepare new node ////////////////////////////
            let new_node = ScenarioNodeObject::new_with_seq_id(0, tree_manipulate::gen_id());
            *new_node.get_node().value.borrow_mut() = {
                if      val == ActTreeNodeAddCmd::Group as i32 { scenario_node::Item::Group }
                else if val == ActTreeNodeAddCmd::Scene as i32 { scenario_node::Item::Scene(Scene::default()) }
                else if val == ActTreeNodeAddCmd::Page  as i32 { scenario_node::Item::Page(Page::default()) }
                else if val == ActTreeNodeAddCmd::Mat   as i32 { scenario_node::Item::Mat(Mat::default()) }
                else if val == ActTreeNodeAddCmd::Ovimg as i32 { scenario_node::Item::Ovimg(Ovimg::default()) }
                else if val == ActTreeNodeAddCmd::Pmat  as i32 { scenario_node::Item::Pmat(Mat::default()) }
                else { println!("(act_tree_node_add) unexpected condition"); return; }
            };
            let Some(selected) = sel.selected_item() else {
                if !ScenarioNode::can_be_neighbor_or_child_auto(
                    &scenario_node::Item::Group, &new_node.get_node().value.borrow(),
                ) {
                    return;
                }
                let root_store = sel.model().unwrap()
                    .downcast::<TreeListModel>().expect("TreeListModel")
                    .model().downcast::<ListStore>().expect("ListStore");
                root_store.insert(0, &new_node);
                hist.push(OperationHistoryItem::new_with_root_store(
                    Operation::AddRoot, &root_store, &new_node,
                ));
                return;
            };

            let sel_row = selected.downcast_ref::<TreeListRow>().expect("TreeListRow is expected");
            let sel_sno = sel_row.item().and_downcast::<ScenarioNodeObject>().expect("sno is expd");
            if !ScenarioNode::can_be_neighbor_or_child_auto(
                &sel_sno.get_node().value.borrow(), &new_node.get_node().value.borrow(),
            ) {
                return;
            }

            let ope_type;
            // sel_belong_row //////////////////////////////////
            fn sel_belong_row(sel_sno    : &ScenarioNodeObject,
                              sel        : &SingleSelection,
                              belong_func: &dyn Fn(&Rc<ScenarioNode>)->Option<Rc<ScenarioNode>> ) -> Result<(),()>{
                let target_s = {
                    if let Some(s) = belong_func(&sel_sno.get_node()) {s}
                    else {
                        println!("(AddNodeButton)unexpected condition {}:{}", file!(), line!());
                        return Err(()); }};
                let (_s, n) = tree_manipulate::search_row_with_sn_up_in_ssel(&sel,
                                                                             target_s,
                                                                             sel.selected());
                sel.set_selected(n); // selection is updated tempolary to create history handle
                Ok(())
            }

            ////////////////////////////////////////////////////
            // ope-sel conditions //////////////////////////////
            match *new_node.get_node().value.borrow() { // ope
                // ope:grp /////////////////////////////////////
                scenario_node::Item::Group => {
                    match *sel_sno.get_node().value.borrow() { // sel
                        scenario_node::Item::Group |
                        scenario_node::Item::Scene(_) => { // ope:grp, sel:grp,scn
                            ope_type = Operation::AddNeighbor;
                        },
                        scenario_node::Item::Page(_) |
                        scenario_node::Item::Pmat(_) |
                        scenario_node::Item::Mat(_)  |
                        scenario_node::Item::Ovimg(_) => { // ope:grp, sel:pg,pmt,mt,ovi
                            if let Ok(_) = sel_belong_row(&sel_sno, &sel, &ScenarioNode::get_belong_scene) {
                                ope_type = Operation::AddNeighbor; }
                            else {
                                return; }
                        },
                    };
                },
                // ope:scn /////////////////////////////////////
                scenario_node::Item::Scene(_) => {
                    match *sel_sno.get_node().value.borrow() { // sel
                        scenario_node::Item::Group => { // ope:scn, sel:grp
                            ope_type = Operation::AddChild;
                        },
                        scenario_node::Item::Scene(_) => { // ope:scn, sel:scn
                            ope_type = Operation::AddNeighbor;
                        },
                        scenario_node::Item::Page(_) |
                        scenario_node::Item::Pmat(_) |
                        scenario_node::Item::Mat(_)  |
                        scenario_node::Item::Ovimg(_) => { // ope:scn, sel:pg,pmt,mt,ovi
                            let target_s = {
                                if let Some(s) = ScenarioNode::get_belong_scene(&sel_sno.get_node()) {s}
                                else {
                                    println!("(AddNodeButton)unexpected condition {}:{}", file!(), line!());
                                    return; }};
                            let (_s, n) = tree_manipulate::search_row_with_sn_up_in_ssel(&sel,
                                                                                         target_s,
                                                                                         sel.selected());
                            sel.set_selected(n);
                            ope_type = Operation::AddNeighbor;
                        },
                    };
                },
                // ope:pg,pm ///////////////////////////////////
                scenario_node::Item::Page(_) |
                scenario_node::Item::Pmat(_) => {
                    match *sel_sno.get_node().value.borrow() { // sel
                        scenario_node::Item::Group => {
                            return;
                        },
                        scenario_node::Item::Scene(_) => {
                            ope_type = Operation::AddChild;
                        },
                        scenario_node::Item::Page(_) |
                        scenario_node::Item::Pmat(_) => {
                            ope_type = Operation::AddNeighbor;
                        },
                        scenario_node::Item::Mat(_) |
                        scenario_node::Item::Ovimg(_) => {
                            if sel_belong_row(&sel_sno, &sel, &ScenarioNode::get_belong_page).is_ok() ||
                                ScenarioNode::get_belong_scene(&sel_sno.get_node()).is_some(){
                                    ope_type = Operation::AddNeighbor;
                                } else {
                                    return;
                                }
                        },
                    };
                },
                // ope:mat,ovi /////////////////////////////////
                scenario_node::Item::Mat(_) |
                scenario_node::Item::Ovimg(_) => {
                    match *sel_sno.get_node().value.borrow() { // sel
                        scenario_node::Item::Group => {
                            return;
                        },
                        scenario_node::Item::Scene(_) => {
                            ope_type = Operation::AddChild;
                        },
                        scenario_node::Item::Page(_) => {
                            ope_type = Operation::AddChild;
                        },
                        scenario_node::Item::Pmat(_) => {
                            return;
                        },
                        scenario_node::Item::Mat(_) |
                        scenario_node::Item::Ovimg(_) => {
                            ope_type = Operation::AddNeighbor;
                        },
                    };
                },
            };

            // select kind of addition(child or neighbor_ //////
            let add_child_func = std::boxed::Box::new( |h: &TreeManipulationHandle, n: &ScenarioNodeObject|{
                add_child( h.sno.as_ref().unwrap().as_ref(),
                           n,
                           h.row.as_ref().unwrap().as_ref(),
                           h.store.as_ref().unwrap().as_ref()); } );
            let add_neighbor_func = std::boxed::Box::new( |h: &TreeManipulationHandle, n: &ScenarioNodeObject|{
                add_neighbor( h.sno.as_ref().unwrap().as_ref(),
                              n,
                              h.store.as_ref().unwrap().as_ref()); });
            let add_func : std::boxed::Box<dyn Fn(&TreeManipulationHandle, &ScenarioNodeObject)>;

            if ope_type == Operation::AddChild {
                add_func = add_child_func; }
            else {
                add_func = add_neighbor_func; }

            if let Ok(hdl) = singleselection_to_dest_member(&sel){
                add_func(&hdl, &new_node);

                let mut h= OperationHistoryItem::new_from_handle(ope_type, hdl); // error! must chose AddNeighbor or AddChild
                h.new_sno= Some( Rc::new(new_node.clone()) );

                hist.push(h);

                // update selection to select added node
                let (s, n) = tree_manipulate::search_row_with_sn_down_in_ssel(&sel,
                                                                              new_node.get_node().clone(),
                                                                              sel.selected());
                if s.is_some() { sel.set_selected(n); }
            } else {
                println!("(add_node_button) unexpected condition!");
            }
        });

        act
    }
    // singleselectino_to_dest_member ///////////////////////////////
    pub fn singleselection_to_dest_member(sel: &SingleSelection) ->
        Result<TreeManipulationHandle, &'static str> {

            if sel.selected_item().is_none() {
                return Err("not selected"); }

            let root_store= sel.model().unwrap() // TreeListModel
                .downcast::<TreeListModel>().expect("TreeListModel")
                .model()          // ListModel
                .downcast::<gio::ListStore>().expect("ListStore");

            let obj               = sel.selected_item().unwrap();
            let dest_row          = obj.downcast_ref::<TreeListRow>().expect("TreeListRow is expected");
            let dest_sno          = dest_row.item().and_downcast::<ScenarioNodeObject>().expect("sno is expd");
            let dest_store        = row_to_parent_store(dest_row, &root_store);

            let dest_parent_row   = row_to_parent_row(dest_row);
            let dest_parent_store = row_to_parent_store(&dest_parent_row, &root_store);
            let dest_parent_sno   = get_parent_sno(&dest_sno, &dest_parent_row, &dest_store);

            let hdl = TreeManipulationHandle{
                bt           : dest_sno.get_bt().into(),
                row          : Some(dest_row.clone().into()),
                sno          : Some(dest_sno.into()),
                store        : Some(dest_store.clone().into()),
                depth        : Cell::new(dest_row.depth()),
                size         : Cell::new(dest_store.n_items()),
                parent_row   : Some(dest_parent_row.clone().into()),
                parent_sno   : Some(dest_parent_sno.into()),
                parent_store : Some(dest_parent_store.into()),
            };
            Ok( hdl )
        }
    // isv2button_to_dest_member ///////////////////////////////
    pub fn isv2button_to_dest_member4(b: &Isv2Button) ->
        Result<TreeManipulationHandle, &'static str> {
            singleselection_to_dest_member( &b.get_selection() )
        }
    // search_sn_upward ////////////////////////////////////////
    pub fn search_row_with_sn_up_in_ssel(single_selection : &SingleSelection,
                                         sn               : Rc<ScenarioNode>,
                                         mut from_n       : u32) -> (Option<TreeListRow>, u32) {
        loop {
            let row      = single_selection.item(from_n).unwrap().downcast::<TreeListRow>().expect("row");
            let dest_sno = row.item().and_downcast::<ScenarioNodeObject>().expect("sno is expd");
            if Rc::ptr_eq( &dest_sno.get_node(), &sn ) {
                return (Some(row.clone()), from_n); }
            if from_n == 0 { return (None, from_n); }
            from_n -= 1;
        }
    }
    // search_sn_downward //////////////////////////////////////
    pub fn search_row_with_sn_down_in_ssel(single_selection : &SingleSelection,
                                           sn               : Rc<ScenarioNode>,
                                           mut from_n       : u32) -> (Option<TreeListRow>, u32) {
        loop {
            let row      = single_selection.item(from_n).unwrap().downcast::<TreeListRow>().expect("row");
            let dest_sno = row.item().and_downcast::<ScenarioNodeObject>().expect("sno is expd");
            if Rc::ptr_eq( &dest_sno.get_node(), &sn ) {
                return (Some(row.clone()), from_n); }
            if (from_n as i32) == ((single_selection.n_items() as i32) - 1) { return (None, from_n); }
            from_n += 1;
        }
    }
    // gen_id /////////////////////////////////////////////////
    pub fn gen_id() -> i32 {
        static COUNT: AtomicI32 = AtomicI32::new(1000);
        COUNT.fetch_add(1, Ordering::SeqCst)
    }
    // append_neighbors ////////////////////////////////////////
    pub fn append_neighbors(model: &ListStore, sn: Rc<ScenarioNode>, seq: i32){
        let obj= ScenarioNodeObject::new_from(sn.clone());
        obj.set_seq(seq);
        model.append( &obj );
        // println!("(append_neighbors) sn: {}, seq:{}", sn, seq);
        if let Some(nbr) = (*sn.neighbor.borrow_mut()).as_ref(){
            append_neighbors(model, nbr.clone(), seq+1);
        }
    }


    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        #[ignore = "requires a GTK display"]
        fn first_root_addition_undoes_and_redoes_in_the_visible_tree() {
            gtk::test_synced(|| {
                for root_kind in [ActTreeNodeAddCmd::Group, ActTreeNodeAddCmd::Scene] {
                    let root = ListStore::new::<ScenarioNodeObject>();
                    let tree = TreeListModel::new(root.clone(), false, true, crate::my_creator);
                    let selection = SingleSelection::new(Some(tree));
                    let list = gtk::ListView::new(
                        Some(selection.clone()), None::<gtk::ListItemFactory>,
                    );
                    let history = Rc::new(OperationHistory::new(list));
                    let add = act_tree_node_add(selection.clone(), history.clone());

                    add.activate(Some(&(ActTreeNodeAddCmd::Mat as i32).to_variant()));
                    assert_eq!(selection.n_items(), 0);
                    assert!(history.undo().is_none());

                    add.activate(Some(&(root_kind as i32).to_variant()));
                    assert_eq!(root.n_items(), 1);
                    assert_eq!(selection.n_items(), 1);
                    let node = root.item(0).and_downcast::<ScenarioNodeObject>().unwrap().get_node();
                    assert!(Rc::ptr_eq(&history.undo().unwrap(), &node));
                    assert_eq!(root.n_items(), 0);
                    assert_eq!(selection.n_items(), 0);
                    assert!(history.undo().is_none());

                    assert!(Rc::ptr_eq(&history.redo().unwrap(), &node));
                    assert_eq!(root.n_items(), 1);
                    assert_eq!(selection.n_items(), 1);
                    let restored = root.item(0).and_downcast::<ScenarioNodeObject>().unwrap().get_node();
                    assert!(Rc::ptr_eq(&restored, &node));
                    assert!(history.redo().is_none());
                }
            });
        }
    }
}
