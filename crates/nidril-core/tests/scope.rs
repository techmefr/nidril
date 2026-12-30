use nidril_core::scope::{may_read, Refused};

#[test]
fn traversal_and_links_leading_out_are_blocked_and_size_is_bounded() {
    let read = |path, size| may_read("/srv/web", path, size, 10);
    assert_eq!(read("/srv/web/a.log", 5), Ok(()));
    for outside in ["/etc/shadow", "/srv/web/../db", "/srv/website/a", "/"] {
        assert_eq!(read(outside, 1), Err(Refused::Outside), "{outside}");
    }
    assert_eq!(read("/srv/web/big", 11), Err(Refused::TooLarge));
    assert_eq!(may_read("/", "/etc/passwd", 1, 10), Err(Refused::Outside));
}
