fn main() {
    // Listing the commands makes Tauri refuse them to any window that is not
    // granted them in capabilities/.
    let commands = tauri_build::AppManifest::new().commands(&[
        "saved",
        "change",
        "change_together",
        "probe",
        "add",
        "undo",
        "choose_section",
        "open_site",
        "sign_in",
        "show_sign_in",
        "cancel_sign_in",
        "known_semesters",
        "semesters",
        "choose_semester",
        "check",
        "include_crowdmark",
        "disconnect",
        "days",
        "set_event",
        "skip_event",
        "dates",
        "write_line",
        "remind",
        "note",
        "set_note",
        "target",
        "options",
        "set_alerts",
        "open_at_login",
        "forget_everything",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("failed to run tauri-build");
}
