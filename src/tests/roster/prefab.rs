use super::*;

const SEASONS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/custom_ai_files_with_perf_scalars");

/// A fake AMS2 install: `<root>/UserData/CustomAIDrivers` and the `Overrides` folder two levels
/// up, where [`liveries::overrides_dir`] looks.
fn install(tag: &str) -> (PathBuf, PathBuf) {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("ams2_prefab_{tag}_{ns}"));
    let ai_dir = root.join("UserData").join("CustomAIDrivers");
    fs::create_dir_all(&ai_dir).unwrap();
    (root, ai_dir)
}

/// Declares `names` as installed liveries of `model`.
fn livery_mod(ai_dir: &Path, model: &str, names: &[String]) {
    let dir = liveries::overrides_dir(ai_dir).unwrap().join(model);
    fs::create_dir_all(&dir).unwrap();
    let body: String = names
        .iter()
        .enumerate()
        .map(|(i, n)| format!("<LIVERY_OVERRIDE LIVERY=\"{}\" NAME=\"{n}\" BASELIVERY=\"Default\"></LIVERY_OVERRIDE>\n", 51 + i))
        .collect();
    fs::write(dir.join(format!("{model}.xml")), format!("<USER_OVERRIDES>\n{body}</USER_OVERRIDES>")).unwrap();
}

fn liveries_of(p: &Prefab) -> Vec<String> {
    let mut names: Vec<String> = custom_ai::parse_seats_str(p.roster_text())
        .into_iter()
        .map(|s| s.livery)
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn test_every_season_folder_is_shipped() {
    let mut folders: Vec<String> = fs::read_dir(SEASONS_DIR)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    folders.sort();
    let mut shipped: Vec<String> = PREFABS.iter().map(|p| p.id.to_string()).collect();
    shipped.sort();
    assert_eq!(folders, shipped, "a season folder and PREFABS disagree");
}

#[test]
fn test_every_calendar_file_is_shipped() {
    // A calendar.txt not in CALENDARS would sit in its folder and never be enforced.
    for p in PREFABS {
        let on_disk = Path::new(SEASONS_DIR).join(p.id).join("calendar.txt").is_file();
        assert_eq!(on_disk, p.calendar_text().is_some(), "{}: calendar.txt and CALENDARS disagree", p.id);
    }
    assert!(CALENDARS.iter().all(|(id, _)| find(id).is_some()));
}

#[test]
fn test_every_shipped_season_is_a_full_grid_named_for_its_year() {
    for p in PREFABS {
        assert_eq!(p.id, format!("F1_{}", p.year), "{}", p.id);
        assert!(p.cars() >= 20, "{} fields only {} cars", p.id, p.cars());
        assert!(p.rounds > 0, "{}", p.id);
        assert!(p.roster_text().contains("<custom_ai_drivers"), "{}", p.id);
    }
    // Oldest first, as the picker lists them.
    assert!(PREFABS.windows(2).all(|w| w[0].year < w[1].year));
}

#[test]
fn test_every_shipped_roster_says_the_season_it_is() {
    // The performance headings read the season from the file, and a roster on another season's
    // cars (1985 on the 1986 ones) would otherwise be labelled by its car model alone.
    for p in PREFABS {
        assert_eq!(
            crate::roster::season_years::roster_season(p.roster_text()),
            Some(p.year),
            "{} must start with <!-- season: {} -->",
            p.id,
            p.year
        );
    }
}

#[test]
fn test_a_roster_signed_before_the_season_line_is_still_its_prepared_season() {
    let p = find("F1_1985").unwrap();
    let without: String = p
        .roster_text()
        .split_inclusive('\n')
        .filter(|l| !l.contains("<!-- season:"))
        .collect();
    assert_ne!(without.as_bytes(), p.roster);
    assert_eq!(matching(&p.file_name(), without.as_bytes()).map(|m| m.id), Some("F1_1985"));
    // Any other change is still a different roster.
    let edited = without.replacen("<race_skill>", "<race_skill>0", 1);
    assert!(matching(&p.file_name(), edited.as_bytes()).is_none());
}

#[test]
fn test_install_keeps_a_hand_made_roster_and_takes_the_baseline() {
    let (root, ai_dir) = install("install");
    let p = find("F1_1985").unwrap();
    let target = ai_dir.join(p.file_name());
    fs::write(&target, "<custom_ai_drivers><!-- mine --></custom_ai_drivers>").unwrap();

    p.install(&ai_dir).unwrap();
    assert_eq!(fs::read(&target).unwrap(), p.roster);
    assert_eq!(fs::read(custom_ai::baseline_path(&target)).unwrap(), p.roster);
    let prev = target.with_extension("xml.prev");
    assert!(fs::read_to_string(&prev).unwrap().contains("mine"));

    // Swapping one shipped season for another loses nothing, so the hand-made copy stays.
    find("F1_1986").unwrap().install(&ai_dir).unwrap();
    assert!(fs::read_to_string(&prev).unwrap().contains("mine"));
    assert_eq!(fs::read(&target).unwrap(), find("F1_1986").unwrap().roster);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_install_refuses_a_folder_that_is_not_there() {
    let (root, ai_dir) = install("nofolder");
    assert!(find("F1_1985").unwrap().install(&ai_dir.join("missing")).is_err());
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_manifest_edit_is_made_only_over_the_mods_own_file() {
    let p = find("F1_1984").unwrap();
    let m = &p.manifests[0];

    // The mod's own file, as unzipped (CRLF either way round must not matter) → replaced.
    let (root, ai_dir) = install("manifest");
    let overrides = liveries::overrides_dir(&ai_dir).unwrap();
    let path = overrides.join(m.model).join(format!("{}.xml", m.model));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let crlf: Vec<u8> = String::from_utf8_lossy(m.original).replace("\r\n", "\n").replace('\n', "\r\n").into_bytes();
    fs::write(&path, &crlf).unwrap();
    assert_eq!(m.state(&overrides), ManifestState::Original);
    p.install(&ai_dir).unwrap();
    assert_eq!(m.state(&overrides), ManifestState::Applied);
    fs::remove_dir_all(&root).ok();

    // Some other version of the mod → left exactly as it was.
    let (root, ai_dir) = install("manifest_foreign");
    let overrides = liveries::overrides_dir(&ai_dir).unwrap();
    let path = overrides.join(m.model).join(format!("{}.xml", m.model));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "<USER_OVERRIDES>someone else's</USER_OVERRIDES>").unwrap();
    assert_eq!(m.state(&overrides), ManifestState::Foreign);
    p.install(&ai_dir).unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("someone else's"));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_missing_liveries_counts_the_cars_the_install_cannot_field() {
    let p = find("F1_1985").unwrap();
    let names = liveries_of(p);

    let (root, ai_dir) = install("liveries_none");
    // No livery mod for it at all: cannot be told, the same as `phantom_liveries` says.
    assert_eq!(p.missing_liveries(&ai_dir), None);
    fs::remove_dir_all(&root).ok();

    let (root, ai_dir) = install("liveries_all");
    livery_mod(&ai_dir, "formula_classic_g1m1", &names);
    assert_eq!(p.missing_liveries(&ai_dir), Some(0));
    fs::remove_dir_all(&root).ok();

    let (root, ai_dir) = install("liveries_short");
    livery_mod(&ai_dir, "formula_classic_g1m1", &names[2..]);
    assert_eq!(p.missing_liveries(&ai_dir), Some(2));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_manifest_install_will_add_counts_as_present() {
    let p = find("F1_1984").unwrap();
    let m = &p.manifests[0];
    let added: Vec<String> = liveries::parse_manifest_entries(&String::from_utf8_lossy(m.edited))
        .into_iter()
        .map(|e| e.name)
        .filter(|n| !liveries::parse_manifest_entries(&String::from_utf8_lossy(m.original)).iter().any(|o| &o.name == n))
        .collect();
    assert!(!added.is_empty(), "the 1984 edit names the RAM cars");
    let others: Vec<String> = liveries_of(p).into_iter().filter(|n| !added.contains(n)).collect();

    let (root, ai_dir) = install("manifest_count");
    livery_mod(&ai_dir, "formula_retro_g3", &others);
    // The mod's own BT52 manifest is there, so installing will name the RAM cars.
    let dir = liveries::overrides_dir(&ai_dir).unwrap().join(m.model);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{}.xml", m.model)), m.original).unwrap();
    assert_eq!(p.missing_liveries(&ai_dir), Some(0));

    // A BT52 manifest this grid was not written for: the RAM cars will not race.
    fs::write(dir.join(format!("{}.xml", m.model)), "<USER_OVERRIDES></USER_OVERRIDES>").unwrap();
    let ram_cars = custom_ai::car_count(
        &custom_ai::parse_seats_str(p.roster_text())
            .into_iter()
            .filter(|s| added.contains(&s.livery))
            .collect::<Vec<_>>(),
    );
    assert_eq!(p.missing_liveries(&ai_dir), Some(ram_cars));
    fs::remove_dir_all(&root).ok();
}

/// Texture paths a manifest's `<TEXTURE PATH="…">` entries name, `/`-separated.
fn texture_paths(xml: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(xml);
    text.split("PATH=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(|p| p.replace('\\', "/"))
        .collect()
}

#[test]
fn test_every_texture_an_edit_adds_ships_with_it() {
    for p in PREFABS {
        for m in p.manifests {
            let theirs = texture_paths(m.original);
            let added: Vec<String> =
                texture_paths(m.edited).into_iter().filter(|t| !theirs.contains(t)).collect();
            for path in &added {
                assert!(
                    m.files.iter().any(|(rel, _)| rel == path) || m.mod_files.contains(&path.as_str()),
                    "{}: {} names {path}, which is neither shipped nor listed as the mod's",
                    p.id,
                    m.model
                );
            }
            // A mod file the edit no longer names is a stale entry, not a promise kept.
            for path in m.mod_files {
                assert!(
                    added.iter().any(|a| a == path),
                    "{}: {} lists {path} as the mod's, but the edit does not add it",
                    p.id,
                    m.model
                );
            }
            for (rel, bytes) in m.files {
                assert!(bytes.starts_with(b"DDS "), "{}: {rel} is not a DDS", p.id);
            }
        }
    }
}

#[test]
fn test_the_1985_ram_liveries_are_installed_with_the_edit_and_not_over_another_version() {
    let p = find("F1_1985").unwrap();
    let m = &p.manifests[0];
    assert!(!m.files.is_empty());

    let (root, ai_dir) = install("ram_liveries");
    let dir = liveries::overrides_dir(&ai_dir).unwrap().join(m.model);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{}.xml", m.model)), m.original).unwrap();
    p.install(&ai_dir).unwrap();
    for (rel, bytes) in m.files {
        assert_eq!(fs::read(dir.join(rel)).unwrap(), *bytes, "{rel}");
    }
    fs::remove_dir_all(&root).ok();

    let (root, ai_dir) = install("ram_liveries_foreign");
    let dir = liveries::overrides_dir(&ai_dir).unwrap().join(m.model);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{}.xml", m.model)), "<USER_OVERRIDES/>").unwrap();
    p.install(&ai_dir).unwrap();
    for (rel, _) in m.files {
        assert!(!dir.join(rel).exists(), "{rel} written beside a manifest it does not belong to");
    }
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_every_shipped_preview_is_one_the_performance_tabs_can_show() {
    for p in PREFABS {
        for m in p.manifests {
            for (rel, bytes) in m.files.iter().filter(|(rel, _)| rel.contains("preview")) {
                let png = crate::roster::livery_image::dds_thumbnail_png(bytes, 320)
                    .unwrap_or_else(|e| panic!("{}: {rel}: {e}", p.id));
                assert!(png.starts_with(b"\x89PNG"), "{}: {rel}", p.id);
            }
        }
    }
}

#[test]
fn test_livery_drift_names_what_moved_and_restoring_puts_it_back() {
    let p = find("F1_1985").unwrap();
    let m = &p.manifests[0];
    let (root, ai_dir) = install("drift");
    let dir = liveries::overrides_dir(&ai_dir).unwrap().join(m.model);
    fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join(format!("{}.xml", m.model));
    fs::write(&manifest, m.original).unwrap();
    p.install(&ai_dir).unwrap();
    assert_eq!(p.livery_drift(&ai_dir), Some(vec![]));

    // A texture deleted and another repainted.
    let (gone, _) = m.files[0];
    let (changed, _) = m.files[1];
    fs::remove_file(dir.join(gone)).unwrap();
    fs::write(dir.join(changed), b"DDS repainted").unwrap();
    assert_eq!(
        p.livery_drift(&ai_dir).unwrap(),
        vec![
            LiveryDrift::File { path: format!("{}/{gone}", m.model), missing: true },
            LiveryDrift::File { path: format!("{}/{changed}", m.model), missing: false },
        ]
    );
    p.restore_liveries(&ai_dir).unwrap();
    assert_eq!(p.livery_drift(&ai_dir), Some(vec![]));

    // The mod updated over the edit: its own manifest is back, and restoring re-applies it.
    fs::write(&manifest, m.original).unwrap();
    let path = format!("{0}/{0}.xml", m.model);
    assert_eq!(p.livery_drift(&ai_dir).unwrap(), vec![LiveryDrift::Reverted { path: path.clone() }]);
    assert!(p.livery_drift(&ai_dir).unwrap()[0].restorable());
    p.restore_liveries(&ai_dir).unwrap();
    assert_eq!(p.livery_drift(&ai_dir), Some(vec![]));

    // Another version, or none at all: said, but not the app's to write over.
    fs::write(&manifest, "<USER_OVERRIDES/>").unwrap();
    let drift = p.livery_drift(&ai_dir).unwrap();
    assert_eq!(drift, vec![LiveryDrift::Replaced { path: path.clone(), missing: false }]);
    assert!(!drift[0].restorable());
    p.restore_liveries(&ai_dir).unwrap();
    assert_eq!(fs::read_to_string(&manifest).unwrap(), "<USER_OVERRIDES/>");
    fs::remove_file(&manifest).unwrap();
    assert_eq!(
        p.livery_drift(&ai_dir).unwrap(),
        vec![LiveryDrift::Replaced { path, missing: true }]
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_season_with_no_manifest_edit_never_drifts() {
    let (root, ai_dir) = install("no_drift");
    fs::create_dir_all(liveries::overrides_dir(&ai_dir).unwrap()).unwrap();
    assert_eq!(find("F1_1986").unwrap().livery_drift(&ai_dir), Some(vec![]));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_every_manifest_edit_is_checked_for_drift_not_only_the_textured_ones() {
    // 1984 ships a manifest edit with no textures (the BT52's stock white liveries named for RAM):
    // the manifest alone has to be watched.
    for p in PREFABS.iter().filter(|p| !p.manifests.is_empty()) {
        let (root, ai_dir) = install(&format!("drift_{}", p.id));
        let overrides = liveries::overrides_dir(&ai_dir).unwrap();
        for m in p.manifests {
            fs::create_dir_all(overrides.join(m.model)).unwrap();
            fs::write(overrides.join(m.model).join(format!("{}.xml", m.model)), m.original).unwrap();
        }
        p.install(&ai_dir).unwrap();
        assert_eq!(p.livery_drift(&ai_dir), Some(vec![]), "{}", p.id);
        for m in p.manifests {
            fs::write(overrides.join(m.model).join(format!("{}.xml", m.model)), m.original).unwrap();
        }
        let reverted: Vec<LiveryDrift> = p
            .manifests
            .iter()
            .map(|m| LiveryDrift::Reverted { path: format!("{0}/{0}.xml", m.model) })
            .collect();
        assert_eq!(p.livery_drift(&ai_dir), Some(reverted), "{}", p.id);
        p.restore_liveries(&ai_dir).unwrap();
        assert_eq!(p.livery_drift(&ai_dir), Some(vec![]), "{}", p.id);
        fs::remove_dir_all(&root).ok();
    }
    assert!(find("F1_1984").unwrap().manifests.iter().any(|m| m.model == "brabham_bt52"));
}
