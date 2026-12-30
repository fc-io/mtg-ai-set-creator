use super::super::{
    TabItem, Workspace,
    set_views_tests::{open_on, set_folder},
};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Modifiers, TestAppContext};

#[gpui_kit::test]
fn magic_card_tabs_cannot_be_unlocked_or_written(cx: &mut TestAppContext) {
    let dir = set_folder(
        "name='Original'\ncode='ICE'\n[scryfall]\nset='ice'\n",
        &[("bolt", "name='Bolt'\ntype_line='Instant'\n")],
    );
    let (view, cx) = open_on(dir.path(), cx);
    let root = view.read_with(cx, |v, cx| v.root(cx));
    let path = root.join("card/bolt.toml");
    view.update_in(cx, |v, window, cx| v.open_path(path.clone(), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let tab = view.read_with(cx, |v, _| match v.active_item() {
        Some(TabItem::Card(t)) => t.clone(),
        _ => panic!("card"),
    });
    tab.update_in(cx, |t, window, cx| {
        t.set_read_only(false, cx);
        assert!(t.is_read_only());
        t.set_text("name='Changed'", window, cx);
        t.write_now(cx);
        assert_eq!(t.file_text(cx).unwrap(), "name='Bolt'\ntype_line='Instant'\n");
    });
    let pos = cx.debug_bounds("original-duplicate").expect("copy action").center();
    cx.simulate_click(pos, Modifiers::default());
    cx.run_until_parked();
    assert!(view.read_with(cx, |v: &Workspace, _| v.set_dialog.is_some()));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "name='Bolt'\ntype_line='Instant'\n");
}

#[gpui_kit::test]
fn an_agent_cannot_modify_a_download_even_when_no_tab_is_open(cx: &mut TestAppContext) {
    let dir = set_folder("name='Original'\ncode='ICE'\n[scryfall]\nset='ice'\n", &[("bolt", "name='Bolt'\n")]);
    let (view, cx) = open_on(dir.path(), cx);
    let path = view.read_with(cx, |v, cx| v.root(cx)).join("card/bolt.toml");
    let result = view.update_in(cx, |w, window, cx| {
        let action = crate::agent::AgentAction::UpdateCard { path: path.clone(), text: "name='Changed'".into() };
        w.apply_agent_batch(vec![action], false, &card::attribution::AgentMark::default(), window, cx)
    });
    assert!(result.err().unwrap().to_string().contains("read-only"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "name='Bolt'\n");
}
