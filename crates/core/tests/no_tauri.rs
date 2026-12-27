/// The phone uses this crate too.
#[test]
fn core_does_not_depend_on_tauri_or_the_mac() {
    let manifest = include_str!("../Cargo.toml");
    assert!(!manifest.contains("tauri") && !manifest.contains("objc"));
}
