//! The window (`markup/mudsort.xml`): registered and bound through the
//! client's own UI state, and each control driving the plugin as the
//! design says.

mod sim;

use ac_plugin_ui::ActionValue as Av;
use mudsort::run::Phase;
use mudsort::settings::Preset;
use mudsort::sort_string::DEFAULT;
use mudsort::window::{self, BINDINGS, GIVE_TO_PLAYER, Tab};
use openac_plugin::calls;
use openac_plugin::items::InventoryItem;
use openac_plugin::ui::{TypedBindingKind, TypedValue};
use openac_plugin::world::{
    ObjectChange, ObjectChangeKind, ObjectClass, SelectionChange, selection_source,
};
use openac_plugin::{Event, Import, LogLevel};
use sim::{CHEST, HORAN, Harness, ME, PACK1, PACK2, Sim};

const C: u32 = 0x8000_2001;
const A: u32 = 0x8000_2002;
const B: u32 = 0x8000_2003;
const PLATE: u32 = 0x8000_3001;

/// Three gems in the main pack, armor levels 10, 30 and 20; two without an
/// appraisal. Sorted by armor level, largest first: A, B, C.
fn three_gems(sim: &mut Sim) {
    sim.add_item(C, "Gem C", ObjectClass::Gem, ME, 10, false);
    sim.add_item(A, "Gem A", ObjectClass::Gem, ME, 30, true);
    sim.add_item(B, "Gem B", ObjectClass::Gem, ME, 20, false);
}

/// Logged in with three gems and a breastplate, the recipe `AL-`, and the
/// window refreshed.
fn window() -> Harness {
    let mut h = Harness::logged_in(|sim| {
        three_gems(sim);
        sim.add_item(PLATE, "Breastplate", ObjectClass::Armor, ME, 50, true);
    });
    h.type_text("SetSortString", "AL-");
    h
}

fn sort_string(h: &Harness) -> String {
    h.plugin.settings().sort_string.clone()
}

#[test]
fn the_window_registers_on_the_shelf_with_every_binding_pushed() {
    let mut h = window();
    h.tick();
    let spec = window::panel_spec();
    let registration = spec.registration();
    assert_eq!(registration.window_id, "main");
    assert_eq!(registration.title, "MudSort");
    assert!(registration.show_in_side_panel);
    assert_eq!(registration.icon_surface_id, window::ICON);
    assert!(!registration.start_visible);
    // The client built it without a warning for the author.
    assert!(
        h.sim
            .fake
            .logs
            .iter()
            .all(|(level, _)| *level != LogLevel::Warn),
        "{:?}",
        h.sim.fake.logs
    );
    for (name, kind) in BINDINGS {
        let is_handler = matches!(
            kind,
            TypedBindingKind::Action
                | TypedBindingKind::IntAction
                | TypedBindingKind::TextAction
                | TypedBindingKind::BoolAction
        );
        if !is_handler {
            assert!(
                h.sim.fake.panel_typed_value(h.panel(), name).is_some(),
                "{name} has no value"
            );
        }
    }
    for list in ["Chips", "Recipe", "Available", "Presets", "Inspect"] {
        assert!(
            h.sim.fake.panel_item_count(h.panel(), list).is_some(),
            "{list} has no items"
        );
    }
    assert!(h.flag("SortTab"));
    assert_eq!(h.text("RunLabel"), "Start sorting");
}

#[test]
fn the_tabs_switch_the_pages() {
    let mut h = window();
    for (handler, tab, binding) in [
        ("ShowRecipe", Tab::Recipe, "RecipeTab"),
        ("ShowPresets", Tab::Presets, "PresetsTab"),
        ("ShowOptions", Tab::Options, "OptionsTab"),
        ("ShowSort", Tab::Sort, "SortTab"),
    ] {
        h.click(handler);
        assert_eq!(h.plugin.window().unwrap().tab(), tab);
        for page in ["SortTab", "RecipeTab", "PresetsTab", "OptionsTab"] {
            assert_eq!(h.flag(page), page == binding, "{handler}: {page}");
        }
    }
    h.click("EditRecipe");
    assert!(h.flag("RecipeTab"));
}

#[test]
fn from_and_to_list_the_containers_and_set_the_source_and_destination() {
    let mut h = window();
    let packs = [
        "Main pack · 4 of 102",
        "Pack 1 · Pack 1 · 0 of 24",
        "Pack 2 · Pack 2 · 0 of 24",
    ];
    assert_eq!(h.texts("FromItems"), packs);
    let mut to = packs.map(str::to_owned).to_vec();
    to.push(GIVE_TO_PLAYER.to_owned());
    assert_eq!(h.texts("ToItems"), to);
    assert_eq!(h.text("FromSelected"), "Main pack · 4 of 102");

    h.type_text("SetTo", "Pack 2 · Pack 2 · 0 of 24");
    assert_eq!(h.plugin.dest(), PACK2);
    assert_eq!(h.text("ToSelected"), "Pack 2 · Pack 2 · 0 of 24");
    // A line whose count went stale while the menu was open still names
    // its pack.
    h.type_text("SetTo", "Pack 1 · Pack 1 · 7 of 24");
    assert_eq!(h.plugin.dest(), PACK1);

    // The open chest joins the list.
    h.sim.open_chest();
    h.send(Event::ContainerOpened(CHEST));
    h.settle();
    assert_eq!(h.texts("FromItems").last().unwrap(), "Open: Chest");
    h.type_text("SetFrom", "Open: Chest");
    assert_eq!(h.plugin.source(), CHEST);
    assert_eq!(h.text("FromSelected"), "Open: Chest");
}

#[test]
fn give_to_selected_player_needs_a_player_selected() {
    let mut h = window();
    h.type_text("SetTo", GIVE_TO_PLAYER);
    assert_eq!(h.plugin.dest(), ME);
    assert_eq!(
        h.chat().last().unwrap(),
        "[mudsort]: Select the player to give the items to first."
    );
    h.sim.selected = Some(HORAN);
    h.type_text("SetTo", GIVE_TO_PLAYER);
    assert_eq!(h.plugin.dest(), HORAN);
    assert_eq!(h.text("ToSelected"), "Give to Horan");
    assert!(
        h.text("MeterText")
            .ends_with("to Horan, 2 to identify first")
    );
}

#[test]
fn use_selection_and_swap_set_the_source_and_destination() {
    let mut h = window();
    h.sim.selected = Some(PACK1);
    h.click("ToSelection");
    assert_eq!(h.plugin.dest(), PACK1);
    h.sim.selected = Some(PACK2);
    h.click("FromSelection");
    assert_eq!(h.plugin.source(), PACK2);
    h.click("Swap");
    assert_eq!((h.plugin.source(), h.plugin.dest()), (PACK1, PACK2));
    assert_eq!(h.text("FromSelected"), "Pack 1 · Pack 1 · 0 of 24");
    assert_eq!(h.text("ToSelected"), "Pack 2 · Pack 2 · 0 of 24");
}

#[test]
fn the_class_and_name_filters_change_the_preview() {
    let mut h = window();
    assert_eq!(
        h.texts("RowNames"),
        ["Gem C", "Gem B", "Gem A", "Breastplate"]
    );
    assert_eq!(h.text("ClassSelected"), "None");
    assert_eq!(h.texts("ClassItems").len(), window::CLASS_FILTERS.len());

    h.type_text("SetClass", "Gem");
    assert_eq!(h.plugin.settings().class_filter, "Gem");
    assert_eq!(h.text("ClassSelected"), "Gem");
    assert_eq!(h.texts("RowNames"), ["Gem C", "Gem B", "Gem A"]);
    // A heading picks nothing.
    h.type_text("SetClass", "— Equipment —");
    assert_eq!(h.plugin.settings().class_filter, "Gem");

    h.type_text("SetNameFilter", "gem b");
    assert_eq!(h.texts("RowNames"), ["Gem B"]);
    assert_eq!(h.text("NameFilter"), "gem b");
    assert_eq!(h.text("PreviewSummary"), "1 item · 1 need identify");
    h.type_text("SetNameFilter", "");
    h.type_text("SetClass", "None");
    assert_eq!(h.plugin.settings().class_filter, "");
    assert_eq!(h.texts("RowNames").len(), 4);

    // A filter /ms set ocfilter gave that is none of the choices.
    h.ms("set ocfilter ge");
    h.settle();
    assert_eq!(h.text("ClassSelected"), "Custom: ge");
    assert_eq!(h.texts("ClassItems").last().unwrap(), "Custom: ge");
    assert_eq!(h.texts("RowNames").len(), 3);

    h.act("SetStartSlot", Av::Int(3));
    assert_eq!(h.plugin.settings().start_slot, 3);
    assert_eq!(h.value("StartSlot"), TypedValue::Int(3));
    assert_eq!(h.saved().start_slot, 3);
}

#[test]
fn the_preview_shows_the_end_result_with_icons_values_and_states() {
    let mut h = window();
    // Every item goes in at the start slot, pushing the earlier ones down,
    // so the items end up in the reverse of the move order (Breastplate,
    // A, B, C): the list shows that end result, each row at its slot.
    assert_eq!(h.texts("RowNumbers"), ["0", "1", "2", "3"]);
    assert_eq!(
        h.text("OrderNote"),
        "Moves happen bottom to top; the list shows the end result."
    );
    // The icon column carries the item ids (the client composes each one's
    // inventory icon).
    assert_eq!(
        h.value("RowIcons"),
        TypedValue::UintList(vec![C, B, A, PLATE])
    );
    assert_eq!(h.text("Column0"), "AL");
    assert_eq!(h.text("Column1"), "");
    assert_eq!(h.texts("RowValues0"), ["10", "20", "30", "50"]);
    assert_eq!(
        h.texts("RowStates"),
        ["Needs ID", "Needs ID", "Ready", "Ready"]
    );
    let palette = window::Palette::CLASSIC;
    assert_eq!(
        h.value("RowStateColors"),
        TypedValue::UintList(vec![
            window::NEEDS_ID_COLOR,
            window::NEEDS_ID_COLOR,
            palette.text,
            palette.text
        ])
    );
    assert_eq!(h.text("PreviewSummary"), "4 items · 2 need identify");
    assert_eq!(
        h.text("MeterText"),
        "Ready — 4 items to Main pack, 2 to identify first"
    );
    // A row picked in the list is the item shown there.
    h.act("SelectRow", Av::Int(0));
    assert_eq!(h.plugin.window().unwrap().inspected(), Some(C));
    // The numbers are the slots, from the start slot on.
    h.act("SetStartSlot", Av::Int(5));
    assert_eq!(h.texts("RowNumbers"), ["5", "6", "7", "8"]);
}

#[test]
fn giving_to_a_player_lists_the_give_order() {
    let mut h = window();
    h.sim.selected = Some(HORAN);
    h.type_text("SetTo", GIVE_TO_PLAYER);
    assert_eq!(h.plugin.dest(), HORAN);
    // A player's pack has no slot to aim at: the list is the order the
    // items are given in, numbered from 1.
    assert_eq!(
        h.texts("RowNames"),
        ["Breastplate", "Gem A", "Gem B", "Gem C"]
    );
    assert_eq!(h.texts("RowNumbers"), ["1", "2", "3", "4"]);
    assert_eq!(h.text("OrderNote"), "Items are given top to bottom.");
}

#[test]
fn a_run_lists_its_items_where_they_end_up_from_its_own_start_slot() {
    let mut h = window();
    h.type_text("SetClass", "Gem");
    h.type_text("SetTo", "Pack 1 · Pack 1 · 0 of 24");
    h.act("SetStartSlot", Av::Int(2));
    h.click("Run");
    // The setting changes; the run keeps the slot it started with.
    h.act("SetStartSlot", Av::Int(7));
    for _ in 0..40 {
        h.tick();
        if let Some(event) = h.sim.answer_appraisal() {
            h.send(event);
        }
        if h.sim.in_flight.is_some() {
            break;
        }
    }
    h.settle();
    // A moves first, so it ends up last.
    assert_eq!(h.texts("RowNames"), ["Gem C", "Gem B", "Gem A"]);
    assert_eq!(h.texts("RowStates"), ["Ready", "Ready", "Moving"]);
    assert_eq!(h.texts("RowNumbers"), ["2", "3", "4"]);
    // The run itself still keeps the move order.
    let rows = h.plugin.rows();
    assert_eq!(rows[0].id, A);
    assert_eq!(rows[0].state, mudsort::run::RowState::Moving);
}

#[test]
fn the_preview_follows_the_inventory_and_a_quiet_tick_sends_nothing() {
    let mut h = window();
    h.tick();
    let pushes = |h: &Harness| {
        h.sim
            .fake
            .calls
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    openac_plugin::Import::UiPanelSet | openac_plugin::Import::UiPanelSetTyped
                )
            })
            .count()
    };
    let before = pushes(&h);
    for _ in 0..5 {
        h.tick();
    }
    assert_eq!(pushes(&h), before, "quiet ticks pushed values");

    // A creature walking about changes nothing.
    h.send(Event::ObjectChanged(ObjectChange {
        object_id: 0x8000_9999,
        kind: ObjectChangeKind::Moved,
        revision: 1,
        changed_fields: 0,
        current: None,
    }));
    h.tick();
    assert_eq!(pushes(&h), before);

    // A new item in the main pack shows at once.
    h.sim
        .add_item(0x8000_4001, "Gem D", ObjectClass::Gem, ME, 40, true);
    let created = h.sim.objects.get(&0x8000_4001).cloned();
    h.send(Event::ObjectChanged(ObjectChange {
        object_id: 0x8000_4001,
        kind: ObjectChangeKind::Created,
        revision: 2,
        changed_fields: 0,
        current: created,
    }));
    h.settle();
    assert_eq!(
        h.texts("RowNames"),
        ["Gem C", "Gem B", "Gem A", "Gem D", "Breastplate"]
    );
    assert_eq!(pushes(&h), before + 1);
}

#[test]
fn start_and_stop_from_the_button_drive_the_run_and_the_meter() {
    let mut h = window();
    h.type_text("SetClass", "Gem");
    h.type_text("SetTo", "Pack 1 · Pack 1 · 0 of 24");
    assert_eq!(
        h.text("MeterText"),
        "Ready — 3 items to Pack 1 · Pack 1, 2 to identify first"
    );
    h.click("Run");
    assert_eq!(h.plugin.sorter().phase(), Phase::Identifying);
    assert_eq!(h.text("RunLabel"), "Stop");
    assert_eq!(h.text("Status"), "identifying…");
    assert_eq!(h.text("MeterText"), "Identifying… 1 of 3 ready");

    h.click("Run");
    assert_eq!(h.plugin.sorter().phase(), Phase::Idle);
    assert_eq!(h.text("RunLabel"), "Start sorting");
    assert_eq!(h.text("Status"), "");

    h.click("Run");
    // Identify both, build the list, send the first move.
    for _ in 0..20 {
        h.tick();
        if let Some(event) = h.sim.answer_appraisal() {
            h.send(event);
        }
        if h.sim.in_flight.is_some() {
            break;
        }
    }
    h.settle();
    assert_eq!(h.plugin.sorter().phase(), Phase::Moving);
    assert_eq!(h.text("Status"), "sorting…");
    assert_eq!(h.text("MeterText"), "Moving 1 of 3 to Pack 1 · Pack 1");
    assert_eq!(h.texts("RowStates"), ["Ready", "Ready", "Moving"]);

    h.run(40);
    assert_eq!(h.plugin.sorter().phase(), Phase::Done);
    // The last move's answer ended the run; the next refresh shows it.
    h.settle();
    assert_eq!(h.text("RunLabel"), "Sort again");
    assert_eq!(
        h.text("MeterText"),
        "Done — 3 items sorted into Pack 1 · Pack 1"
    );
    assert_eq!(h.value("MeterFill"), TypedValue::Float(1.0));
    assert_eq!(h.texts("RowStates"), ["Moved", "Moved", "Moved"]);
    assert_eq!(h.sim.contents(PACK1), ["Gem C", "Gem B", "Gem A"]);

    // Changing the recipe goes back to the preview.
    h.type_text("SetSortString", "NM");
    assert_eq!(h.text("RunLabel"), "Start sorting");
}

#[test]
fn a_run_that_cannot_start_says_why() {
    let mut h = window();
    h.ms("set source 12345");
    h.settle();
    assert!(h.text("MeterText").starts_with("Cannot sort: the source"));
    assert_eq!(h.text("FromSelected"), "(none)");
    h.click("Run");
    assert_eq!(h.plugin.sorter().phase(), Phase::Idle);
    assert!(
        h.chat()
            .last()
            .unwrap()
            .starts_with("[mudsort]: cannot sort: the source")
    );
}

#[test]
fn recipe_edits_update_the_sort_string_and_are_saved() {
    let mut h = window();
    h.type_text("SetSortString", "OC,AL-");
    assert_eq!(
        h.item_field("Chips", "Label"),
        ["Object class, low first", "Armor level, high first"]
    );
    h.click("ShowRecipe");
    assert_eq!(h.item_field("Recipe", "Code"), ["OC", "AL"]);
    assert_eq!(
        h.item_field("Recipe", "Direction"),
        ["Low to high", "High to low"]
    );
    assert_eq!(h.item_field("Recipe", "Category"), ["Computed", "Number"]);

    h.click("Recipe[1]/Flip");
    assert_eq!(sort_string(&h), "OC,AL");
    h.click("Recipe[1]/Up");
    assert_eq!(sort_string(&h), "AL,OC");
    h.click("Recipe[0]/Down");
    assert_eq!(sort_string(&h), "OC,AL");
    h.click("Available[0:NM]/Add");
    assert_eq!(sort_string(&h), "OC,AL,NM");
    h.click("Recipe[0]/Remove");
    assert_eq!(sort_string(&h), "AL,NM");
    h.click("Chips[1]/Flip");
    assert_eq!(sort_string(&h), "AL,NM-");
    assert_eq!(h.text("SortString"), "AL,NM-");
    h.click("ShowSort");
    assert_eq!(h.text("Column1"), "NM");
    h.click("ShowRecipe");

    h.act("SetReverse", Av::Bool(true));
    assert!(h.plugin.settings().reverse);
    assert!(h.flag("Reverse"));

    let saved = h.saved();
    assert_eq!(saved.sort_string, "AL,NM-");
    assert!(saved.reverse);

    h.click("CopySortString");
    assert_eq!(
        h.sim.fake.requests::<calls::ClientSetClipboard>(),
        ["AL,NM-".to_owned()]
    );
}

#[test]
fn a_sort_string_with_an_unknown_code_shows_the_warning() {
    let mut h = window();
    h.click("ShowRecipe");
    assert!(!h.flag("HasUnknownCodes"));
    h.type_text("SetSortString", "OC,ZZ,AL-");
    assert_eq!(sort_string(&h), "OC,ZZ,AL-");
    assert!(h.flag("HasUnknownCodes"));
    assert_eq!(h.text("UnknownCodes"), "Unknown code skipped: ZZ");
    assert_eq!(h.item_field("Recipe", "Code"), ["OC", "AL"]);
    h.type_text("SetSortString", "QQ,OC,ZZ");
    assert_eq!(h.text("UnknownCodes"), "Unknown codes skipped: QQ, ZZ");
    h.type_text("SetSortString", "OC");
    assert!(!h.flag("HasUnknownCodes"));
}

#[test]
fn the_key_picker_lists_keys_not_in_the_recipe_by_category_and_search() {
    let mut h = window();
    h.click("ShowRecipe");
    let common = h.item_field("Available", "Code");
    assert!(common.contains(&"OC".to_owned()));
    assert!(!common.contains(&"AL".to_owned()), "AL is in the recipe");
    assert!(
        common
            .iter()
            .all(|code| { mudsort::codes::by_code(code).is_some_and(|flag| flag.common) })
    );
    assert_eq!(
        h.item_field("Available", "Hint")[0],
        "Computed · ObjectClass"
    );

    h.act("SetCategory", Av::Int(2));
    assert_eq!(h.value("Category"), TypedValue::Int(2));
    assert!(
        h.item_field("Available", "Hint")
            .iter()
            .all(|hint| hint.starts_with("Text · "))
    );
    h.act("SetCategory", Av::Int(1));
    h.type_text("SetKeySearch", "armor");
    let found = h.item_field("Available", "Name");
    assert!(found.contains(&"Armor set".to_owned()));
    assert!(found.contains(&"Buffed armor level".to_owned()));
    assert!(found.iter().all(|n| n.to_lowercase().contains("armor")));
}

#[test]
fn presets_save_load_and_delete() {
    let mut h = window();
    h.click("ShowPresets");
    let names = h.item_field("Presets", "Name");
    assert_eq!(names, ["Everything", "Saved 1", "Saved 2", "Saved 3"]);

    // A blank name saves nothing.
    h.click("SavePreset");
    assert_eq!(h.plugin.settings().presets.len(), 4);

    h.type_text("SetPresetName", "Gems by armor");
    h.click("SavePreset");
    assert_eq!(
        h.plugin.settings().presets.last(),
        Some(&Preset::new("Gems by armor", "AL-"))
    );
    assert_eq!(h.text("PresetName"), "");
    // The current recipe's preset is framed in the accent colour.
    let frames = h.item_field("Presets", "Frame");
    let accent = format!("Uint({})", 0xFF00_0000 | window::Palette::CLASSIC.accent);
    assert_eq!(frames[4], accent);
    assert_ne!(frames[0], accent);

    h.click("ShowPresets");
    h.click("Presets[0]/Load");
    assert_eq!(sort_string(&h), DEFAULT);
    assert!(h.flag("SortTab"));

    // Enter in the name field saves too, replacing a preset of that name.
    h.act("SubmitPresetName", Av::Text("Gems by armor".to_owned()));
    assert_eq!(
        h.plugin.settings().presets.last(),
        Some(&Preset::new("Gems by armor", DEFAULT))
    );
    assert_eq!(h.plugin.settings().presets.len(), 5);

    h.click("ShowPresets");
    h.click("Presets[1]/Delete");
    assert_eq!(
        h.item_field("Presets", "Name"),
        ["Everything", "Saved 2", "Saved 3", "Gems by armor"]
    );
    assert_eq!(h.saved().presets.len(), 4);
}

#[test]
fn the_options_switches_are_saved() {
    let mut h = window();
    h.click("ShowOptions");
    assert!(h.flag("IdentifyOnLogin"));
    assert!(h.flag("Announce"));
    h.act("SetIdentifyOnLogin", Av::Bool(false));
    h.act("SetAnnounce", Av::Bool(false));
    assert!(!h.plugin.settings().identify_on_login);
    assert!(!h.plugin.settings().announce_when_done);
    assert!(!h.flag("IdentifyOnLogin"));
    assert!(!h.flag("Announce"));
    let saved = h.saved();
    assert!(!saved.identify_on_login);
    assert!(!saved.announce_when_done);
}

#[test]
fn a_preview_row_or_the_world_selection_fills_the_inspector() {
    let mut h = window();
    h.click("ShowOptions");
    assert_eq!(h.text("InspectName"), "Nothing selected");
    assert_eq!(h.value("InspectIcon"), TypedValue::Uint(0));

    h.click("ShowSort");
    h.act("SelectRow", Av::Int(2));
    assert_eq!(h.plugin.window().unwrap().inspected(), Some(A));
    assert_eq!(h.value("PreviewSelected"), TypedValue::Int(2));
    h.click("ShowOptions");
    assert_eq!(h.text("InspectName"), "Gem A");
    assert_eq!(h.text("InspectState"), "Gem · identified");
    assert_eq!(h.value("InspectIcon"), TypedValue::Uint(A));
    let codes = h.item_field("Inspect", "Code");
    let values = h.item_field("Inspect", "Value");
    let al = codes.iter().position(|c| c == "AL").unwrap();
    assert_eq!(values[al], "30");

    // An item selected in the world.
    h.sim.selected = Some(B);
    h.send(Event::SelectionChanged(SelectionChange {
        previous: Some(A),
        selected: Some(B),
        source: selection_source::MOUSE,
    }));
    h.settle();
    assert_eq!(h.text("InspectName"), "Gem B");
    assert_eq!(h.text("InspectState"), "Gem · not identified yet");
    // Selecting a player leaves the Inspector on the item.
    h.send(Event::SelectionChanged(SelectionChange {
        previous: Some(B),
        selected: Some(HORAN),
        source: selection_source::MOUSE,
    }));
    h.settle();
    assert_eq!(h.text("InspectName"), "Gem B");
}

#[test]
fn plus_in_the_inspector_adds_the_key() {
    let mut h = window();
    h.type_text("SetSortString", "OC");
    h.act("SelectRow", Av::Int(0));
    h.click("ShowOptions");
    let codes = h.item_field("Inspect", "Code");
    let can_add = h.item_field("Inspect", "CanAdd");
    let at = |code: &str| codes.iter().position(|c| c == code).unwrap();
    assert_eq!(can_add[at("OC")], "Bool(false)");
    assert_eq!(can_add[at("AL")], "Bool(true)");
    h.click("Inspect[3:AL]/Add");
    assert_eq!(sort_string(&h), "OC,AL");
    let can_add = h.item_field("Inspect", "CanAdd");
    assert_eq!(can_add[at("AL")], "Bool(false)");
    // Adding a key already there changes nothing.
    h.click("Inspect[3:AL]/Add");
    assert_eq!(sort_string(&h), "OC,AL");
}

#[test]
fn an_item_given_away_leaves_the_inspector_and_the_preview() {
    let mut h = window();
    h.act("SelectRow", Av::Int(3));
    h.click("ShowOptions");
    assert_eq!(h.text("InspectName"), "Breastplate");
    h.sim
        .owned
        .retain(|item: &InventoryItem| item.object_id != PLATE);
    h.send(Event::ObjectChanged(ObjectChange {
        object_id: PLATE,
        kind: ObjectChangeKind::Released,
        revision: 3,
        changed_fields: 0,
        current: None,
    }));
    h.settle();
    assert_eq!(h.text("InspectName"), "Nothing selected");
    h.click("ShowSort");
    assert_eq!(h.texts("RowNames"), ["Gem C", "Gem B", "Gem A"]);
}

#[test]
fn a_run_reads_nothing_more_while_it_waits_and_redraws_a_few_times_a_second() {
    let mut h = window();
    h.type_text("SetClass", "Gem");
    h.type_text("SetTo", "Pack 1 · Pack 1 · 0 of 24");
    h.click("Run");
    for _ in 0..40 {
        h.tick();
        if let Some(event) = h.sim.answer_appraisal() {
            h.send(event);
        }
        if h.sim.in_flight.is_some() {
            break;
        }
    }
    assert_eq!(h.plugin.sorter().phase(), Phase::Moving);
    h.settle();
    // The first move is in flight and unanswered: nothing changes, so the
    // window reads nothing and pushes nothing.
    let owned = h.calls(Import::ItemsOwned);
    let properties = h.calls(Import::ItemsProperties);
    let pushes = h.pushes();
    for _ in 0..40 {
        h.tick();
    }
    assert_eq!(h.calls(Import::ItemsOwned), owned);
    assert_eq!(h.calls(Import::ItemsProperties), properties);
    assert_eq!(h.pushes(), pushes);
}

#[test]
fn a_burst_of_inventory_changes_is_one_redraw() {
    let mut h = window();
    h.settle();
    let pushes = h.pushes();
    let owned = h.calls(Import::ItemsOwned);
    // An appraisal arriving every tick (the login identification).
    for id in [A, B, C, PLATE, A, B, C, PLATE, A, B] {
        let current = h.sim.objects.get(&id).cloned();
        h.send(Event::ObjectChanged(ObjectChange {
            object_id: id,
            kind: ObjectChangeKind::IdentReceived,
            revision: 9,
            changed_fields: 0,
            current,
        }));
        h.tick();
    }
    assert!(h.pushes() - pushes <= 1, "{} pushes", h.pushes() - pushes);
    assert!(h.calls(Import::ItemsOwned) - owned <= 4);
}

#[test]
fn a_closed_window_builds_nothing_until_it_opens() {
    let mut h = window();
    h.show_window(false);
    h.settle();
    let owned = h.calls(Import::ItemsOwned);
    h.sim
        .add_item(0x8000_4001, "Gem D", ObjectClass::Gem, ME, 40, true);
    let created = h.sim.objects.get(&0x8000_4001).cloned();
    h.send(Event::ObjectChanged(ObjectChange {
        object_id: 0x8000_4001,
        kind: ObjectChangeKind::Created,
        revision: 2,
        changed_fields: 0,
        current: created,
    }));
    for _ in 0..100 {
        h.tick();
    }
    assert_eq!(h.calls(Import::ItemsOwned), owned);
    assert_eq!(h.texts("RowNames").len(), 4);
    h.show_window(true);
    h.settle();
    assert_eq!(h.texts("RowNames").len(), 5);
}

#[test]
fn the_preview_is_built_only_while_the_sort_tab_shows() {
    let mut h = window();
    h.click("ShowPresets");
    h.settle();
    let owned = h.calls(Import::ItemsOwned);
    let properties = h.calls(Import::ItemsProperties);
    h.sim
        .add_item(0x8000_4001, "Gem D", ObjectClass::Gem, ME, 40, true);
    let created = h.sim.objects.get(&0x8000_4001).cloned();
    h.send(Event::ObjectChanged(ObjectChange {
        object_id: 0x8000_4001,
        kind: ObjectChangeKind::Created,
        revision: 2,
        changed_fields: 0,
        current: created,
    }));
    h.settle();
    assert_eq!(h.calls(Import::ItemsOwned), owned);
    assert_eq!(h.calls(Import::ItemsProperties), properties);
    h.click("ShowSort");
    assert_eq!(h.texts("RowNames").len(), 5);
}

#[test]
fn typing_is_saved_when_typing_pauses_or_the_field_is_left() {
    let mut h = window();
    h.settle();
    let writes = h.calls(Import::StorageWrite);
    for typed in ["g", "ge", "gem", "gem ", "gem b"] {
        h.type_text("SetNameFilter", typed);
        h.tick();
    }
    // The preview follows every keystroke; nothing is written yet.
    assert_eq!(h.texts("RowNames"), ["Gem B"]);
    assert_eq!(h.calls(Import::StorageWrite), writes);
    for _ in 0..window::SAVE_QUIET_TICKS {
        h.tick();
    }
    assert_eq!(h.calls(Import::StorageWrite), writes + 1);
    assert_eq!(h.saved().name_filter, "gem b");

    // Leaving the field (or Enter) writes at once.
    h.click("ShowRecipe");
    h.type_text("SetSortString", "NM");
    h.type_text("SetSortString", "NM-");
    assert_eq!(h.calls(Import::StorageWrite), writes + 1);
    h.type_text("CommitSortString", "NM-");
    assert_eq!(h.calls(Import::StorageWrite), writes + 2);
    assert_eq!(h.saved().sort_string, "NM-");
    // Nothing more is written once typing pauses.
    for _ in 0..=window::SAVE_QUIET_TICKS {
        h.tick();
    }
    assert_eq!(h.calls(Import::StorageWrite), writes + 2);
}

#[test]
fn typed_text_not_yet_saved_is_written_at_logoff() {
    let mut h = window();
    h.settle();
    h.type_text("SetNameFilter", "plate");
    h.send(Event::Logoff);
    assert_eq!(h.saved().name_filter, "plate");
}

#[test]
fn a_finished_run_is_gone_after_a_relog() {
    let mut h = window();
    h.type_text("SetTo", "Pack 1 · Pack 1 · 0 of 24");
    h.click("Run");
    h.run(80);
    h.settle();
    assert_eq!(h.text("RunLabel"), "Sort again");
    h.send(Event::Logoff);
    h.send(Event::LoginComplete);
    assert_eq!(h.plugin.sorter().phase(), Phase::Idle);
    assert!(h.plugin.rows().is_empty());
    h.settle();
    assert_eq!(h.text("RunLabel"), "Start sorting");
    assert_eq!(h.text("PreviewSummary"), "No items");
}

#[test]
fn a_recipe_without_keys_shows_no_preview_and_says_so() {
    let mut h = window();
    h.type_text("SetSortString", "ZZ");
    assert!(h.texts("RowNames").is_empty());
    assert_eq!(h.text("MeterText"), "The recipe has no keys");
    assert_eq!(h.text("PreviewSummary"), "");
    h.type_text("SetSortString", "");
    assert_eq!(h.text("MeterText"), "The recipe has no keys");
}
