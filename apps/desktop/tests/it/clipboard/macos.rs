use bitwire_desktop::clipboard::Access;
use bitwire_desktop::clipboard::macos::access_of;
use objc2_app_kit::NSPasteboardAccessBehavior;

#[test]
fn only_always_deny_blocks() {
    assert_eq!(access_of(NSPasteboardAccessBehavior::AlwaysDeny), Access::Blocked);
    for behavior in [
        NSPasteboardAccessBehavior::Default,
        NSPasteboardAccessBehavior::Ask,
        NSPasteboardAccessBehavior::AlwaysAllow,
    ] {
        assert_eq!(access_of(behavior), Access::Allowed);
    }
}
