use super::*;
use crate::roster::prefab::{self, PREFABS};
use std::collections::BTreeMap;

fn temp(tag: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_livery_packs_{tag}_{ns}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A model folder under `overrides` declaring `names`, with a texture and Reiza's template.
fn pack(overrides: &Path, model: &str, names: &[&str]) {
    let dir = overrides.join(model);
    fs::create_dir_all(dir.join("Season")).unwrap();
    let body: String = names
        .iter()
        .map(|n| format!("<LIVERY_OVERRIDE LIVERY=\"51\" NAME=\"{n}\" BASELIVERY=\"Default\"></LIVERY_OVERRIDE>\n"))
        .collect();
    fs::write(dir.join(format!("{model}.xml")), format!("<USER_OVERRIDES>\n{body}</USER_OVERRIDES>")).unwrap();
    fs::write(dir.join(format!("{model}_01USA.xml")), "<USER_OVERRIDES/>").unwrap();
    fs::write(dir.join(format!("{model}_dist.xml")), "reiza's template").unwrap();
    fs::write(dir.join("Season").join("body1.dds"), b"DDS paint").unwrap();
}

fn first_livery(id: &str) -> String {
    let p = prefab::find(id).unwrap();
    custom_ai::parse_seats_str(p.roster_text())[0].livery.clone()
}

#[test]
fn test_a_folder_is_needed_when_it_declares_a_livery_a_prepared_season_names() {
    let overrides = temp("needed");
    let l1983 = first_livery("F1_1983");
    pack(&overrides, "formula_retro_g3m1", &[&l1983]);
    pack(&overrides, "some_gt_car", &["Not a season's livery #7"]);
    // Named by a season's manifest edit, whatever it declares.
    pack(&overrides, "brabham_bt52", &["Anything"]);
    let needed = needed(&overrides).unwrap();
    let models: Vec<&str> = needed.iter().map(|n| n.model.as_str()).collect();
    assert_eq!(models, ["brabham_bt52", "formula_retro_g3m1"]);
    assert!(needed[1].seasons.contains(&1983));
    assert_eq!(needed[0].seasons, [1984]);
    fs::remove_dir_all(&overrides).ok();
}

#[test]
fn test_a_selection_pack_is_needed_for_every_season_it_selects() {
    let overrides = temp("junior");
    pack(&overrides, "formula_junior", &[]);
    let needed = needed(&overrides).unwrap();
    assert_eq!(needed.len(), 1);
    let junior: Vec<u16> = PREFABS.iter().filter(|p| p.selection.is_some()).map(|p| p.year).collect();
    assert_eq!(needed[0].seasons, junior);
    fs::remove_dir_all(&overrides).ok();
}

#[test]
fn test_a_folder_is_all_of_its_files_but_reizas_template() {
    let overrides = temp("files");
    pack(&overrides, "lotus_98t", &["x"]);
    let rels: Vec<String> = files_of(&overrides, "lotus_98t")
        .unwrap()
        .into_iter()
        .map(|f| f.rel.to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(rels, ["lotus_98t/Season/body1.dds", "lotus_98t/lotus_98t.xml", "lotus_98t/lotus_98t_01USA.xml"]);
    fs::remove_dir_all(&overrides).ok();
}

/// An export of model `m` (as [`pack`] makes it) written to `<root>/out.zip`.
fn exported(root: &Path) -> (PathBuf, Vec<PlanFile>) {
    let from = root.join("from");
    pack(&from, "m", &["x"]);
    let files = files_of(&from, "m").unwrap();
    let needed = [Needed { model: "m".into(), seasons: vec![1990] }];
    let index = index_of(&needed, &BTreeMap::from([("m".to_string(), files.clone())]));
    let zip = root.join("out.zip");
    let mut steps = 0;
    let p = write_zip(&from, &files, &index, &zip, |_| steps += 1).unwrap();
    assert_eq!((steps, p.copied), (3, 3));
    assert!(!partial(&zip).exists());
    (zip, files)
}

#[test]
fn test_an_export_is_one_zip_of_the_folders_under_overrides_with_its_index() {
    let root = temp("zip");
    let (zip, _) = exported(&root);
    assert!(is_export(&zip));
    let names: Vec<String> = zip::Archive::open(&zip).unwrap().entries.into_iter().map(|e| e.name).collect();
    assert_eq!(
        names,
        ["livery_packs.json", "Overrides/m/Season/body1.dds", "Overrides/m/m.xml", "Overrides/m/m_01USA.xml"]
    );
    let export = open_export(&zip).unwrap();
    assert_eq!(export.index.models[0].model, "m");
    assert_eq!(export.index.models[0].seasons, [1990]);
    assert_eq!(export.files(), 3);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_unpacking_writes_what_is_missing_and_never_what_differs() {
    let root = temp("unpack");
    let (zip, files) = exported(&root);
    let to = root.join("game");
    fs::create_dir_all(to.join("m")).unwrap();
    fs::write(to.join("m").join("m.xml"), "the install's own").unwrap();
    fs::write(to.join("m").join("m_01USA.xml"), "<USER_OVERRIDES/>").unwrap();

    let mut export = open_export(&zip).unwrap();
    let p = unpack(&mut export, &to, |_| {}).unwrap();
    assert_eq!((p.copied, p.same, p.kept.clone()), (1, 1, vec!["m/m.xml".to_string()]));
    assert_eq!(fs::read_to_string(to.join("m").join("m.xml")).unwrap(), "the install's own");
    assert_eq!(fs::read(to.join("m").join("Season").join("body1.dds")).unwrap(), b"DDS paint");
    assert!(!to.join("m").join("m_dist.xml").exists());
    assert_eq!(p.bytes_done, files.iter().map(|f| f.len).sum::<u64>());
    // Nothing is left half-written beside a target.
    assert!(fs::read_dir(to.join("m")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".partial")));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn test_only_an_export_of_plain_folders_under_overrides_is_opened() {
    let root = temp("refused");
    let zip = root.join("a.zip");
    let write = |entries: &[(&str, &[u8])]| {
        let mut w = zip::Writer::create(&zip).unwrap();
        for (name, data) in entries {
            w.add(name, None, &mut &data[..], data.len() as u64).unwrap();
        }
        w.finish().unwrap();
    };
    write(&[("readme.txt", b"hi")]);
    assert!(!is_export(&zip));
    assert!(open_export(&zip).err().unwrap().contains("not a livery export"));
    let index = br#"{"format":1,"models":[{"model":"m","seasons":[],"files":1,"bytes":1}]}"#;
    for stray in ["Overrides/other/x.dds", "Overrides/m/../../evil.dll", "elsewhere/m/x.dds", "Overrides/m"] {
        write(&[("livery_packs.json", index), (stray, b"x")]);
        assert!(open_export(&zip).err().unwrap().contains("not part of a livery pack"), "{stray}");
    }
    write(&[("livery_packs.json", br#"{"format":1,"models":[{"model":"..","seasons":[],"files":0,"bytes":0}]}"#)]);
    assert!(open_export(&zip).is_err());
    write(&[("livery_packs.json", br#"{"format":2,"models":[]}"#)]);
    assert!(open_export(&zip).err().unwrap().contains("another version"));
    for bad in ["a/b", "a\\b", "C:", "", ".", ".."] {
        assert!(!plain_name(bad), "{bad}");
    }
    fs::remove_dir_all(&root).ok();
}
