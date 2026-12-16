//! Ferlo Lab (feature `lab`, docs/SPEC.md — "Ferlo Lab"): a build of its
//! own, beside the real Ferlo on the same computer, to try an island still
//! being drawn. It shares only the endpoint the agents' hooks call, so one of
//! the two runs at a time. Everything that would reach the real one (its
//! data, the relay its hooks call, the hooks, its place at login, its
//! updates) asks [`LAB`] first.

/// This build is Ferlo Lab.
pub const LAB: bool = cfg!(feature = "lab");

/// The app's name, as the system shows it.
pub const NAME: &str = if LAB { "Ferlo Lab" } else { "Ferlo" };

/// The hooks are the real Ferlo's: the Lab reads whether they are there, and
/// never writes them.
pub fn may_change_hooks() -> Result<(), String> {
    if LAB {
        return Err("Ferlo Lab does not change the hooks. Do it in Ferlo.".into());
    }
    Ok(())
}

/// The Lab found the endpoint taken: it says so before it quits, for it was
/// opened to be seen. The real Ferlo quits in silence, as it always did.
pub fn say_taken() {
    #[cfg(target_os = "macos")]
    if LAB {
        let (title, text) =
            if crate::language::current(&cortex_core::prefs::Prefs::default()) == "pt" {
                (
                    "O Ferlo já está aberto",
                    "O Ferlo Lab usa a mesma entrada dos agentes, então só um abre por vez. \
                 Encerre o Ferlo (ícone na barra de menus) e abra o Ferlo Lab de novo.",
                )
            } else {
                (
                    "Ferlo is already open",
                    "Ferlo Lab listens where Ferlo does, so only one of them opens at a time. \
                 Quit Ferlo (its icon in the menu bar), then open Ferlo Lab again.",
                )
            };
        // The texts go as arguments, never inside the script.
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run {theTitle, theText}",
                "-e",
                "display alert theTitle message theText",
                "-e",
                "end run",
                title,
                text,
            ])
            .stdout(std::process::Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with and without the feature: `cargo test -p cortex-app --features lab`.
    #[test]
    fn the_lab_keeps_its_own_data_and_never_the_real_relay() {
        let data = crate::hooks::data_dir().unwrap();
        let relay = crate::hooks::hook_binary_path().unwrap();
        let real = crate::hooks::ferlo_dir().unwrap();
        assert!(relay.starts_with(&data));
        assert_eq!(data == real, !LAB);
        assert_eq!(relay.starts_with(&real), !LAB);
    }

    #[test]
    fn the_lab_never_changes_the_hooks_opens_at_login_or_updates() {
        assert_eq!(may_change_hooks().is_err(), LAB);
        if LAB {
            let refused = may_change_hooks().unwrap_err();
            assert_eq!(crate::hooks::install("any").unwrap_err(), refused);
            assert_eq!(crate::hooks::uninstall("any").unwrap_err(), refused);
            assert_eq!(crate::hooks::preview().unwrap_err(), refused);
            assert_eq!(crate::hooks::preview_uninstall().unwrap_err(), refused);
            // Off as well: it would remove the real Ferlo's entry.
            assert!(crate::autostart::apply(true).is_err());
            assert!(crate::autostart::apply(false).is_err());
            let login = crate::autostart::status();
            assert!(!login.enabled && !login.available);
            assert!(!crate::updates::supported());
        }
    }

    /// The bundle's own file says the same (nothing here reads it at run time).
    #[test]
    fn the_lab_bundle_has_its_own_identity_and_no_update_address() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.lab.conf.json")).unwrap();
        let real: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["productName"], "Ferlo Lab");
        assert_ne!(conf["identifier"], real["identifier"]);
        assert_eq!(
            conf["plugins"]["updater"]["endpoints"],
            serde_json::json!([])
        );
        assert_eq!(NAME == "Ferlo Lab", LAB);
    }
}
