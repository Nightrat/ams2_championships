use super::*;

/// Shaped like a real override manifest: a couple of liveries, a HELMET_OVERRIDE that carries no
/// NAME, TEXTURE elements whose NAME is a texture slot rather than a livery, and a commented-out
/// example of the kind Reiza's template ships with.
const MANIFEST: &str = r#"<USER_OVERRIDES>
    <LIVERY_OVERRIDE LIVERY="12" NAME="Shadow-Ford Cosworth #16 H-J. Stuck" BASELIVERY="Default">
        <PREVIEWIMAGE PATH="F1_1978_Season\preview16.dds" />
        <TEXTURE NAME="BODY" PATH="F1_1978_Season\body16.dds" />
    </LIVERY_OVERRIDE>
    <HELMET_OVERRIDE LIVERY="12" BASEHELMET="DEFAULT">
        <TEXTURE NAME="BODY_DIFF" PATH="F1_1978_Season\stuck_helmet.dds" />
    </HELMET_OVERRIDE>
    <LIVERY_OVERRIDE LIVERY="13" NAME="Arrows-Ford Cosworth #35 R. Patrese" BASELIVERY="Default">
        <TEXTURE NAME="BODY" PATH="F1_1978_Season\body35.dds" />
    </LIVERY_OVERRIDE>
    <!-- <LIVERY_OVERRIDE LIVERY="99" NAME="My Racing Team #12" BASELIVERY="Default">
      <TEXTURE NAME="BODY" PATH="myteam\body12.dds" />
    </LIVERY_OVERRIDE> -->
</USER_OVERRIDES>
"#;

#[test]
fn test_parse_manifest_reads_livery_names_only() {
    let names = parse_manifest_str(MANIFEST);
    assert_eq!(
        names,
        vec![
            "Shadow-Ford Cosworth #16 H-J. Stuck",
            "Arrows-Ford Cosworth #35 R. Patrese"
        ]
    );
}

#[test]
fn test_parse_manifest_ignores_texture_slot_names() {
    // TEXTURE elements carry NAME="BODY" etc; reading those would poison the livery set.
    let names = parse_manifest_str(MANIFEST);
    assert!(!names.iter().any(|n| n == "BODY" || n == "BODY_DIFF"));
}

#[test]
fn test_parse_manifest_ignores_commented_out_examples() {
    let names = parse_manifest_str(MANIFEST);
    assert!(!names.iter().any(|n| n.contains("My Racing Team")));
}

#[test]
fn test_parse_manifest_empty_input() {
    assert!(parse_manifest_str("<USER_OVERRIDES></USER_OVERRIDES>").is_empty());
}

fn set(items: &[&str]) -> std::collections::HashSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn test_phantom_liveries_flags_only_unmatched_entries() {
    let installed = set(&["Shadow #16 Stuck", "Arrows #35 Patrese"]);
    let roster = vec![
        "Shadow #16 Stuck".to_string(),
        "Shadow #17 Regazzoni".to_string(),
        "Arrows #35 Patrese".to_string(),
    ];
    let phantoms = phantom_liveries(Some(&installed), &roster).unwrap();
    assert_eq!(phantoms, set(&["Shadow #17 Regazzoni"]));
}

#[test]
fn test_phantom_liveries_unverifiable_when_nothing_matches() {
    // An unmodded class: its liveries are still sealed in the game's paks, so every entry
    // "missing" proves nothing. The user's Formula Renault file is exactly this case.
    let installed = set(&["Some Other Class #1 A. Driver"]);
    let roster = vec!["Formula Renault #4 X".to_string()];
    assert_eq!(phantom_liveries(Some(&installed), &roster), None);
}

#[test]
fn test_phantom_liveries_unverifiable_without_manifests() {
    assert_eq!(phantom_liveries(None, &["Anything".to_string()]), None);
    // An empty installed set can never match, so it lands in the same unverifiable case.
    let empty = std::collections::HashSet::new();
    assert_eq!(
        phantom_liveries(Some(&empty), &["Anything".to_string()]),
        None
    );
}

#[test]
fn test_phantom_liveries_empty_when_every_entry_matches() {
    let installed = set(&["A", "B", "C"]);
    let roster = vec!["A".to_string(), "B".to_string()];
    assert_eq!(
        phantom_liveries(Some(&installed), &roster),
        Some(std::collections::HashSet::new())
    );
}

#[test]
fn test_overrides_dir_is_derived_from_the_custom_ai_folder() {
    let ai = Path::new("D:/Games/Automobilista 2/UserData/CustomAIDrivers");
    let dir = overrides_dir(ai).unwrap();
    assert!(
        dir.ends_with("Vehicles/Textures/CustomLiveries/Overrides"),
        "{dir:?}"
    );
    assert!(dir.starts_with("D:/Games/Automobilista 2"), "{dir:?}");
}

#[test]
fn test_installed_livery_names_reads_manifests_and_skips_dist_templates() {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("ams2_liv_{ns}"));
    let ai_dir = root.join("UserData").join("CustomAIDrivers");
    let overrides = root
        .join("Vehicles")
        .join("Textures")
        .join("CustomLiveries")
        .join("Overrides");
    std::fs::create_dir_all(&ai_dir).unwrap();
    let model = overrides.join("formula_retro_g2");
    std::fs::create_dir_all(&model).unwrap();
    std::fs::write(model.join("formula_retro_g2.xml"), MANIFEST).unwrap();
    // The _dist template declares no real liveries and must be skipped.
    std::fs::write(
        model.join("formula_retro_g2_dist.xml"),
        r#"<USER_OVERRIDES>
        <LIVERY_OVERRIDE LIVERY=" ## " NAME="Template Entry" BASELIVERY="Default" />
        </USER_OVERRIDES>"#,
    )
    .unwrap();
    // A model folder with only a template contributes nothing.
    let bare = overrides.join("some_other_car");
    std::fs::create_dir_all(&bare).unwrap();
    std::fs::write(bare.join("some_other_car_dist.xml"), MANIFEST).unwrap();

    let names = installed_livery_names(&ai_dir).unwrap();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.contains("Arrows-Ford Cosworth #35 R. Patrese"));
    assert!(!names.contains("Template Entry"));

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_installed_livery_names_none_when_the_folder_is_missing() {
    let ai = std::env::temp_dir().join("ams2_no_such_install/UserData/CustomAIDrivers");
    assert_eq!(installed_livery_names(&ai), None);
}

#[test]
fn test_parse_manifest_reads_the_preview_each_entry_declares() {
    let entries = parse_manifest_entries(MANIFEST);
    assert_eq!(
        entries[0].preview.as_deref(),
        Some(r"F1_1978_Season\preview16.dds")
    );
    // The second entry declares none, and must not inherit the first one's.
    assert_eq!(entries[1].preview, None);
}

#[test]
fn test_a_preview_belongs_to_the_entry_it_sits_inside() {
    // A self-closing entry has no body at all, so the next entry's preview is not its own.
    let xml = r#"<USER_OVERRIDES>
        <LIVERY_OVERRIDE LIVERY="1" NAME="Empty Seat" BASELIVERY="Default" />
        <LIVERY_OVERRIDE LIVERY="2" NAME="Real Car" BASELIVERY="Default">
            <PREVIEWIMAGE PATH="skins\two.dds" />
        </LIVERY_OVERRIDE>
    </USER_OVERRIDES>"#;
    let entries = parse_manifest_entries(xml);
    assert_eq!(entries[0].preview, None);
    assert_eq!(entries[1].preview.as_deref(), Some(r"skins\two.dds"));
}

/// A throwaway install holding the given `<model>/<model>.xml` manifests, returned as its
/// `CustomAIDrivers` path and a guard to delete it by.
fn install_with(manifests: &[(&str, &str)]) -> (PathBuf, PathBuf) {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("ams2_prev_{ns}"));
    let ai_dir = root.join("UserData").join("CustomAIDrivers");
    std::fs::create_dir_all(&ai_dir).unwrap();
    for (model, xml) in manifests {
        let dir = overrides_dir(&ai_dir).unwrap().join(model);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{model}.xml")), xml).unwrap();
    }
    (ai_dir, root)
}

fn manifest_of(entries: &[(&str, &str)]) -> String {
    let body: String = entries
        .iter()
        .map(|(name, preview)| {
            format!(
                "<LIVERY_OVERRIDE LIVERY=\"1\" NAME=\"{name}\">\
                 <PREVIEWIMAGE PATH=\"Previews\\{preview}\" /></LIVERY_OVERRIDE>"
            )
        })
        .collect();
    format!("<USER_OVERRIDES>{body}</USER_OVERRIDES>")
}

#[test]
fn test_a_preview_path_is_rooted_at_the_overrides_folder() {
    let (ai_dir, root) = install_with(&[("brabham_bt46", &manifest_of(&[("Lauda", "one.dds")]))]);
    let previews = installed_liveries(&ai_dir)
        .unwrap()
        .previews_for(&["Lauda".to_string()]);
    // Forward-slashed and prefixed by the model, so one path answers from the Overrides root
    // rather than from whichever manifest happened to declare it.
    assert_eq!(
        previews.get("Lauda").map(String::as_str),
        Some("brabham_bt46/Previews/one.dds")
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_name_two_models_share_goes_to_the_one_the_rest_of_the_roster_is_in() {
    // "Senna" is declared by both McLarens, exactly as the real 1991 and 1992 manifests do.
    // Only the rest of the roster can say which season is being raced.
    let (ai_dir, root) = install_with(&[
        (
            "mclaren_mp46",
            &manifest_of(&[("Senna", "91.dds"), ("Berger 91", "91b.dds")]),
        ),
        (
            "mclaren_mp47",
            &manifest_of(&[("Senna", "92.dds"), ("Berger 92", "92b.dds")]),
        ),
    ]);
    let index = installed_liveries(&ai_dir).unwrap();

    let ninety_two = index.previews_for(&["Senna".to_string(), "Berger 92".to_string()]);
    assert_eq!(
        ninety_two.get("Senna").map(String::as_str),
        Some("mclaren_mp47/Previews/92.dds")
    );
    let ninety_one = index.previews_for(&["Senna".to_string(), "Berger 91".to_string()]);
    assert_eq!(
        ninety_one.get("Senna").map(String::as_str),
        Some("mclaren_mp46/Previews/91.dds")
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_roster_name_nothing_declares_has_no_preview() {
    let (ai_dir, root) = install_with(&[("brabham_bt46", &manifest_of(&[("Lauda", "one.dds")]))]);
    let previews = installed_liveries(&ai_dir)
        .unwrap()
        .previews_for(&["Lauda".to_string(), "Nobody At All".to_string()]);
    assert_eq!(previews.len(), 1);
    assert!(!previews.contains_key("Nobody At All"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_stock_livery_counts_only_while_its_model_has_no_manifest() {
    // The 1989 McLarens bind to Reiza's own "McLaren MP4/5 #1/#2" (seen in game): their model
    // has no manifest. The BT52's "Brabham BT52 #5" did not, under the 1984 pack's manifest.
    let roster = "<custom_ai_drivers>\
        <driver livery_name=\"McLaren MP4/5 #1\"><!-- livery: stock mclaren_mp45 --><name>A</name></driver>\
        <driver livery_name=\"Brabham BT52 #5\"><!-- livery: stock brabham_bt52 --><name>B</name></driver>\
        <driver livery_name=\"Lola #29\"><!-- livery: stock ../evil --><name>C</name></driver>\
        <driver livery_name=\"Lola #30\"><!-- livery: stock --><name>D</name></driver>\
        <driver livery_name=\"Ferrari #1\"><name>E</name></driver>\
        </custom_ai_drivers>";
    assert_eq!(
        crate::roster::custom_ai::stock_liveries_str(roster),
        vec![
            ("McLaren MP4/5 #1".to_string(), "mclaren_mp45".to_string()),
            ("Brabham BT52 #5".to_string(), "brabham_bt52".to_string()),
        ]
    );

    let (ai_dir, root) = install_with(&[
        ("brabham_bt52", &manifest_of(&[("RAM #9", "ram9.dds")])),
        ("ferrari", &manifest_of(&[("Ferrari #1", "f1.dds")])),
    ]);
    // Reiza's template beside an otherwise empty model folder is not a manifest.
    let mp45 = overrides_dir(&ai_dir).unwrap().join("mclaren_mp45");
    std::fs::create_dir_all(&mp45).unwrap();
    std::fs::write(mp45.join("mclaren_mp45_dist.xml"), "<USER_OVERRIDES/>").unwrap();
    let overrides = overrides_dir(&ai_dir).unwrap();
    assert_eq!(stock_names(&overrides, roster), vec!["McLaren MP4/5 #1".to_string()]);

    // A roster in the Custom AI folder vouches for its stock liveries in the installed index,
    // so the phantom check passes the McLaren and still flags the BT52's name.
    std::fs::write(ai_dir.join("F-Classic_Gen3.xml"), roster).unwrap();
    std::fs::write(ai_dir.join("F-Classic_Gen3.xml.bak"), roster.replace("MP4/5 #1", "MP4/5 #9"))
        .unwrap();
    let names = installed_livery_names(&ai_dir).unwrap();
    assert!(names.contains("McLaren MP4/5 #1"));
    assert!(!names.contains("McLaren MP4/5 #9"), "only *.xml rosters are read");
    let phantoms = phantom_liveries(
        Some(&names),
        &["McLaren MP4/5 #1".to_string(), "Brabham BT52 #5".to_string(), "Ferrari #1".to_string()],
    )
    .unwrap();
    assert_eq!(phantoms, set(&["Brabham BT52 #5"]));
    std::fs::remove_dir_all(&root).ok();
}
