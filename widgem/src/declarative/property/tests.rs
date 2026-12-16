use super::*;

#[test]
fn default() {
    let property = Property::<i32>::default();
    assert_eq!(*property.get(), 0);
    assert!(!property.is_specified());

    let property = Property::<String>::default();
    assert_eq!(property.get(), "");
    assert!(!property.is_specified());
}

#[test]
fn specified() {
    let property = Property::specified(5);
    assert_eq!(*property.get(), 5);
    assert!(property.is_specified());
    assert_eq!(property.into_inner(), 5);
}

#[test]
fn unspecified() {
    let property = Property::unspecified(5);
    assert_eq!(*property.get(), 5);
    assert!(!property.is_specified());
    assert_eq!(property.into_inner(), 5);
}

#[test]
fn set_if_unspecified_changes_unspecified() {
    let mut property = Property::unspecified(1);
    assert!(property.set_if_unspecified(2));
    assert_eq!(*property.get(), 2);
    assert!(!property.is_specified());
}

#[test]
fn set_if_unspecified_keeps_specified() {
    let mut property = Property::specified(1);
    assert!(!property.set_if_unspecified(2));
    assert_eq!(*property.get(), 1);
    assert!(property.is_specified());
}

#[test]
fn reconcile_takes_specified_value() {
    let mut property = Property::unspecified(1);
    property.reconcile(Property::specified(2));
    assert_eq!(property, Property::specified(2));

    let mut property = Property::specified(1);
    property.reconcile(Property::specified(2));
    assert_eq!(property, Property::specified(2));
}

#[test]
fn reconcile_resets_previously_specified_to_default() {
    let mut property = Property::specified(5);
    property.reconcile(Property::unspecified(0));
    assert_eq!(property, Property::unspecified(0));
}

#[test]
fn reconcile_retains_unspecified_value() {
    let mut property = Property::unspecified(0);
    assert!(property.set_if_unspecified(7));
    property.reconcile(Property::unspecified(0));
    assert_eq!(property, Property::unspecified(7));
}

#[test]
fn reconcile_sequence() {
    // Unspecified: the widget can change it.
    let mut property = Property::<String>::default();
    assert!(property.set_if_unspecified("typed".into()));

    // Becomes specified: the value is overwritten and locked.
    property.reconcile(Property::specified("fixed".into()));
    assert!(!property.set_if_unspecified("typed again".into()));
    assert_eq!(property.get(), "fixed");

    // No longer specified: reset to default and unlocked.
    property.reconcile(Property::default());
    assert_eq!(property, Property::default());
    assert!(property.set_if_unspecified("typed again".into()));

    // Remains unspecified: the value is retained.
    property.reconcile(Property::default());
    assert_eq!(property.get(), "typed again");
}

#[test]
fn debug() {
    assert_eq!(format!("{:?}", Property::specified(5)), "Specified(5)");
    assert_eq!(
        format!("{:?}", Property::unspecified("a")),
        r#"Unspecified("a")"#
    );
}

#[test]
fn reconcile_reports_modification() {
    let mut property = Property::unspecified(1);
    // Both unspecified: retained.
    assert_eq!(
        property.reconcile(Property::unspecified(2)),
        UpdateFlags::empty()
    );
    assert_eq!(
        property.reconcile(Property::specified(2)),
        UpdateFlags::data_modified
    );
    assert_eq!(
        property.reconcile(Property::specified(2)),
        UpdateFlags::empty()
    );
    assert_eq!(
        property.reconcile(Property::specified(3)),
        UpdateFlags::data_modified
    );
    // No longer specified: reset to the default value.
    assert_eq!(
        property.reconcile(Property::unspecified(0)),
        UpdateFlags::data_modified
    );
    assert_eq!(*property.get(), 0);
    assert_eq!(
        property.reconcile(Property::unspecified(0)),
        UpdateFlags::empty()
    );

    // Becoming specified with the same value is a modification.
    let mut property = Property::unspecified(1);
    assert_eq!(
        property.reconcile(Property::specified(1)),
        UpdateFlags::data_modified
    );
    assert!(property.is_specified());
}
