//! A plugin's start: the plugins start side by side (review R17), one slow to start holding the others no
//! longer than itself; each is given its data folder (API 7).

use std::path::Path;

use super::PluginHost;

/// A plugin's data folder (API 7) is `settings\Plugins\<name>`, beside the logs' `settings\Logs`.
#[test]
fn a_plugins_data_folder_is_beside_the_logs() {
    let settings = Path::new("vc").join("settings");
    let host = PluginHost {
        logs: settings.join("Logs"),
        ..PluginHost::default()
    };
    assert_eq!(
        host.data_folder("netway"),
        settings.join("Plugins").join("netway")
    );
}

/// ADR-0033 L3: a plugin starts with its texts in the language chosen (its folder's file; API 12) and
/// reads them again when the language changes (FAR's `ReloadLanguage`), its items and its information
/// told anew (L4).
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_plugin_starts_in_the_language_chosen_and_reads_its_texts_again_when_it_changes() {
    use super::tests::{load, probe_with_markers};

    let temp = probe_with_markers(&["language"]);
    std::fs::write(
        temp.path().join("probe").join("ProbeRus.lng"),
        ".Language=Russian,Russian (Русский)\nProbeLanguage=\"По-русски\"\nProbeDescription=\"Модуль\"\n",
    )
    .unwrap();
    let settings = tempfile::tempdir().unwrap();
    let place = crate::lang::Place {
        program: settings.path().join("program"),
        settings: settings.path().to_path_buf(),
    };
    crate::lang::start("Russian", "Russian", place, "en");
    let mut host = load(temp.path(), &|_| true);
    assert_eq!(host.plugins.len(), 1, "{:?}", host.failures);
    let last = |host: &PluginHost| host.plugins[0].commands.last().cloned();
    assert_eq!(last(&host).as_deref(), Some("По-русски"));
    assert_eq!(host.plugins[0].info.description, "Модуль");

    host.language_changed("English");
    assert!(host.refresh_items(std::time::Duration::from_secs(10)));
    assert_eq!(last(&host).as_deref(), Some("In English"));
    assert_eq!(
        host.plugins[0].info.description, "The tests' plugin",
        "its information too"
    );
    host.language_changed("Russian");
    assert!(host.refresh_items(std::time::Duration::from_secs(10)));
    assert_eq!(last(&host).as_deref(), Some("По-русски"), "back at once");
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn plugins_slow_to_start_start_side_by_side() {
    use super::tests::{install_probe, load};
    use std::time::{Duration, Instant};

    let temp = tempfile::tempdir().unwrap();
    let names = ["slowa", "slowb", "slowc"];
    for name in names {
        let manifest = format!(
            r#"{{"name": "{name}", "version": "1", "api": {}, "library": "probe"}}"#,
            nc_plugin_api::API_VERSION
        );
        let place = install_probe(temp.path(), name, &manifest);
        std::fs::write(place.join("slow-start"), "").unwrap();
    }
    let started = Instant::now();
    let host = load(temp.path(), &|_| true);
    let took = started.elapsed();
    assert_eq!(host.plugins.len(), names.len(), "{:?}", host.failures);
    assert!(
        took < Duration::from_secs(5),
        "three starts of 2 s each took {took:?}: one after another"
    );
}
