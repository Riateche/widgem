use super::*;

fn bundle() -> ResourceOrigin {
    ResourceOrigin::bundle([("a.svg", &b"<svg/>"[..]), ("icons/b.png", &b"png"[..])])
}

fn themes_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("themes/default")
}

#[test]
fn bundle_returns_embedded_files() {
    let origin = bundle();
    assert_eq!(&*origin.load("a.svg").unwrap(), b"<svg/>");
    assert_eq!(&*origin.load("icons/b.png").unwrap(), b"png");
    let err = origin.load("c.svg").unwrap_err();
    assert!(err.to_string().contains("no such file in bundle"), "{err}");
}

#[test]
fn directory_reads_files() {
    let origin = ResourceOrigin::Directory(themes_dir());
    let data = origin.load("scroll_left.svg").unwrap();
    assert!(data.starts_with(b"<"));
    assert!(origin.load("missing.svg").is_err());
}

#[test]
fn path_must_stay_inside_the_origin() {
    let directory = ResourceOrigin::Directory(themes_dir());
    for origin in [bundle(), directory] {
        for path in [
            "",
            "../default/theme.css",
            "icons/../a.svg",
            "/etc/hosts",
            "./a.svg",
        ] {
            let err = origin.load(path).unwrap_err();
            assert!(err.to_string().contains("invalid resource path"), "{err}");
        }
    }
}

#[test]
fn debug_does_not_print_file_content() {
    assert_eq!(
        format!("{:?}", bundle()),
        r#"Bundle(["a.svg", "icons/b.png"])"#
    );
    assert_eq!(
        format!("{:?}", ResourceOrigin::Directory("themes".into())),
        r#"Directory("themes")"#
    );
}

#[test]
fn url_without_origin_cannot_be_loaded() {
    let url = StyleUrl::new("a.svg");
    assert_eq!(url.path(), "a.svg");
    assert!(url.origin().is_none());
    let err = url.load().unwrap_err();
    assert!(err.to_string().contains("resource origin"), "{err}");
}

#[test]
fn url_is_loaded_from_its_origin() {
    let origin = Arc::new(bundle());
    let url = StyleUrl::new("a.svg").with_origin(Arc::clone(&origin));
    assert_eq!(&*url.load().unwrap(), b"<svg/>");
    assert!(Arc::ptr_eq(url.origin().unwrap(), &origin));
}

#[test]
fn urls_are_equal_if_paths_and_origins_are_equal() {
    let origin = Arc::new(bundle());
    let url = StyleUrl::new("a.svg").with_origin(Arc::clone(&origin));
    assert_eq!(url, StyleUrl::new("a.svg").with_origin(origin));
    assert_eq!(url, StyleUrl::new("a.svg").with_origin(Arc::new(bundle())));
    assert_ne!(url, StyleUrl::new("a.svg"));
    assert_ne!(
        url,
        StyleUrl::new("a.svg").with_origin(Arc::new(ResourceOrigin::bundle([])))
    );
    assert_ne!(url, StyleUrl::new("b.svg").with_origin(Arc::new(bundle())));
}
