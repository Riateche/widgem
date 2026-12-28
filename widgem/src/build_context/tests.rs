use {
    super::*,
    crate::{
        event::event_queue,
        widgets::{Label, Text},
    },
};

#[test]
fn built_refs_are_the_same_in_each_build() {
    let (sender, _queue) = event_queue(1);
    let widget = WidgetId::for_tests(1);
    let refs = |ctx: &mut BuildContext<'_>| {
        (
            ctx.new_ref::<Label>(),
            ctx.new_dyn_ref(),
            ctx.new_ref::<Text>(),
            ctx.new_ref::<Label>(),
            ctx.new_dyn_ref(),
        )
    };
    let first = refs(&mut BuildContext::new(widget, &sender));
    assert_eq!(first, refs(&mut BuildContext::new(widget, &sender)));

    // The references of one build are all different.
    let (label, erased, text, label2, erased2) = first;
    assert_ne!(label, label2);
    assert_ne!(erased, erased2);
    let ids = [
        label.id(),
        erased.id(),
        text.id(),
        label2.id(),
        erased2.id(),
    ];
    for (index, id) in ids.iter().enumerate() {
        assert!(!ids[..index].contains(id), "{index}");
    }
    assert_eq!(
        label2.id(),
        WidgetRefId::Built {
            widget,
            widget_type: Some(TypeId::of::<Label>()),
            index: 1
        }
    );

    // They differ from the references of another widget and from unique ones.
    let other = refs(&mut BuildContext::new(WidgetId::for_tests(2), &sender));
    assert_ne!(first, other);
    assert_ne!(label, WidgetRef::new());
    assert_ne!(erased, DynWidgetRef::new());
}
