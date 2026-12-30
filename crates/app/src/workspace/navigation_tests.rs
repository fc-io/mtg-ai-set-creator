use super::*;

#[gpui_kit::test]
fn ai_filter_navigation_switches_views_without_replacing_the_results(cx: &mut TestAppContext) {
    use crate::compare_view::Kind;
    let dir = set_folder(
        "name='Trees'\ncode='TRE'",
        &[
            (
                "pine",
                "name='Pine'\nmana_cost='{G}'\ntype_line='Creature — Treefolk'\nrules_text='Hexproof'\npower='2'\ntoughness='2'",
            ),
            (
                "bird",
                "name='Bird'\nmana_cost='{U}'\ntype_line='Creature — Bird'\nrules_text='Hexproof'\npower='1'\ntoughness='1'",
            ),
        ],
    );
    let (ws, cx) = open_on(dir.path(), cx);
    let ask = |message: &str, cx: &mut VisualTestContext| {
        ws.update_in(cx, |w, window, cx| w.agent.update(cx, |a, cx| a.focus(window, cx)));
        cx.simulate_input(message);
        cx.simulate_keystrokes("enter");
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.render_frame(cx));
        }
    };
    ask("show green hexproof in creature overview", cx);
    let result=ws.read_with(cx,|w,cx| {
        assert!(matches!(w.active_item(),Some(TabItem::Compare(v)) if v.read(cx).kind()==Kind::Creatures && v.read(cx).counts().0==1));
        w.filters.read(cx).ai.clone().unwrap()
    });
    ask("show the same cards in mana cost overview", cx);
    ws.read_with(cx,|w,cx| {
        assert!(matches!(w.active_item(),Some(TabItem::Compare(v)) if v.read(cx).kind()==Kind::ManaCosts && v.read(cx).counts().0==1));
        assert!(Arc::ptr_eq(w.filters.read(cx).ai.as_ref().unwrap(),&result));
    });
    ask("show the same cards in cards overview", cx);
    ws.read_with(cx, |w, cx| {
        assert!(matches!(w.active_item(), Some(TabItem::Cards(_))));
        assert!(Arc::ptr_eq(w.filters.read(cx).ai.as_ref().unwrap(), &result));
    });
}

#[gpui_kit::test]
fn ai_filter_explicit_creature_view_never_falls_back_to_unfiltered_cards(cx: &mut TestAppContext) {
    let dir = set_folder(
        "name='Grove'\ncode='GRV'",
        &[
            (
                "pine",
                "name='Pine'\nmana_cost='{G}'\ntype_line='Creature — Scout'\nrules_text='Hexproof'\npower='2'\ntoughness='2'",
            ),
            ("other", "name='Oak'\nmana_cost='{G}'\ntype_line='Creature — Treefolk'\npower='4'\ntoughness='4'"),
            ("ring", "name='Ring'\nmana_cost='{G}'\ntype_line='Artifact'\nrules_text='Hexproof'"),
        ],
    );
    let (ws, cx) = open_on(dir.path(), cx);
    for (message, expected, total) in
        [("show green hexproof in creature overview", 1, 2), ("show blue hexproof in creature overview", 0, 0)]
    {
        ws.update_in(cx, |w, window, cx| w.agent.update(cx, |a, cx| a.ask(message, window, cx)));
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.render_frame(cx));
        }
        ws.read_with(cx, |w, cx| {
            let Some(TabItem::Compare(v)) = w.active_item() else { panic!("{}", w.agent.read(cx).chat_text()) };
            assert_eq!(v.read(cx).counts().0, expected);
            assert_eq!(w.filters.read(cx).ai.as_ref().unwrap().paths.len(), total);
        });
    }
}
