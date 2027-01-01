mod imp;

use std::cell::Cell;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gio::Cancellable;
use glib::Object;
use glib::clone;
use glib::closure_local;
use glib::object::WeakRef;
use glib::signal::Propagation;
use glib::subclass::types::ObjectSubclassIsExt;
use gtk::Button;
use gtk::CheckButton;
use gtk::ColorDialog;
use gtk::DrawingArea;
use gtk::DropDown;
use gtk::EntryBuffer;
use gtk::EventControllerKey;
use gtk::EventControllerMotion;
use gtk::FileDialog;
use gtk::FileFilter;
use gtk::FontDialog;
use gtk::FontDialogButton;
use gtk::GestureClick;
use gtk::ListItem;
use gtk::Root;
use gtk::SignalListItemFactory;
use gtk::SingleSelection;
use gtk::StringObject;
use gtk::Window;
use gtk::cairo::Context;
use gtk::gdk::RGBA;
use gtk::gdk::Rectangle;
use gtk::gdk_pixbuf::InterpType;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::gio;
use gtk::glib;
use gtk::pango::FontDescription;
use gtk::pango;
use gtk::prelude::*;
use gtk::{Label, Entry, Box, Widget, Orientation, Align};

use crate::drawing_util::util;
use crate::isv2_mediator::Isv2Mediator;
use crate::isv2_parameter::Isv2Parameter;
use crate::operation_history::{AttributeField, MatPosDim, OperationHistory};
use crate::scenario_node::{LabelType, ScenarioNode};
use crate::scenario_node;
use crate::scenario_node_object::ScenarioNodeObject;
use crate::sno_list::selection_to_sno;

glib::wrapper! {
    pub struct ScenarioNodeAttributeBox(ObjectSubclass<imp::ScenarioNodeAttributeBox>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

// set_css_grayout /////////////////////////////////////////
fn set_css_grayout(list: Vec<impl IsA<Widget>>, enable: bool) {
    if enable{
        let _ = list.iter().map(|w| { w.add_css_class("label_ref_gray_out"); }).collect::<Vec<_>>(); }
    else{
        let _ = list.iter().map(|w| { w.remove_css_class("label_ref_gray_out")}).collect::<Vec<_>>(); }
}
// format_rgba /////////////////////////////////////////////
fn format_rgba_str(rgba: RGBA) -> String{
    let colors:Vec<f32> = vec![ rgba.red(), rgba.green(), rgba.blue(), rgba.alpha() ];
    let colors:Vec<_> = colors.iter().map(|a|{ (a * 255.0) as u32 }).collect();
    let colors:Vec<_> = colors.iter().map(|a|{ format!("{:0>2x?}",a) }).collect();
    let colors = "#".to_owned() + &colors.concat();
    colors
}
fn format_color(rgba: &[u32]) -> String {
    format!("#{}", rgba.iter().map(|v| format!("{v:02x}")).collect::<String>())
}

// Isv2ColorBox ////////////////////////////////////////////
struct Isv2ColorBox{
    pub color_box   : Box,
    pub color_label : Label,
    pub color_entry : Entry
}
impl Isv2ColorBox {
    // build ///////////////////////////////////////////////
    pub fn build<F> (root           : Root,
                     capt_label     : &str,
                     sno            : ScenarioNodeObject,
                     ini_col        : &Vec<u32>,
                     sno_update_func: F)  -> Self
    where F: Fn(ScenarioNodeObject, Vec<u32>) + 'static {
        // color ///////////////////////////////////////////////
        let ini_col = format_color(ini_col);
        let color_box    = Box::builder().orientation(Orientation::Horizontal).build();
        let color_label  = Label::new(Some(capt_label));
        let color_entry  = Entry::builder()
            .width_chars(9)
            .buffer(&EntryBuffer::new(Some(ini_col.clone())))
            .build();
        let color_button = Button::builder().css_classes(vec!["isv2_button"]).build();
        let color_dialog = ColorDialog::builder()
            .modal(true)
            .title("chose mat color")
            .with_alpha(true)
            .build();
        let color_preview = DrawingArea::builder().build();
        color_preview.set_draw_func(clone!( @strong color_entry,
                                            @strong color_button => move |_p, cr, _w, _h|{
            let pad = 2.0;
            if let Ok(rgba) = RGBA::parse( color_entry.text() ){
                cr.set_source_rgba(rgba.red() as f64, rgba.green() as f64, rgba.blue() as f64, rgba.alpha() as f64);
                cr.rectangle(pad, pad, color_button.height() as f64 - pad, color_button.width() as f64 - pad);
                cr.fill().expect("fill color box button in Isv2ColorBox");
            }
        }));
        color_button.set_child(Some(&color_preview));
        // color button action /////////////////////////////////
        color_button.connect_clicked(
            clone! (@weak   color_entry,
                    @weak   root,
                    @strong color_dialog,
                    @strong color_button => move |_b| {
                let root_win = root.downcast_ref::<Window>().unwrap();
                let rgba = match RGBA::parse(color_entry.text()) {
                    Ok(c) => Some(c),
                    Err(_) => None
                };
                color_dialog.choose_rgba(Some(root_win),
                                         rgba.as_ref(),
                                         None::<&Cancellable>,
                                         clone!(@weak color_entry => move |res|{
                                             match res {
                                                 Ok(r)  => color_entry.set_text( &format_rgba_str(r) ),
                                                 Err(_) => () /* do nothing */
                                             }
                                         }));
            })
        );
        // color entry callback ////////////////////////////////
        color_entry.connect_changed(clone!(@strong sno, @weak color_preview => move |entry| {
            if let Ok(rgba) = RGBA::parse(entry.text()) {
                color_preview.queue_draw();
                let colors = [rgba.red(), rgba.green(), rgba.blue(), rgba.alpha()]
                    .into_iter().map(|value| (value * 255.0) as u32).collect();
                sno_update_func(sno.clone(), colors);
            }
        }));

        color_box.append(&color_label);
        color_box.append(&color_entry);
        color_box.append(&color_button);

        let obj = Self{ color_box,
                        color_label,
                        color_entry };

        if sno.get_node().get_label_type() == Some(LabelType::Ref) ||
           sno.get_node().get_label_type() == Some(LabelType::RefNoRect) {
            set_css_grayout(vec![obj.color_label.clone().upcast::<Widget>(),
                                 obj.color_entry.clone().upcast::<Widget>() ],
                            true);
        }

        obj
    }
    pub fn get_box(&self) -> Box { self.color_box.clone() }
}
// dropdown_key_controller /////////////////////////////////
fn dropdown_key_controller(dropdown: DropDown) -> EventControllerKey{
    let kctrl = EventControllerKey::new();
    kctrl.connect_key_pressed(
        clone!(@strong dropdown => move|_ctrl, key, _code, _state|{
            let selected_pos = dropdown.selected() as i32;
            let mut prop = Propagation::Stop;
            let selected_pos_new:i32 = match key.name().unwrap().as_str() {
                "Up"   => selected_pos - 1,
                "Down" => selected_pos + 1,
                "Home" => 0,
                "End"  => (dropdown.model().unwrap().n_items() as i32) - 1,
                _      => {prop = Propagation::Proceed;  -1}
            };
            if (0 <= selected_pos_new) && (selected_pos_new < (dropdown.model().unwrap().n_items() as i32)){
                dropdown.set_selected( selected_pos_new as u32);
            }
            prop
        }));
    kctrl
}
// weight_select_box ///////////////////////////////////////
fn font_weight_select_box(
    sno: ScenarioNodeObject,
    update: impl Fn(String) + 'static,
) -> (Box, DropDown) {
    let weight_box        = Box::builder().orientation(Orientation::Horizontal).build();
    let weight_dd_factory = SignalListItemFactory::new();
    let weight_type_store = gio::ListStore::with_type( StringObject::static_type() );
    let weight_label      = Label::new(Some("font weight"));

    let mut i = 0;
    for w_s_tpl in util::StrumWeight::variants(){
        weight_type_store.insert(i, &StringObject::new( w_s_tpl.1 )); // w.0:enum, w.1:String
        i+= 1;
    }
    let weight_dd = DropDown::builder().model(&weight_type_store).factory(&weight_dd_factory).build();
    weight_dd_factory.connect_setup(move |_, list_item|{
        let label = Label::builder().halign(Align::Start).build();
        list_item
            .downcast_ref::<ListItem>()
            .expect("Needs to be ListItem")
            .set_child(Some(&label));
    });
    weight_dd_factory.connect_bind(move |_, list_item| {
        let list_item = list_item.downcast_ref::<ListItem>().expect("list item");
        let label     = list_item.child().and_downcast::<Label>().expect("label");
        let item      = list_item.item().and_downcast::<StringObject>().expect("string object");
        label.set_label(&item.string());
    });
    weight_dd.set_factory(Some(&weight_dd_factory));

    select_font_weight(&weight_dd, &sno.get_node().get_mat_font_weight().unwrap());
    weight_dd.connect_selected_notify(move |dd| {
        if let Some(value) = dd.selected_item().and_downcast::<StringObject>() {
            update(value.string().to_string());
        }
    });
    // key controller
    let kctrl = dropdown_key_controller(weight_dd.clone());
    weight_dd.add_controller(kctrl);

    weight_box.append(&weight_label);
    weight_box.append(&weight_dd);

    if sno.get_node().get_label_type() == Some(LabelType::Ref) ||
       sno.get_node().get_label_type() == Some(LabelType::RefNoRect) {
           set_css_grayout(vec![weight_label.clone().upcast::<Widget>(),
                                weight_dd.first_child().unwrap().clone().upcast::<Widget>() ],
                           true);
       }

    (weight_box, weight_dd)
}
// label_type_select_box ///////////////////////////////////
fn label_type_select_box(sno              : ScenarioNodeObject,
                         gray_list        : Vec<impl IsA<Widget>>,
                         gray_list_posdim : Vec<impl IsA<Widget>>,
                         store            : gio::ListStore,
                         mediator         : WeakRef<Object>,
                         mediator_msg     : String) -> (Box, Widget) {
    let label_box        = Box::builder().orientation(Orientation::Horizontal).build();
    let label_dd_factory = SignalListItemFactory::new();
    let label_type_store = gio::ListStore::with_type( StringObject::static_type() );
    let label_label      = Label::new(Some("label type"));
    label_type_store.insert(0, &StringObject::new( LabelType::None.pretty_format()      ));
    label_type_store.insert(1, &StringObject::new( LabelType::Def.pretty_format()       ));
    label_type_store.insert(2, &StringObject::new( LabelType::Ref.pretty_format()       ));
    label_type_store.insert(3, &StringObject::new( LabelType::RefNoRect.pretty_format() ));
    let label_dd = DropDown::builder().model(&label_type_store).factory(&label_dd_factory).build();
    label_dd_factory.connect_setup(move |_, list_item|{
        let label = Label::new(None);
        list_item
            .downcast_ref::<ListItem>()
            .expect("Needs to be ListItem")
            .set_child(Some(&label));
    });
    label_dd_factory.connect_bind(move |_, list_item| {
        let list_item = list_item.downcast_ref::<ListItem>().expect("list item");
        let label     = list_item.child().and_downcast::<Label>().expect("label");
        let item      = list_item.item().and_downcast::<StringObject>().expect("string object");
        label.set_label(&item.string());
    });
    label_dd.set_factory(Some(&label_dd_factory));

    // select default label type by sno
    for i in 0..label_type_store.n_items() {
        let s = label_type_store.item(i).and_downcast::<StringObject>().expect("string object");
        if &s.string() == sno.get_node().get_label_type().unwrap().pretty_format() {
            label_dd.set_selected(i);
        }
    }
    // selected_notify
    let gray_list = Rc::new(gray_list);
    label_dd.connect_selected_notify( clone!( @strong gray_list,
                                              @weak   sno,
                                              @weak   store,
                                              @strong mediator,
                                              @strong mediator_msg => move |dd|{
                                                  let item = dd.selected_item().unwrap();
                                                  let s = item.downcast_ref::<StringObject>().expect("string_object");
                                                  if LabelType::from( &s.string() ) == LabelType::Ref {
                                                      set_css_grayout(gray_list_posdim.to_vec(), true);
                                                      set_css_grayout(gray_list.to_vec(),        true); }
                                                  else if LabelType::from( &s.string() ) == LabelType::RefNoRect{
                                                      set_css_grayout(gray_list_posdim.to_vec(), false);
                                                      set_css_grayout(gray_list.to_vec(),        true); }
                                                  else {
                                                      set_css_grayout(gray_list_posdim.to_vec(), false);
                                                      set_css_grayout(gray_list.to_vec(),        false);
                                                  }
                                                  sno.get_node().set_label_type( LabelType::from( &s.string() ) );
                                                  store.items_changed(sno.get_seq() as u32, 1, 1);
                                                  mediator.upgrade().unwrap().emit_by_name::<()>(&mediator_msg, &[&sno]);
                                              }));
    // key controller
    let kctrl = dropdown_key_controller(label_dd.clone());
    label_dd.add_controller(kctrl);

    let label_entry  = Entry::builder()
         .buffer(&EntryBuffer::new( sno.get_node().get_label() ))
         .build();
    label_entry.connect_changed( clone!( @weak sno,
                                         @weak store,
                                         @strong mediator => move |entry|{
                                             sno.get_node().set_label( Some( entry.text().to_string() ) );
                                             store.items_changed(sno.get_seq() as u32, 1, 1);
                                             mediator.upgrade().unwrap().emit_by_name::<()>(&mediator_msg, &[&sno]);
                                         }));

    label_box.append(&label_label);
    label_box.append(&label_dd);
    label_box.append(&label_entry);

    (label_box, label_entry.upcast::<Widget>())
}
fn format_pos_dim((x, y, w, h): MatPosDim) -> String {
    format!("{x},{y},{w},{h}")
}

// mat_pos_dim_box /////////////////////////////////////////
struct Isv2PosDimBox{
    pub posdim_box   : Box,
    pub posdim_label : Label,
    pub posdim_entry : Entry
}
impl Isv2PosDimBox{
    pub fn build(b: &ScenarioNodeAttributeBox, sno: ScenarioNodeObject) -> Self {
        let posdim_box = Box::builder().orientation(Orientation::Horizontal).build();
        let posdim_label = Label::new(Some("x,y,w,h"));
        let posdim_str = format_pos_dim(sno.get_node().get_mat_pos_dim().unwrap());
        let posdim_entry = Entry::builder().buffer(&EntryBuffer::new(Some(posdim_str))).build();
        posdim_entry.connect_changed(clone!(@weak b, @strong sno => move |entry| {
            if b.imp().syncing_pos_dim.get() || b.imp().mat_posdim_entry.upgrade().as_ref() != Some(entry) {
                return;
            }
            let text = entry.text();
            let fields: Vec<_> = text.split(',').collect();
            let [x, y, w, h] = fields.as_slice() else { return; };
            let (Ok(x), Ok(y), Ok(w), Ok(h)) = (x.parse(), y.parse(), w.parse(), h.parse()) else {
                return;
            };
            let node = sno.get_node();
            let Some(before) = node.get_mat_pos_dim() else { return; };
            let after = (x, y, w, h);
            if before == after {
                return;
            }
            node.set_mat_pos_dim(x, y, w, h);
            if let Some(history) = b.imp().history.borrow().as_ref() {
                history.push_pos_dim(node, before, after);
            }
            b.redraw_previews();
        }));
        b.imp().mat_posdim_entry.set(Some(&posdim_entry));

        posdim_box.append(&posdim_label);
        posdim_box.append(&posdim_entry);

        if sno.get_node().get_label_type() == Some(LabelType::Ref){
            set_css_grayout(vec![posdim_label.clone().upcast::<Widget>(),
                                 posdim_entry.clone().upcast::<Widget>() ],
                            true);
        }

        Self{ posdim_box,
              posdim_label,
              posdim_entry }
    }
    pub fn get_box(&self) -> Box { self.posdim_box.clone() }
}
fn select_font_weight(dropdown: &DropDown, weight: &str) {
    let model = dropdown.model().unwrap();
    let index = (0..model.n_items()).find(|&index| {
        model.item(index).and_downcast::<StringObject>()
            .is_some_and(|item| item.string() == weight)
    });
    dropdown.set_selected(index.unwrap_or(gtk::INVALID_LIST_POSITION));
}

fn format_font((family, size): (String, i32)) -> FontDescription {
    let mut description = FontDescription::new();
    description.set_family(&family);
    description.set_size(size * pango::SCALE);
    description
}

fn get_font(node: &ScenarioNode) -> Option<(String, i32)> {
    Some((node.get_mat_font_family()?, node.get_mat_font_size()?))
}

fn set_font(node: &ScenarioNode, (family, size): (String, i32)) {
    node.set_mat_font_family(&family);
    node.set_mat_font_size(size);
}

fn appearance_entry<T: Clone + PartialEq + 'static>(
    b: &ScenarioNodeAttributeBox,
    sno: &ScenarioNodeObject,
    label: &str,
    field: AttributeField,
    get: fn(&ScenarioNode) -> Option<T>,
    set: fn(&ScenarioNode, T),
    parse: impl Fn(&str) -> Option<T> + 'static,
    format: impl Fn(T) -> String + 'static,
) -> (Box, Label, Entry) {
    let row = Box::builder().orientation(Orientation::Horizontal).build();
    let label = Label::new(Some(label));
    let entry = Entry::builder().text(format(get(&sno.get_node()).unwrap())).build();
    let update = b.attribute_editor(sno, field, get, set);
    entry.connect_changed(move |entry| {
        if let Some(value) = parse(entry.text().as_str()) {
            update(value);
        }
    });
    b.watch_attribute(field, get, &entry, move |entry, value| {
        entry.set_text(&format(value));
    });
    if matches!(sno.get_node().get_label_type(), Some(LabelType::Ref | LabelType::RefNoRect)) {
        set_css_grayout(vec![label.clone().upcast::<Widget>(), entry.clone().upcast()], true);
    }
    row.append(&label);
    row.append(&entry);
    (row, label, entry)
}

fn attribute_color(
    b: &ScenarioNodeAttributeBox,
    root: &Root,
    sno: &ScenarioNodeObject,
    label: &str,
    field: AttributeField,
    get: fn(&ScenarioNode) -> Option<Vec<u32>>,
    set: fn(&ScenarioNode, Vec<u32>),
) -> Isv2ColorBox {
    let update = b.attribute_editor(sno, field, get, set);
    let color = Isv2ColorBox::build(root.clone(), label, sno.clone(),
        &get(&sno.get_node()).unwrap(), move |_, value| update(value));
    b.watch_attribute(field, get, &color.color_entry, |entry, value| {
        entry.set_text(&format_color(&value));
    });
    color
}

// build_mat_attribute_box ////////////////////////////////
fn build_mat_attribute_box(b         : &ScenarioNodeAttributeBox,
                           root      : Root,
                           mediator  : WeakRef<Object>,
                           store     : gio::ListStore,
                           sno       : ScenarioNodeObject,
                           temp_box  : &Box,
                           parameter : Isv2Parameter) -> Widget{
    // name ////////////////////////////////////////////////
    /*
    let name_box = Box::builder().orientation(Orientation::Horizontal).build();
    let name_label = Label::new(Some("name"));
    let name_entry = Entry::builder().build();
    name_box.append(&name_label);
    name_box.append(&name_entry);
    */

    // bgimg ///////////////////////////////////////////////
    let bgimg_box = Isv2FileDialogBox::build(b, &root, &sno, &parameter);

    use AttributeField::*;
    let color_box = attribute_color(b, &root, &sno, "mat color", Color,
        ScenarioNode::get_mat_rgba, ScenarioNode::set_mat_rgba);
    let posdim_box = Isv2PosDimBox::build(b, sno.clone());
    let (text_pos_box, text_pos_label, text_pos_entry) = appearance_entry(
        b, &sno, "text pos from top left(x,y)", TextPosition,
        ScenarioNode::get_mat_text_pos, |node, (x, y)| node.set_mat_text_pos(x, y),
        |text| {
            let (x, y) = text.split_once(',')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        },
        |(x, y)| format!("{x},{y}"),
    );
    let (round_box, round_label, round_entry) = appearance_entry(
        b, &sno, "round", Round, ScenarioNode::get_mat_r, ScenarioNode::set_mat_r,
        |text| text.parse().ok(), |value| value.to_string(),
    );

    let font_dialog_button = FontDialogButton::builder()
        .font_desc(&format_font(get_font(&sno.get_node()).unwrap()))
        .dialog(&FontDialog::builder().modal(true).build())
        .build();
    if matches!(sno.get_node().get_label_type(), Some(LabelType::Ref | LabelType::RefNoRect)) {
        font_dialog_button.first_child().unwrap().add_css_class("label_ref_gray_out");
    }
    let update_font = b.attribute_editor(&sno, Font, get_font, set_font);
    font_dialog_button.connect_font_desc_notify(move |button| {
        if let Some(desc) = button.font_desc() {
            if let Some(family) = desc.family() {
                update_font((family.to_string(), desc.size() / pango::SCALE));
            }
        }
    });
    b.watch_attribute(Font, get_font, &font_dialog_button, |button, font| {
        button.set_font_desc(&format_font(font));
    });

    let font_color_box = attribute_color(b, &root, &sno, "font color", FontColor,
        ScenarioNode::get_mat_font_rgba, ScenarioNode::set_mat_font_rgba);
    let update_weight = b.attribute_editor(&sno, FontWeight,
        ScenarioNode::get_mat_font_weight, ScenarioNode::set_mat_font_weight);
    let (font_weight_box, weight_dropdown) = font_weight_select_box(sno.clone(), update_weight);
    b.watch_attribute(FontWeight, ScenarioNode::get_mat_font_weight, &weight_dropdown,
        |dropdown, weight| select_font_weight(dropdown, &weight));
    let font_color_box_2 = attribute_color(b, &root, &sno, "font stroke", StrokeColor,
        ScenarioNode::get_mat_font_rgba_2, ScenarioNode::set_mat_font_rgba_2);
    let (outl_box, outl_label, outl_entry) = appearance_entry(
        b, &sno, "font outline", StrokeWidth,
        ScenarioNode::get_mat_font_outl_2, ScenarioNode::set_mat_font_outl_2,
        |text| text.parse::<f64>().ok().filter(|value| value.is_finite()),
        |value| value.to_string(),
    );
    let (lspacing_box, lspacing_label, lspacing_entry) = appearance_entry(
        b, &sno, "line spacing", LineSpacing,
        ScenarioNode::get_mat_line_spacing, ScenarioNode::set_mat_line_spacing,
        |text| text.parse::<f32>().ok().filter(|value| value.is_finite()),
        |value| value.to_string(),
    );

    let vertical_box = Box::builder().orientation(Orientation::Horizontal).build();
    let vertical_label = Label::new(Some("vertical writing"));
    let vertical_check = CheckButton::builder().active(sno.get_node().get_mat_vertical().unwrap()).build();
    vertical_box.append(&vertical_label);
    vertical_box.append(&vertical_check);
    let update_vertical = b.attribute_editor(&sno, Vertical,
        ScenarioNode::get_mat_vertical, ScenarioNode::set_mat_vertical);
    vertical_check.connect_toggled(move |check| update_vertical(check.is_active()));
    b.watch_attribute(Vertical, ScenarioNode::get_mat_vertical, &vertical_check,
        |check, value| check.set_active(value));
    if matches!(sno.get_node().get_label_type(), Some(LabelType::Ref | LabelType::RefNoRect)) {
        set_css_grayout(vec![vertical_label.clone().upcast::<Widget>()], true);
    }
    // label ///////////////////////////////////////////////
    let gray_list = vec![bgimg_box.file_dialog_label.upcast_ref::<Widget>().clone(),
                         bgimg_box.file_dialog_entry.upcast_ref::<Widget>().clone(),
                         bgimg_box.enable_check.upcast_ref::<Widget>().clone(),
                         round_label.upcast_ref::<Widget>().clone(),
                         round_entry.upcast_ref::<Widget>().clone(),
                         color_box.color_label.upcast_ref::<Widget>().clone(),
                         color_box.color_entry.upcast_ref::<Widget>().clone(),
                         font_dialog_button.first_child().unwrap().upcast_ref::<Widget>().clone(),
                         font_color_box.color_label.upcast_ref::<Widget>().clone(),
                         font_color_box.color_entry.upcast_ref::<Widget>().clone(),
                         font_color_box_2.color_label.upcast_ref::<Widget>().clone(),
                         font_color_box_2.color_entry.upcast_ref::<Widget>().clone(),
                         outl_label.upcast_ref::<Widget>().clone(),
                         outl_entry.upcast_ref::<Widget>().clone(),
                         lspacing_label.upcast_ref::<Widget>().clone(),
                         lspacing_entry.upcast_ref::<Widget>().clone(),
                         vertical_label.upcast_ref::<Widget>().clone(),
                         text_pos_label.upcast_ref::<Widget>().clone(),
                         text_pos_entry.upcast_ref::<Widget>().clone()];
    let gray_list_posdim = vec![posdim_box.posdim_label.upcast_ref::<Widget>().clone(),
                                posdim_box.posdim_entry.upcast_ref::<Widget>().clone()];

    let (label_box, focus_tag) = label_type_select_box(sno.clone(),
                                                       gray_list,
                                                       gray_list_posdim,
                                                       store.clone(),
                                                       mediator.clone(),
                                                       "mat-attribute-changed".to_string());

    // apply to temp_box
    //temp_box.append(&name_box);
    temp_box.append(&bgimg_box.file_dialog_box);
    temp_box.append(&color_box.get_box());
    temp_box.append(&label_box);
    temp_box.append(&posdim_box.get_box());
    temp_box.append(&round_box);
    temp_box.append(&text_pos_box);
    temp_box.append(&font_dialog_button);
    temp_box.append(&font_color_box.get_box());
    temp_box.append(&font_weight_box);
    temp_box.append(&font_color_box_2.get_box());
    temp_box.append(&outl_box);
    temp_box.append(&lspacing_box);
    temp_box.append(&vertical_box);

    focus_tag
}
// Isv2FileDialogBox ///////////////////////////////////////
struct Isv2FileDialogBox{
    pub file_dialog_box    : Box,
    pub file_dialog_label  : Label,
    pub file_dialog_entry  : Entry,
    pub enable_check       : CheckButton,
}
impl Isv2FileDialogBox {
    fn build(
        attributes: &ScenarioNodeAttributeBox,
        root: &Root,
        sno: &ScenarioNodeObject,
        parameter: &Isv2Parameter,
    ) -> Self {
        let file_dialog_box = Box::builder().orientation(Orientation::Horizontal).build();
        let file_dialog_label = Label::new(Some("bg img"));
        let file_dialog = FileDialog::builder().modal(true).build();
        set_file_dialog_initial_path(&file_dialog, sno, parameter);
        let file_filter = FileFilter::new();
        file_filter.add_pixbuf_formats();
        file_filter.set_name(Some("image"));
        let model = gio::ListStore::with_type(FileFilter::static_type());
        model.append(&file_filter);
        file_dialog.set_filters(Some(&model));
        file_dialog.set_default_filter(Some(&file_filter)); // https://gitlab.gnome.org/GNOME/gtk/-/issues/6071

        let file_dialog_entry = Entry::builder().editable(false).hexpand(true).build();
        file_dialog_entry.add_css_class("uneditable");
        let show_path = |entry: &Entry, path: Option<PathBuf>| {
            entry.set_text(&path.as_deref().map(|path| path.to_string_lossy()).unwrap_or_default());
        };
        show_path(&file_dialog_entry, sno.get_node().get_bgimg());
        attributes.watch_attribute(
            AttributeField::BackgroundPath, ScenarioNode::get_background_path,
            &file_dialog_entry, show_path,
        );

        let file_dialog_button = Button::with_label("...");
        file_dialog_button.add_css_class("isv2_button");
        let update_path = Rc::new(attributes.background_path_editor(sno, parameter));
        file_dialog_button.connect_clicked(clone!(@weak root, @weak file_dialog_entry => move |_| {
            let root_win = root.downcast_ref::<Window>().unwrap();
            file_dialog.open(
                Some(root_win),
                None::<&Cancellable>,
                clone!(@weak file_dialog_entry, @strong update_path => move |result| {
                    if let Some(path) = result.ok().and_then(|file| file.path()) {
                        update_path(Some(path.clone()));
                        show_path(&file_dialog_entry, Some(path));
                    }
                }),
            );
        }));

        let enable_check = CheckButton::builder()
            .active(sno.get_node().get_background_enabled().unwrap())
            .build();
        let update_enabled = attributes.attribute_editor(
            sno, AttributeField::BackgroundEnabled,
            ScenarioNode::get_background_enabled, ScenarioNode::set_background_enabled,
        );
        enable_check.connect_toggled(move |check| update_enabled(check.is_active()));
        attributes.watch_attribute(
            AttributeField::BackgroundEnabled, ScenarioNode::get_background_enabled,
            &enable_check, |check, enabled| check.set_active(enabled),
        );

        file_dialog_box.append(&file_dialog_label);
        file_dialog_box.append(&enable_check);
        file_dialog_box.append(&file_dialog_entry);
        file_dialog_box.append(&file_dialog_button);

        Self{
            file_dialog_box,
            file_dialog_label,
            file_dialog_entry,
            enable_check,
        }
    }
}
// Isv2CropWindow //////////////////////////////////////////
struct Isv2CropWindow{
    pub win            : Window,
    pub vbox           : Box,
    pub button_box     : Box,
    pub ok_button      : Button,
    pub cancel_button  : Button,
    pub cursor         : Rc<RefCell<util::CursorState>>,
    pub crop_temp_rect : Rc<RefCell<Rectangle>>,
    pub pbuf           : RefCell<Option<Pixbuf>>,
    pub scale_pbuf     : RefCell<Option<Pixbuf>>,
    pub area           : DrawingArea,
    pub transforming   : Cell<bool>,
    pub crop_begin_pos : Cell<(i32, i32)>,
    pub crop_orig_pos  : Cell<(i32, i32)>,
}
impl Isv2CropWindow {
    // crop_win_area_draw ///////////////////////////////
    fn crop_win_area_draw(rect: Rc<RefCell<Rectangle>>,
                          pbuf: Option<Pixbuf>) -> impl FnMut(&DrawingArea, &Context, i32, i32) + 'static{
        move |area, cr, _w, _h|{
            // draw pixbuf
            let pbuf = if let Some(ref p) = pbuf { p.clone() } else { return; };
            let (scale, dst_w, dst_h, ofst_x, ofst_y) =
                util::get_scale_offset(pbuf.width(), pbuf.height(),
                                       area.width(), area.height());
            cr.scale(scale, scale);
            cr.set_source_pixbuf(&pbuf,
                                 ofst_x as f64 / scale, ofst_y as f64 / scale);
            cr.rectangle(ofst_x as f64 / scale, ofst_y as f64 / scale,
                         dst_w  as f64 / scale, dst_h  as f64 / scale);

            cr.fill().expect("fill pixbuf in Isv2CropWindow");
            // draw crop area
            let r = &*rect.borrow();
            let (x, y, w, h) = (r.x(), r.y(), r.width(), r.height());
            let crop_area_width = 1.0 / scale; // TODO parameterize

            cr.set_line_width(crop_area_width);
            cr.set_source_rgba( 0.0, 0.0, 0.0, 1.0 );
            cr.rectangle(x as f64 + (ofst_x as f64) / scale,
                         y as f64 + (ofst_y as f64) / scale,
                         w as f64,
                         h as f64);
            cr.stroke().expect("stroke crop are in Isv2CropWindow");

        }
    }
    // crop_win_motion //////////////////////////////////
    fn crop_win_motion(obj: Rc<Self>) -> EventControllerMotion{
        let motion_ctrl = EventControllerMotion::new();
        motion_ctrl.connect_motion(
            clone!(@strong obj=> move|_e, px, py|{
                       if obj.transforming.get() { return; }

                       let pbuf = if let Some(ref p) = &*obj.pbuf.borrow() { p.clone() } else { return; };
                       let (scale, _, _, ofst_x, ofst_y) =
                           util::get_scale_offset(pbuf.width(), pbuf.height(),
                                                  obj.area.width(), obj.area.height());
                       let px = ((px as f64) / scale) as i32;
                       let py = ((py as f64) / scale) as i32;

                       let r = obj.crop_temp_rect.borrow().clone();
                       let (x, y, w, h) = (r.x(), r.y(), r.width(), r.height());
                       let ax = x as f64 + (ofst_x as f64) / scale;
                       let ay = y as f64 + (ofst_y as f64) / scale;

                       let (_result, cursor, ope) = util::detect_edge(px, py, ax as i32, ay as i32, w, h, scale);
                       *obj.cursor.borrow_mut() = cursor;
                       obj.area.set_cursor_from_name( Some(&ope.as_ref().unwrap().clone()) );
                       return;
                   }));
        motion_ctrl
    }
    // crop_win_gesture ////////////////////////////////////
    fn crop_win_gesture(obj: Rc<Self>) -> GestureClick{
        let gesture_ctrl = GestureClick::new();
        // begin ///////////////////////////////////////////
        gesture_ctrl.connect_begin(
            clone!(@strong obj => move|g, _es|{
                if *obj.cursor.borrow() != util::CursorState::None {
                    let pbuf = if let Some(ref p) = &*obj.pbuf.borrow() { p.clone() } else { return; };
                    obj.transforming.set(true);
                    // save current mouse position
                    let (scale, _,_, ofst_x, ofst_y) =
                        util::get_scale_offset(pbuf.width(), pbuf.height(),
                                               obj.area.width(), obj.area.height());
                    let (px,py) = g.point(None).unwrap();
                    let (px,py) = ((px / scale), (py / scale)); // pre-scale coordinates
                    obj.crop_begin_pos.set((px as i32, py as i32));
                    // save original mat's position in pre-scale coordinates
                    let r = obj.crop_temp_rect.borrow().clone();
                    obj.crop_orig_pos.set( (r.x() + (((ofst_x as f64) / scale) as i32),
                                            r.y() + (((ofst_y as f64) / scale) as i32)) );
                }
            }));
        // update //////////////////////////////////////////
        gesture_ctrl.connect_update(
            clone!(@strong obj => move|g, _es|{
                let pbuf = if let Some(ref p) = &*obj.pbuf.borrow() { p.clone() } else { return; };
                let (scale, _,_, ofst_x, ofst_y) =
                    util::get_scale_offset(pbuf.width(), pbuf.height(),
                                           obj.area.width(), obj.area.height());
                let (px,py) = g.point(None).unwrap();
                let (px,py) = ((px / scale) as i32, (py / scale) as i32); // pre-scale coordinates
                let (ofst_x, ofst_y) = ((ofst_x as f64/ scale) as i32, (ofst_y as f64/ scale) as i32);
                if obj.transforming.get() {
                    let (begin_x, begin_y) = obj.crop_begin_pos.get();
                    let (orig_x,  orig_y ) = obj.crop_orig_pos.get();
                    let r = obj.crop_temp_rect.borrow().clone();
                    let (new_x, new_y, new_w, new_h) =
                        util::gesture_update_rect(r.x() + ofst_x, r.y() + ofst_y,
                                                  r.width(),      r.height(),
                                                  begin_x,        begin_y,
                                                  orig_x,         orig_y,
                                                  px,             py,
                                                  ofst_x, pbuf.width(), ofst_y, pbuf.height(),
                                                  *obj.cursor.borrow());
                    (*obj.crop_temp_rect.borrow_mut()).set_x(new_x - ofst_x);
                    (*obj.crop_temp_rect.borrow_mut()).set_y(new_y - ofst_y);
                    (*obj.crop_temp_rect.borrow_mut()).set_width(new_w);
                    (*obj.crop_temp_rect.borrow_mut()).set_height(new_h);
                    obj.area.queue_draw();
                }
            }));
        // end /////////////////////////////////////////////
        gesture_ctrl.connect_end(
            clone!(@strong obj => move|_g, _es|{
                if obj.transforming.get() {
                    obj.transforming.set(false);
                    *obj.cursor.borrow_mut() = util::CursorState::None;
                    obj.area.set_cursor_from_name( None );
                }
            })
        );

        gesture_ctrl
    }
    // build ///////////////////////////////////////////////
    fn build(sno: &ScenarioNodeObject, parameter: &Isv2Parameter,
             apply: impl Fn(MatPosDim) + 'static) -> Rc<Self> {
        let obj = Rc::new(Self{
            win            : Window::builder().title( String::from("crop") ).modal(true).build(),
            vbox           : Box::builder().orientation(Orientation::Vertical).build(),
            button_box     : Box::builder().orientation(Orientation::Horizontal).build(),
            ok_button      : Button::builder().css_classes(vec!["isv2_button"]).build(),
            cancel_button  : Button::builder().css_classes(vec!["isv2_button"]).build(),
            cursor         : Rc::new(RefCell::new(util::CursorState::None)),
            crop_temp_rect : Rc::new(RefCell::new(Rectangle::new(0, 0, 0, 0))),
            pbuf           : RefCell::new(None),
            scale_pbuf     : RefCell::new(None),
            area           : DrawingArea::builder().hexpand(true).vexpand(true).build(),
            transforming   : Cell::new(false),
            crop_begin_pos : Cell::new((0,0)),
            crop_orig_pos  : Cell::new((0,0)),
        });

        obj.button_box.set_halign(Align::End);
        obj.button_box.set_homogeneous(true);

        obj.ok_button.set_label("ok");
        obj.ok_button.set_hexpand(true);
        obj.ok_button.connect_clicked(
            clone!(@weak obj => move|_b|{
                let rect = obj.crop_temp_rect.borrow();
                apply((rect.x(), rect.y(), rect.width(), rect.height()));
                obj.win.close();
            }));

        obj.cancel_button.set_label("cancel");
        obj.cancel_button.set_hexpand(true);
        obj.cancel_button.connect_clicked(
            clone!(@weak obj => move|_b|{ obj.win.close(); }));

        let (sel_x,sel_y,sel_w,sel_h,_) = sno.get_node().get_scene_crop_pos_dim().unwrap();
        *obj.crop_temp_rect.borrow_mut() = // without scale, pixbuf coordinates (without offset)
            Rectangle::new(sel_x,sel_y,sel_w,sel_h);

        obj.button_box.append(&obj.ok_button);
        obj.button_box.append(&obj.cancel_button);

        let mut prj_path = parameter.property::<PathBuf>("project_dir");
        if let Some(bgimg_path) = sno.get_node().get_scene_bgimg(){
            prj_path.push(&bgimg_path);
            if let Ok(p) = Pixbuf::from_file( prj_path ){
                *obj.pbuf.borrow_mut() = Some(p); }
            else {
                *obj.pbuf.borrow_mut() = None; }
        } else {
            *obj.pbuf.borrow_mut() = None;
        }

        obj.area.set_height_request(480);
        obj.area.set_width_request(480);
        // resize //////////////////////////////////////////
        obj.area.connect_resize(clone!(@strong obj => move|area, _w, _h|{
            let pbuf = if let Some(ref p) = &*obj.pbuf.borrow() { p.clone() } else { return; };
            let (_, dst_w, dst_h, _, _) =
                util::get_scale_offset(pbuf.width(), pbuf.height(), area.width(), area.height());
            *obj.scale_pbuf.borrow_mut() = pbuf.scale_simple(dst_w, dst_h, InterpType::Bilinear);
        }));
        // draw_func ///////////////////////////////////////
        obj.area.set_draw_func(
            Self::crop_win_area_draw(obj.crop_temp_rect.clone(),
                                     obj.pbuf.borrow().clone())
        );
        // motion //////////////////////////////////////////
        let motion_ctrl = Self::crop_win_motion(obj.clone());
        obj.area.add_controller(motion_ctrl);
        // gesture /////////////////////////////////////////
        let gesture_ctrl = Self::crop_win_gesture(obj.clone());
        obj.area.add_controller(gesture_ctrl);

        obj.vbox.append(&obj.area);
        obj.vbox.append(&obj.button_box);

        obj.win.set_child(Some(&obj.vbox));
        obj.win.present();

        obj
    }
}
// Isv2CropEditor //////////////////////////////////////////
struct Isv2CropEditor{
    pub crop_box     : Box,
    pub crop_label   : Label,
    pub crop_check   : CheckButton,
    pub crop_entry   : Entry,
    pub crop_button  : Button,
}
type SceneCrop = (i32, i32, i32, i32, bool);

fn set_scene_crop(node: &ScenarioNode, (x, y, w, h, enabled): SceneCrop) {
    node.set_scene_crop_pos_dim(x, y, w, h);
    node.set_scene_crop_en(enabled);
}

impl Isv2CropEditor {
    fn open_dialog(
        attributes: &ScenarioNodeAttributeBox,
        sno: &ScenarioNodeObject,
        parameter: &Isv2Parameter,
    ) -> Rc<Isv2CropWindow> {
        let update = attributes.attribute_editor(
            sno, AttributeField::SceneCrop, ScenarioNode::get_scene_crop_pos_dim, set_scene_crop,
        );
        let attributes = attributes.downgrade();
        let node = sno.get_node();
        Isv2CropWindow::build(sno, parameter, move |(x, y, w, h)| {
            update((x, y, w, h, true));
            if let Some(attributes) = attributes.upgrade() {
                attributes.sync_attribute(&node, AttributeField::SceneCrop);
            }
        })
    }

    fn build(
        attributes: &ScenarioNodeAttributeBox,
        sno: &ScenarioNodeObject,
        parameter: &Isv2Parameter,
    ) -> Self {
        let node = sno.get_node();
        let (x, y, w, h, enabled) = node.get_scene_crop_pos_dim().unwrap();
        let obj = Self {
            crop_box: Box::builder().orientation(Orientation::Horizontal).build(),
            crop_label: Label::new(Some("crop")),
            crop_check: CheckButton::builder().active(enabled).build(),
            crop_entry: Entry::builder().text(format_pos_dim((x, y, w, h))).build(),
            crop_button: Button::builder().css_classes(vec!["isv2_button"]).icon_name("window-new").build(),
        };
        let update = Rc::new(attributes.attribute_editor(
            sno, AttributeField::SceneCrop, ScenarioNode::get_scene_crop_pos_dim, set_scene_crop,
        ));
        obj.crop_entry.connect_text_notify(clone!(@strong update, @strong node => move |entry| {
            let text = entry.text();
            let fields: Vec<_> = text.split(',').collect();
            let [x, y, w, h] = fields.as_slice() else { return; };
            if let (Ok(x), Ok(y), Ok(w), Ok(h), Some(enabled)) =
                (x.parse(), y.parse(), w.parse(), h.parse(), node.get_scene_crop_en())
            {
                update((x, y, w, h, enabled));
            }
        }));
        obj.crop_check.connect_toggled(move |check| {
            if let Some((x, y, w, h, _)) = node.get_scene_crop_pos_dim() {
                update((x, y, w, h, check.is_active()));
            }
        });
        attributes.watch_attribute(
            AttributeField::SceneCrop, ScenarioNode::get_scene_crop_pos_dim, &obj.crop_entry,
            |entry, (x, y, w, h, _)| entry.set_text(&format_pos_dim((x, y, w, h))),
        );
        attributes.watch_attribute(
            AttributeField::SceneCrop, ScenarioNode::get_scene_crop_pos_dim, &obj.crop_check,
            |check, (_, _, _, _, enabled)| check.set_active(enabled),
        );

        obj.crop_box.append(&obj.crop_label);
        obj.crop_box.append(&obj.crop_check);
        obj.crop_box.append(&obj.crop_entry);
        obj.crop_box.append(&obj.crop_button);

        obj.crop_button.connect_clicked(clone!(@weak attributes, @strong sno, @strong parameter => move |_| {
            Self::open_dialog(&attributes, &sno, &parameter);
        }));
        obj
    }
}
fn set_file_dialog_initial_path(file_dialog: &FileDialog,
                                sno        : &ScenarioNodeObject,
                                parameter  : &Isv2Parameter){
    if let Ok(cur_dir) = std::env::current_dir() {
        file_dialog.set_initial_folder(Some(&gio::File::for_path(&cur_dir)));
    }
    let mut prj_path = parameter.property::<PathBuf>("project_dir");

    if let Some(p) = sno.get_node().get_bgimg() {
        prj_path.push(&p);
    } else {
        println!("(set_file_dialog_initial_path) scene_bgimg is not set yet");
    }

    if let Ok(m) = std::fs::metadata(prj_path.clone()){
        if m.is_file() {
            file_dialog.set_initial_file(Some(&gio::File::for_path(prj_path.clone())));
        } else if m.is_dir() {
            file_dialog.set_initial_folder(Some(&gio::File::for_path(prj_path.clone())));
        }
    }
}
fn build_scene_attribute_box(b        : &ScenarioNodeAttributeBox,
                             sno      : ScenarioNodeObject,
                             root     : Root,
                             mediator : WeakRef<Object>,
                             store    : gio::ListStore,
                             temp_box : &Box,
                             parameter: Isv2Parameter) -> Widget{
    // bgimg ///////////////////////////////////////////////
    let bgimg_box = Isv2FileDialogBox::build(b, &root, &sno, &parameter);

    let bg_color_box = attribute_color(
        b, &root, &sno, "bg color", AttributeField::SceneBackgroundColor,
        ScenarioNode::get_scene_bg_rgba, ScenarioNode::set_scene_bg_rgba,
    );
    // crop editor /////////////////////////////////////////
    let crop_editor = Isv2CropEditor::build(b, &sno, &parameter);
    // label ///////////////////////////////////////////////
    let gray_list = vec![bgimg_box.file_dialog_label.upcast_ref::<Widget>().clone(),
                         bgimg_box.file_dialog_entry.upcast_ref::<Widget>().clone(),
                         bgimg_box.enable_check.upcast_ref::<Widget>().clone(),
                         bg_color_box.color_label.upcast_ref::<Widget>().clone(),
                         bg_color_box.color_entry.upcast_ref::<Widget>().clone(),
                         crop_editor.crop_label.upcast_ref::<Widget>().clone(),
                         crop_editor.crop_entry.upcast_ref::<Widget>().clone()];
    let (label_box, focus_tag) = label_type_select_box(sno.clone(),
                                                       gray_list.clone(),
                                                       Vec::<Widget>::new(),
                                                       store.clone(),
                                                       mediator.clone(),
                                                       "scene-attribute-changed".to_string());


    // initial gray out accoding to label
    if sno.get_node().get_label_type() == Some(LabelType::Ref) {
        set_css_grayout(gray_list, true);
    }

    // apply to temp_box
    temp_box.append(&label_box);
    temp_box.append(&bgimg_box.file_dialog_box);
    temp_box.append(&bg_color_box.get_box());
    temp_box.append(&crop_editor.crop_box);

    focus_tag
}
// build_page_attribute_box ////////////////////////////////
fn build_page_attribute_box(
    attributes: &ScenarioNodeAttributeBox,
    sno: &ScenarioNodeObject,
    name: &str,
    panel: &Box,
) {
    let row = Box::builder().orientation(Orientation::Horizontal).build();
    let label = Label::new(Some("page"));
    let entry = Entry::builder().text(name).vexpand(false).valign(Align::Start).build();
    let update = attributes.attribute_editor(
        sno, AttributeField::PageName, ScenarioNode::get_page_name, ScenarioNode::set_page_name,
    );
    entry.connect_text_notify(move |entry| update(entry.text().to_string()));
    attributes.watch_attribute(AttributeField::PageName, ScenarioNode::get_page_name, &entry,
        |entry, name| entry.set_text(&name));
    row.append(&label);
    row.append(&entry);
    panel.append(&row);
}
// change_item_type /////////////////////////////////////////
fn change_item_type(b: ScenarioNodeAttributeBox, s: SingleSelection){
    b.imp().mat_posdim_entry.set(None);
    b.imp().attribute_sync.borrow_mut().clear();
    b.imp().sno.borrow_mut().take();
    if b.imp().contents_box.borrow().is_some() {
        b.remove( &b.imp().contents_box.borrow_mut().clone().unwrap() );
    }

    let temp_box = gtk::Box::builder()
        .orientation(Orientation::Vertical)
        .build();
    let (sno, store) =
        if let Some((a,b)) = selection_to_sno(&s) { (a,b) } else {
            let label = Label::new(Some("no item is selected"));
            temp_box.append(&label);
            b.append(&temp_box);
            *b.imp().contents_box.borrow_mut() = Some(temp_box.clone());
            return;};

    temp_box.add_css_class("narrow_box"); // for debug

    *b.imp().sno.borrow_mut() = Some( sno.clone() );

    match *sno.get_node().value.borrow(){
        scenario_node::Item::Page(ref p) => {
            build_page_attribute_box(&b, &sno, &p.name, &temp_box);
            *b.imp().focus_tag.borrow_mut() = None;
        },
        scenario_node::Item::Mat(ref _m) | scenario_node::Item::Pmat(ref _m)=> {
            let focus_tag = build_mat_attribute_box(&b,
                                                    b.root().unwrap(),
                                                    b.imp().mediator.borrow().clone(),
                                                    store,
                                                    sno,
                                                    &temp_box,
                                                    b.imp().parameter.borrow().clone().unwrap());
            *b.imp().focus_tag.borrow_mut() = Some(focus_tag);
        },
        scenario_node::Item::Scene(_) => {
            let focus_tag = build_scene_attribute_box(&b, sno,
                                                      b.root().unwrap(),
                                                      b.imp().mediator.borrow().clone(),
                                                      store,
                                                      &temp_box,
                                                      b.imp().parameter.borrow().clone().unwrap());
            *b.imp().focus_tag.borrow_mut() = Some(focus_tag);
        }
        _ => ()
    }

    b.append(&temp_box);
    *b.imp().contents_box.borrow_mut() = Some(temp_box.clone());
}
// ScenarioNodeAttributeBox ////////////////////////////////
impl ScenarioNodeAttributeBox {
    // set_parameter ///////////////////////////////////////
    pub fn set_parameter(&self, p: Option<Isv2Parameter>){ *self.imp().parameter.borrow_mut() = p; }
    // new /////////////////////////////////////////////////
    pub fn new() -> Self {
        let obj: ScenarioNodeAttributeBox = Object::builder().build();
        // sno-selected ////////////////////////////////////
        obj.connect_closure(
            "sno-selected",
            false,
            closure_local!(|b: Self, s: SingleSelection| {
                change_item_type(b, s);
            }),
        );
        // unset-sno ///////////////////////////////////////
        obj.connect_closure(
            "unset-sno",
            false,
            closure_local!(|b: Self, s: SingleSelection| {
                change_item_type(b, s);
            }),
        );
        // sno-move-resize /////////////////////////////////
        obj.connect_closure(
            "sno-move-resize",
            false,
            closure_local!(|b: Self, s: ScenarioNodeObject| {
                b.sync_pos_dim(&s.get_node());
            }));

        obj
    }
    pub(crate) fn set_history(&self, history: Rc<OperationHistory>) {
        history.set_attribute_box(self);
        *self.imp().history.borrow_mut() = Some(history);
    }

    fn background_path_editor(
        &self,
        sno: &ScenarioNodeObject,
        parameter: &Isv2Parameter,
    ) -> impl Fn(Option<PathBuf>) + 'static {
        let parameter = parameter.clone();
        self.attribute_editor(
            sno,
            AttributeField::BackgroundPath,
            move |node| {
                let directory = parameter.property::<PathBuf>("project_dir");
                node.get_background_path().map(|path| path.map(|path| {
                    let path = directory.join(path);
                    std::path::absolute(&path).unwrap_or(path)
                }))
            },
            ScenarioNode::set_bgimg,
        )
    }

    fn attribute_editor<T: Clone + PartialEq + 'static>(
        &self,
        sno: &ScenarioNodeObject,
        field: AttributeField,
        get: impl Fn(&ScenarioNode) -> Option<T> + 'static,
        set: fn(&ScenarioNode, T),
    ) -> impl Fn(T) + 'static {
        let view = self.downgrade();
        let node = sno.get_node();
        move |after| {
            let Some(view) = view.upgrade() else { return; };
            if view.imp().syncing_attribute.get() || !view.shows_node(&node) {
                return;
            }
            let Some(before) = get(&node) else { return; };
            if before == after {
                return;
            }
            set(&node, after);
            // Record the stored value, including any normalization by the setter.
            let Some(after) = get(&node) else { return; };
            if before == after {
                return;
            }
            if let Some(history) = view.imp().history.borrow().as_ref() {
                history.push_attribute(node.clone(), field, before, after, set);
            }
            view.notify_attribute_changed(&node, field);
        }
    }

    fn watch_attribute<W: IsA<Object> + Clone, T: 'static>(
        &self,
        field: AttributeField,
        get: fn(&ScenarioNode) -> Option<T>,
        widget: &W,
        sync: impl Fn(&W, T) + 'static,
    ) {
        let widget = widget.downgrade();
        self.imp().attribute_sync.borrow_mut().push((field, std::boxed::Box::new(move |node| {
            if let (Some(widget), Some(value)) = (widget.upgrade(), get(node)) {
                sync(&widget, value);
            }
        })));
    }

    fn shows_node(&self, node: &Rc<ScenarioNode>) -> bool {
        self.imp().sno.borrow().as_ref()
            .is_some_and(|selected| Rc::ptr_eq(&selected.get_node(), node))
    }

    pub(crate) fn refresh_attribute(&self, node: &Rc<ScenarioNode>, field: AttributeField) {
        self.sync_attribute(node, field);
        self.notify_attribute_changed(node, field);
    }

    fn sync_attribute(&self, node: &Rc<ScenarioNode>, field: AttributeField) {
        if self.shows_node(node) {
            let was_syncing = self.imp().syncing_attribute.replace(true);
            for (watched, sync) in self.imp().attribute_sync.borrow().iter() {
                if *watched == field {
                    sync(node);
                }
            }
            self.imp().syncing_attribute.set(was_syncing);
        }
    }

    fn notify_attribute_changed(&self, node: &Rc<ScenarioNode>, field: AttributeField) {
        let Some(mediator) = self.imp().mediator.borrow().upgrade().and_downcast::<Isv2Mediator>() else {
            return;
        };
        match field {
            AttributeField::PageName => mediator.refresh_node_summary(node),
            AttributeField::SceneCrop => mediator.reload_scene_backgrounds(),
            AttributeField::BackgroundPath | AttributeField::BackgroundEnabled if node.is_scene() => {
                if field == AttributeField::BackgroundPath {
                    mediator.refresh_node_summary(node);
                }
                mediator.reload_scene_backgrounds();
            }
            _ => mediator.redraw_previews(),
        }
    }

    pub(crate) fn refresh_pos_dim(&self, node: &Rc<scenario_node::ScenarioNode>) {
        self.sync_pos_dim(node);
        self.redraw_previews();
    }

    fn sync_pos_dim(&self, node: &Rc<scenario_node::ScenarioNode>) {
        if !self.shows_node(node) {
            return;
        }
        let Some(entry) = self.imp().mat_posdim_entry.upgrade() else { return; };
        let Some(pos_dim) = node.get_mat_pos_dim() else { return; };
        let text = format_pos_dim(pos_dim);
        if entry.text() != text {
            let was_syncing = self.imp().syncing_pos_dim.replace(true);
            entry.set_text(&text);
            self.imp().syncing_pos_dim.set(was_syncing);
        }
    }

    fn redraw_previews(&self) {
        if let Some(mediator) = self.imp().mediator.borrow().upgrade().and_downcast::<Isv2Mediator>() {
            mediator.redraw_previews();
        }
    }

    pub fn update_item_type(&self, s: SingleSelection){
        change_item_type(self.clone(), s);
    }
    pub fn set_mediator(&self, m: WeakRef<Object>){ *self.imp().mediator.borrow_mut() = m; }
    pub fn get_focus_tag(&self)->Option<Widget>{
        if let Some(w) = self.imp().focus_tag.borrow().as_ref(){
            Some(w.clone())
        } else {
            None
        }
    }
}

impl Default for ScenarioNodeAttributeBox {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview_window::PreviewWindow;
    use crate::scenario_node::{Item, Mat, ScenarioNode};

    fn row_control<W: IsA<Widget>>(panel: &Box, label: &str) -> W {
        std::iter::successors(panel.first_child(), |child| child.next_sibling())
            .find_map(|row| {
                let caption = row.first_child().and_downcast::<Label>()?;
                if caption.label() != label {
                    return None;
                }
                caption.next_sibling().and_downcast::<W>()
            })
            .unwrap()
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn scene_crop_history_handles_fields_and_dialog_as_single_edits() {
        gtk::test_synced(|| {
            let history = Rc::new(OperationHistory::default());
            let attributes = ScenarioNodeAttributeBox::new();
            attributes.set_history(history.clone());
            let parameter = Isv2Parameter::new();
            attributes.set_parameter(Some(parameter.clone()));
            let mediator = Isv2Mediator::new();
            mediator.set_property("preview_window", PreviewWindow::new());
            mediator.set_property("full_preview_window", Some(PreviewWindow::new()));
            attributes.set_mediator(mediator.upcast_ref::<Object>().downgrade());
            let window = Window::builder().child(&attributes).build();
            let scene = Rc::new(ScenarioNode::default());
            let other = Rc::new(ScenarioNode::default());
            let store = gio::ListStore::new::<ScenarioNodeObject>();
            for node in [&scene, &other] {
                node.set_value(Item::Scene(Default::default()));
                node.set_scene_crop_pos_dim(1, 2, 30, 40);
                store.append(&ScenarioNodeObject::new_from(node.clone()));
            }
            let tree = gtk::TreeListModel::new(store, false, true, crate::my_creator);
            let selection = SingleSelection::new(Some(tree));
            attributes.update_item_type(selection.clone());
            let panel = attributes.imp().contents_box.borrow().clone().unwrap();
            let check = row_control::<CheckButton>(&panel, "crop");
            let entry = check.next_sibling().and_downcast::<Entry>().unwrap();
            let sno = ScenarioNodeObject::new_from(scene.clone());

            entry.set_text("2,3,31");
            assert!(history.undo().is_none());
            entry.set_text("2,3,31,41");
            check.set_active(true);
            assert!(history.undo().is_some());
            assert_eq!(entry.text(), "2,3,31,41");
            assert!(!check.is_active());
            assert!(history.undo().is_some());
            assert_eq!(scene.get_scene_crop_pos_dim(), Some((1, 2, 30, 40, false)));
            assert_eq!(entry.text(), "1,2,30,40");

            let dialog = Isv2CropEditor::open_dialog(&attributes, &sno, &parameter);
            *dialog.crop_temp_rect.borrow_mut() = Rectangle::new(4, 5, 35, 45);
            dialog.cancel_button.emit_clicked();
            assert_eq!(scene.get_scene_crop_pos_dim(), Some((1, 2, 30, 40, false)));
            assert!(history.undo().is_none());
            let dialog = Isv2CropEditor::open_dialog(&attributes, &sno, &parameter);
            *dialog.crop_temp_rect.borrow_mut() = Rectangle::new(4, 5, 35, 45);
            dialog.ok_button.emit_clicked();
            assert_eq!(scene.get_scene_crop_pos_dim(), Some((4, 5, 35, 45, true)));
            assert_eq!(entry.text(), "4,5,35,45");
            assert!(check.is_active());
            assert!(Rc::ptr_eq(&history.undo().unwrap(), &scene));
            assert_eq!(entry.text(), "1,2,30,40");
            assert!(!check.is_active());
            assert!(history.undo().is_none());

            selection.set_selected(1);
            attributes.update_item_type(selection.clone());
            let panel = attributes.imp().contents_box.borrow().clone().unwrap();
            let other_check = row_control::<CheckButton>(&panel, "crop");
            assert!(history.redo().is_some());
            assert_eq!(scene.get_scene_crop_pos_dim(), Some((4, 5, 35, 45, true)));
            assert_eq!(other.get_scene_crop_pos_dim(), Some((1, 2, 30, 40, false)));
            assert!(!other_check.is_active());
            assert_eq!(selection.selected(), 1);
            assert!(history.redo().is_none());
            window.close();
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn background_history_restores_paths_and_toggles_even_after_file_removal() {
        gtk::test_synced(|| {
            for item in [
                Item::Scene(Default::default()),
                Item::Mat(Mat::default()),
                Item::Pmat(Mat::default()),
            ] {
                let history = Rc::new(OperationHistory::default());
                let attributes = ScenarioNodeAttributeBox::new();
                attributes.set_history(history.clone());
                let parameter = Isv2Parameter::new();
                parameter.set_property("target_width", 32);
                parameter.set_property("target_height", 32);
                attributes.set_parameter(Some(parameter.clone()));
                let window = Window::builder().child(&attributes).build();
                let node = Rc::new(ScenarioNode::default());
                node.set_value(item);
                let sno = ScenarioNodeObject::new_from(node.clone());
                let store = gio::ListStore::new::<ScenarioNodeObject>();
                store.append(&sno);
                let tree = gtk::TreeListModel::new(store, false, true, crate::my_creator);
                let selection = SingleSelection::new(Some(tree.clone()));
                let list = crate::sno_list::build_tree_list_view(tree, selection.clone(), history.clone());
                let mediator = Isv2Mediator::new();
                mediator.set_property("list_view", &list);
                let preview = PreviewWindow::new();
                let full = PreviewWindow::new();
                for view in [&preview, &full] {
                    view.set_parameter(parameter.downgrade());
                    if node.is_scene() {
                        view.set_sno(sno.clone());
                    }
                }
                mediator.set_property("preview_window", &preview);
                mediator.set_property("full_preview_window", Some(full.clone()));
                attributes.set_mediator(mediator.upcast_ref::<Object>().downgrade());
                attributes.update_item_type(selection.clone());
                let panel = attributes.imp().contents_box.borrow().clone().unwrap();
                let checkbox = row_control::<CheckButton>(&panel, "bg img");
                let path_entry = checkbox.next_sibling().and_downcast::<Entry>().unwrap();
                let initially_enabled = checkbox.is_active();

                let (file, stream) = gio::File::new_tmp(Some("isv2-background-history-XXXXXX")).unwrap();
                stream.close(None::<&Cancellable>).unwrap();
                let path = file.path().unwrap();
                let image = Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 2, 2).unwrap();
                image.fill(0xff0000ff);
                image.savev(&path, "png", &[]).unwrap();
                let choose_path = attributes.background_path_editor(&sno, &parameter);
                choose_path(Some(path.clone()));
                if node.is_scene() {
                    assert!(preview.get_buf().is_some());
                    assert!(full.get_buf().is_some());
                }

                checkbox.set_active(!initially_enabled);
                assert!(Rc::ptr_eq(&history.undo().unwrap(), &node));
                assert_eq!(checkbox.is_active(), initially_enabled);
                assert_eq!(node.get_bgimg(), Some(path.clone()));

                file.delete(None::<&Cancellable>).unwrap();
                assert!(history.undo().is_some());
                assert_eq!(node.get_bgimg(), None);
                assert!(path_entry.text().is_empty());
                assert!(history.undo().is_none());
                assert!(history.redo().is_some());
                assert_eq!(node.get_bgimg(), Some(path.clone()));
                assert_eq!(path_entry.text().as_str(), path.to_string_lossy());
                assert!(preview.get_buf().is_none());
                assert!(full.get_buf().is_none());
                assert!(history.redo().is_some());
                assert_eq!(checkbox.is_active(), !initially_enabled);
                assert_eq!(selection.selected(), 0);
                assert!(history.redo().is_none());

                // A missing relative path still refers to the original image after Save As.
                let directory = path.parent().unwrap();
                parameter.set_property("project_dir", directory.to_path_buf());
                node.set_bgimg(Some(PathBuf::from(path.file_name().unwrap())));
                choose_path(Some(directory.join("another-background.png")));
                let new_directory = directory.join("isv2-other-project");
                ScenarioNode::update_bgimg_relative_path(&node, directory.to_path_buf(), &new_directory);
                parameter.set_property("project_dir", new_directory);
                assert!(history.undo().is_some());
                assert_eq!(node.get_bgimg(), Some(path));
                window.close();
            }
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn scene_background_color_undo_redo_restores_rgb_and_the_active_field() {
        gtk::test_synced(|| {
            let history = Rc::new(OperationHistory::default());
            let attributes = ScenarioNodeAttributeBox::new();
            attributes.set_history(history.clone());
            attributes.set_parameter(Some(Isv2Parameter::new()));
            let mediator = Isv2Mediator::new();
            mediator.set_property("preview_window", PreviewWindow::new());
            mediator.set_property("full_preview_window", Some(PreviewWindow::new()));
            attributes.set_mediator(mediator.upcast_ref::<Object>().downgrade());
            let window = Window::builder().child(&attributes).build();
            let first = Rc::new(ScenarioNode::default());
            first.set_value(Item::Scene(Default::default()));
            first.set_scene_bg_rgba(vec![16, 32, 48, 255]);
            let second = Rc::new(ScenarioNode::default());
            second.set_value(Item::Scene(Default::default()));
            second.set_scene_bg_rgba(vec![80, 96, 112, 255]);
            let store = gio::ListStore::new::<ScenarioNodeObject>();
            store.append(&ScenarioNodeObject::new_from(first.clone()));
            store.append(&ScenarioNodeObject::new_from(second.clone()));
            let tree = gtk::TreeListModel::new(store, false, true, crate::my_creator);
            let selection = SingleSelection::new(Some(tree));

            attributes.update_item_type(selection.clone());
            let panel = attributes.imp().contents_box.borrow().clone().unwrap();
            let color = row_control::<Entry>(&panel, "bg color");
            color.set_text("#10203040"); // Scene stores RGB only.
            assert!(history.undo().is_none());
            color.set_text("#20304050");
            assert_eq!(first.get_scene_bg_rgba(), Some(vec![32, 48, 64, 255]));
            first.set_scene_crop_en(true);

            assert!(Rc::ptr_eq(&history.undo().unwrap(), &first));
            assert_eq!(color.text(), "#102030ff");
            assert_eq!(first.get_scene_bg_rgba(), Some(vec![16, 32, 48, 255]));
            assert!(history.undo().is_none());
            assert!(history.redo().is_some());
            assert_eq!(color.text(), "#203040ff");
            assert_eq!(first.get_scene_crop_en(), Some(true));

            selection.set_selected(1);
            attributes.update_item_type(selection.clone());
            let panel = attributes.imp().contents_box.borrow().clone().unwrap();
            let other_color = row_control::<Entry>(&panel, "bg color");
            assert!(history.undo().is_some());
            assert_eq!(first.get_scene_bg_rgba(), Some(vec![16, 32, 48, 255]));
            assert_eq!(other_color.text(), "#506070ff");
            assert_eq!(selection.selected(), 1);
            window.close();
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn page_name_undo_redo_updates_the_target_without_selecting_it() {
        fn has_label(widget: &Widget, expected: &str) -> bool {
            widget.downcast_ref::<Label>().is_some_and(|label| label.label() == expected)
                || std::iter::successors(widget.first_child(), |child| child.next_sibling())
                    .any(|child| has_label(&child, expected))
        }

        gtk::test_synced(|| {
            let history = Rc::new(OperationHistory::default());
            let attributes = ScenarioNodeAttributeBox::new();
            attributes.set_history(history.clone());

            let store = gio::ListStore::new::<ScenarioNodeObject>();
            let first = Rc::new(ScenarioNode::default());
            let second = Rc::new(ScenarioNode::default());
            for (node, name) in [(&first, "First"), (&second, "Second")] {
                node.set_value(Item::Page(scenario_node::Page { name: name.to_owned() }));
                store.append(&ScenarioNodeObject::new_from(node.clone()));
            }
            let tree = gtk::TreeListModel::new(store, false, true, crate::my_creator);
            let selection = SingleSelection::new(Some(tree.clone()));
            let list = crate::sno_list::build_tree_list_view(tree, selection.clone(), history.clone());
            let mediator = Isv2Mediator::new();
            mediator.set_property("list_view", &list);
            attributes.set_mediator(mediator.upcast_ref::<Object>().downgrade());

            let layout = Box::new(Orientation::Horizontal, 0);
            layout.append(&list);
            layout.append(&attributes);
            let window = Window::builder().child(&layout).build();
            window.present();
            while glib::MainContext::default().iteration(false) {}

            attributes.update_item_type(selection.clone());
            let entry = row_control::<Entry>(&attributes.imp().contents_box.borrow().clone().unwrap(), "page");
            entry.set_text("改名");
            assert!(has_label(list.upcast_ref(), "Page:改名"));
            assert!(Rc::ptr_eq(&history.undo().unwrap(), &first));
            assert_eq!(entry.text(), "First");
            assert!(has_label(list.upcast_ref(), "Page:First"));
            assert!(history.undo().is_none());

            selection.set_selected(1);
            attributes.update_item_type(selection.clone());
            let other_entry = row_control::<Entry>(&attributes.imp().contents_box.borrow().clone().unwrap(), "page");
            assert!(Rc::ptr_eq(&history.redo().unwrap(), &first));
            assert!(has_label(list.upcast_ref(), "Page:改名"));
            assert_eq!(selection.selected(), 1);
            assert_eq!(other_entry.text(), "Second");
            assert_eq!(first.get_page_name().as_deref(), Some("改名"));
            assert_eq!(second.get_page_name().as_deref(), Some("Second"));
            assert!(history.redo().is_none());
            window.close();
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn mat_and_pmat_appearance_controls_share_history() {
        gtk::test_synced(|| {
            for item in [Item::Mat(Mat::default()), Item::Pmat(Mat::default())] {
                let history = Rc::new(OperationHistory::default());
                let attributes = ScenarioNodeAttributeBox::new();
                attributes.set_history(history.clone());
                attributes.set_parameter(Some(Isv2Parameter::new()));
                let window = Window::builder().child(&attributes).build();
                let node = Rc::new(ScenarioNode::default());
                node.set_value(item);
                let sno = ScenarioNodeObject::new_from(node.clone());
                let store = gio::ListStore::new::<ScenarioNodeObject>();
                store.append(&sno);
                let tree = gtk::TreeListModel::new(store, false, true, crate::my_creator);
                let selection = SingleSelection::new(Some(tree));
                attributes.update_item_type(selection.clone());
                let panel = attributes.imp().contents_box.borrow().clone().unwrap();
                let font = std::iter::successors(panel.first_child(), |child| child.next_sibling())
                    .find_map(|child| child.downcast::<FontDialogButton>().ok()).unwrap();
                let weight = row_control::<DropDown>(&panel, "font weight");
                let vertical = row_control::<CheckButton>(&panel, "vertical writing");
                let entries: Vec<_> = [
                    ("mat color", "#10203040"),
                    ("round", "17"),
                    ("text pos from top left(x,y)", "4,9"),
                    ("font color", "#20304050"),
                    ("font stroke", "#30405060"),
                    ("font outline", "3.125"),
                    ("line spacing", "1.25"),
                ].into_iter().map(|(label, input)| (row_control::<Entry>(&panel, label), input)).collect();
                let original_entries: Vec<_> = entries.iter().map(|(entry, _)| entry.text()).collect();
                let original_font = get_font(&node).unwrap();
                let original_weight = weight.selected();
                let other_weight = if original_weight == 0 { 1 } else { 0 };

                for (entry, input) in &entries {
                    entry.set_text(input);
                }
                font.set_font_desc(&format_font(("Sans".to_owned(), 31)));
                weight.set_selected(other_weight);
                vertical.set_active(true);
                assert_eq!(get_font(&node), Some(("Sans".to_owned(), 31)));
                assert_eq!(node.get_mat_text_pos(), Some((4, 9)));
                assert_eq!(node.get_mat_rgba(), Some(vec![16, 32, 48, 64]));

                node.set_mat_text("unrelated text");
                node.set_mat_pos_dim(2, 3, 45, 67);
                for _ in 0..10 {
                    assert!(Rc::ptr_eq(&history.undo().unwrap(), &node));
                }
                assert!(history.undo().is_none());
                for ((entry, _), original) in entries.iter().zip(original_entries) {
                    assert_eq!(entry.text(), original);
                }
                assert_eq!(font.font_desc().unwrap(), format_font(original_font));
                assert_eq!(weight.selected(), original_weight);
                assert!(!vertical.is_active());

                for _ in 0..10 {
                    assert!(history.redo().is_some());
                }
                assert!(history.redo().is_none());
                for (entry, input) in &entries {
                    assert_eq!(entry.text(), *input);
                }
                assert_eq!(weight.selected(), other_weight);
                assert!(vertical.is_active());
                assert_eq!(node.get_mat_text().as_deref(), Some("unrelated text"));
                assert_eq!(node.get_mat_pos_dim(), Some((2, 3, 45, 67)));
                assert_eq!(selection.selected(), 0);
                window.close();
            }
        });
    }

    #[test]
    #[ignore = "requires a GTK display"]
    fn pos_dim_undo_redo_keeps_other_attributes_and_selection() {
        gtk::test_synced(|| {
            let history = Rc::new(OperationHistory::default());
            let attributes = ScenarioNodeAttributeBox::new();
            attributes.set_history(history.clone());

            let mediator = Isv2Mediator::new();
            mediator.set_property("preview_window", PreviewWindow::new());
            mediator.set_property("full_preview_window", Some(PreviewWindow::new()));
            attributes.set_mediator(mediator.upcast_ref::<Object>().downgrade());

            let first = Rc::new(ScenarioNode::default());
            first.set_value(Item::Mat(Mat::default()));
            first.set_mat_pos_dim(1, 2, 30, 40);
            let sno = ScenarioNodeObject::new_from(first.clone());
            *attributes.imp().sno.borrow_mut() = Some(sno.clone());
            let first_entry = Isv2PosDimBox::build(&attributes, sno).posdim_entry;

            first_entry.set_text("10,20,300");
            assert!(history.undo().is_none());
            first_entry.set_text("10,20,300,400");
            first.set_mat_text("separate edit");
            assert_eq!(first.get_mat_pos_dim(), Some((10, 20, 300, 400)));

            assert!(history.undo().is_some());
            assert_eq!(first_entry.text(), "1,2,30,40");
            assert_eq!(first.get_mat_text().as_deref(), Some("separate edit"));
            assert!(history.undo().is_none());
            assert!(history.redo().is_some());
            assert_eq!(first_entry.text(), "10,20,300,400");

            let second = Rc::new(ScenarioNode::default());
            second.set_value(Item::Pmat(Mat::default()));
            second.set_mat_pos_dim(5, 6, 70, 80);
            let sno = ScenarioNodeObject::new_from(second.clone());
            *attributes.imp().sno.borrow_mut() = Some(sno.clone());
            let second_entry = Isv2PosDimBox::build(&attributes, sno).posdim_entry;
            assert!(history.undo().is_some());
            assert_eq!(first.get_mat_pos_dim(), Some((1, 2, 30, 40)));
            assert_eq!(second_entry.text(), "5,6,70,80");
            assert_eq!(second.get_mat_pos_dim(), Some((5, 6, 70, 80)));

            // A preview drag updates the field from the model without recording an edit.
            second.set_mat_pos_dim(6, 6, 70, 80);
            let sno = ScenarioNodeObject::new_from(second);
            attributes.emit_by_name::<()>("sno-move-resize", &[&sno]);
            assert_eq!(second_entry.text(), "6,6,70,80");
            assert!(history.redo().is_some());
            assert_eq!(first.get_mat_pos_dim(), Some((10, 20, 300, 400)));
        });
    }
}
