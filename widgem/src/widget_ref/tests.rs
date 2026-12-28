use {super::*, crate::widgets::Label};

#[test]
fn each_reference_has_its_own_id() {
    let (a, b) = (WidgetRef::<Label>::new(), WidgetRef::<Label>::new());
    assert_ne!(a.id(), b.id());
    assert_ne!(a.id(), WidgetRef::<Label>::default().id());

    let (a, b) = (DynWidgetRef::new(), DynWidgetRef::new());
    assert_ne!(a.id(), b.id());
    assert_ne!(a.id(), DynWidgetRef::default().id());
}

#[test]
fn copies_have_the_same_id() {
    let typed = WidgetRef::<Label>::new();
    let copy = typed;
    #[allow(clippy::clone_on_copy)]
    let clone = typed.clone();
    assert_eq!(typed.id(), copy.id());
    assert_eq!(typed.id(), clone.id());

    let erased = DynWidgetRef::from(typed);
    assert_eq!(erased.id(), typed.id());
    let copy = erased;
    assert_eq!(erased.id(), copy.id());
}

#[test]
fn references_are_equal_if_their_ids_are() {
    let typed = WidgetRef::<Label>::new();
    assert_eq!(typed, typed);
    assert_ne!(typed, WidgetRef::new());
    let erased = DynWidgetRef::from(typed);
    assert_eq!(erased, DynWidgetRef::from(typed));
    assert_ne!(erased, DynWidgetRef::new());
    assert_ne!(Some(vec![erased]), Some(vec![DynWidgetRef::new()]));
}

#[test]
fn works_for_unsized_types_and_threads() {
    fn assert_send_sync<T: Send + Sync + Copy + 'static>(_: T) {}
    assert_send_sync(WidgetRef::<dyn crate::widget::Widget>::new());
    assert_send_sync(DynWidgetRef::new());
}

#[test]
fn debug() {
    let typed = WidgetRef::<Label>::new();
    assert_eq!(
        format!("{typed:?}"),
        format!("WidgetRef<widgem::widgets::label::Label>({:?})", typed.id())
    );
    let erased = DynWidgetRef::from(typed);
    assert_eq!(
        format!("{erased:?}"),
        format!("DynWidgetRef({:?})", typed.id())
    );
}
