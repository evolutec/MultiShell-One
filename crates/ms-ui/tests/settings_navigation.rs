use ms_ui::SettingsSection;

#[test]
fn navigation_exposes_each_settings_area_from_the_product_plan() {
    let titles: Vec<_> = SettingsSection::ALL
        .iter()
        .map(|section| section.title())
        .collect();

    for title in [
        "Profils",
        "Bureaux virtuels",
        "Écrans",
        "Taskbar",
        "Fond d’écran",
        "Icônes du bureau",
        "Zone de notification",
        "Menu Start",
        "Pills",
        "Alt+Tab",
        "Layouts de fenêtres",
        "Control Center",
        "Plugins et applications",
        "Diagnostics",
    ] {
        assert!(titles.contains(&title), "section manquante: {title}");
    }
}

#[test]
fn navigation_search_matches_titles_and_descriptions_case_insensitively() {
    let matches: Vec<_> = SettingsSection::ALL
        .into_iter()
        .filter(|section| section.matches_search("pIlLs"))
        .collect();

    assert_eq!(matches, vec![SettingsSection::Pills]);
    assert!(SettingsSection::Taskbar.matches_search("barre des tâches"));
}
