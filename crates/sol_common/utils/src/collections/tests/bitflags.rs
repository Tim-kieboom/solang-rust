use crate::bitflags;

bitflags! {
    pub struct Permissions: u8 {
        READ    = 1 << 0,
        WRITE   = 1 << 1,
        EXECUTE = 1 << 2,
    }
}

#[test]
fn test_basic_bitflag() {
    let r = Permissions::READ;
    let w = Permissions::WRITE;
    let rw = r | w;

    assert!(rw.contains(Permissions::READ));
    assert!(rw.contains(Permissions::WRITE));
    assert!(!rw.contains(Permissions::EXECUTE));

    let rx = Permissions::READ | Permissions::EXECUTE;
    let diff = rw ^ rx; // toggles READ and EXECUTE
    assert!(diff.contains(Permissions::WRITE));
    assert!(diff.contains(Permissions::EXECUTE));
    assert!(!diff.contains(Permissions::READ));
}
