use super::*;
use std::path::PathBuf;
use crate::career::data_store::{ChampionshipStatus, Round};

/// A calendars folder with nothing in it: every season gets the calendar it ships.
fn no_overrides() -> PathBuf {
    std::env::temp_dir().join("ams2_calendars_none_that_does_not_exist")
}

/// A fresh, empty calendars folder.
fn overrides(tag: &str) -> PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!("ams2_calendars_{tag}_{ns}"))
}

fn season(prefab: Option<&str>, rounds: Vec<Vec<&str>>) -> Championship {
    Championship {
        id: "c1".into(),
        name: "1985".into(),
        status: ChampionshipStatus::Active,
        points_system: vec![9, 6, 4, 3, 2, 1],
        manufacturer_scoring: false,
        rounds: rounds
            .into_iter()
            .map(|ids| Round { session_ids: ids.into_iter().map(String::from).collect() })
            .collect(),
        session_ids: vec![],
        custom_ai_file: Some("F-Classic_Gen1.xml".into()),
        player_team: None,
        player_seat: None,
        planned_rounds: Some(16),
        team_lineage: Vec::new(),
        prefab: prefab.map(String::from),
    }
}

fn session(id: &str, session_type: u32, track: &str, layout: &str) -> RecordedSession {
    RecordedSession {
        id: id.into(),
        recorded_at: 1_700_000_000,
        track: track.into(),
        track_variation: layout.into(),
        car_name: String::new(),
        car_class: String::new(),
        session_type,
        results: vec![],
        lap_chart: vec![],
    }
}

fn round(location: &str, layouts: &[&str]) -> CalendarRound {
    CalendarRound {
        name: "Italian GP".into(),
        circuit: "Monza".into(),
        location: location.into(),
        layouts: layouts.iter().map(|l| l.to_string()).collect(),
    }
}

#[test]
fn test_a_round_matches_its_location_without_case_or_punctuation_and_only_its_layouts() {
    let monza = round("Monza", &["Monza_1991"]);
    assert!(monza.matches("Monza", "Monza_1991"));
    assert!(monza.matches("monza", "monza_1991"));
    assert!(!monza.matches("Monza", "Monza_1971"), "another layout of the circuit");
    assert!(!monza.matches("SpaFrancorchamps", "Monza_1991"), "another circuit");
    // A location given in part matches the game's longer name: Imola reports `ImolaAMS2`.
    assert!(round("Imola", &["Imola_GP_1988"]).matches("ImolaAMS2", "Imola_GP_1988"));
    assert!(round("Zandvoort", &["GP"]).matches("Zandvoort_Netherlands", "GP"));
    // No layouts listed: any layout of the circuit.
    assert!(round("Detroit", &[]).matches("Detroit", "detroit1991"));
    assert!(!round("Detroit", &[]).matches("Montreal", "Montreal_Historic"));
}

#[test]
fn test_parse_reads_rounds_and_refuses_a_malformed_line() {
    let cal = parse(
        "\u{feff}# comment\n\nItalian GP | Monza | Monza | Monza_1991, Monza_2005\n\
         Detroit GP | Detroit | Detroit |\n",
    )
    .unwrap();
    assert_eq!(cal.len(), 2);
    assert_eq!(cal[0].layouts, vec!["Monza_1991", "Monza_2005"]);
    assert!(cal[1].layouts.is_empty());
    assert!(parse("Italian GP | Monza | Monza\n").unwrap_err().contains("line 1"));
    assert!(parse("Italian GP | Monza |  | x\n").is_err(), "a location is required");
}

#[test]
fn test_every_shipped_calendar_is_one_round_per_race_of_its_season() {
    for p in crate::roster::prefab::PREFABS {
        let Some(text) = p.calendar_text() else { continue };
        let cal = parse(text).unwrap_or_else(|e| panic!("{}: {e}", p.id));
        assert_eq!(cal.len() as u32, p.rounds, "{}: one round per race", p.id);
    }
}

#[test]
fn test_the_1985_calendar_takes_the_circuits_as_the_game_reports_them() {
    // Location and layout exactly as AMS2 reported them in recorded sessions of this career.
    let cal = of_season(&season(Some("F1_1985"), vec![]), &no_overrides());
    let raced = [
        (0, "Jacarepagua", "Jacarepagua_Historic"),
        (1, "Cascais", "Cascais_1988"),
        (2, "ImolaAMS2", "Imola_GP_1988"),
        (3, "Azure_Circuit", "Azure_Circuit_2021"),
        (4, "Montreal", "Montreal_Historic"),
        (5, "Detroit", "detroit1991"),
        // A stand-in: AMS2 has no 1985 Paul Ricard (the mod is the modern layout).
        (6, "Hockenheim", "Hockenheim_1988"),
        (7, "Silverstone", "Silverstone_1975"),
        (8, "Nurburgring_2020", "Nurb_GP_2020"),
        (9, "Spielberg", "Spielberg_Historic"),
        (10, "Zandvoort_Netherlands", "GP"),
        (11, "Monza", "Monza_1991"),
        (12, "SpaFrancorchamps", "Spa_Francorchamps_1993"),
        (13, "BrandsHatch", "BrandsHatch_GP"),
        (14, "Kyalami", "Kyalami_Historic"),
        (15, "Adelaide", "Adelaide_Historic"),
    ];
    for (i, loc, layout) in raced {
        assert!(cal[i].matches(loc, layout), "round {}: {loc} {layout}", i + 1);
    }
    assert!(!cal[11].matches("Monza", "Monza_1971"), "1985 Monza had its chicanes");
    assert!(!cal[0].matches("Jacarepagua", "Jacarepagua_SHORT"));
    assert_eq!(cal[15].name, "Australian GP");
    assert!(!cal[15].matches("Adelaide", "Adelaide_Modern"), "the 1985 street circuit only");
}

#[test]
fn test_only_a_season_on_a_prepared_season_with_a_calendar_has_one() {
    assert_eq!(of_season(&season(Some("F1_1985"), vec![]), &no_overrides()).len(), 16);
    assert!(of_season(&season(None, vec![]), &no_overrides()).is_empty());
    assert_eq!(of_season(&season(Some("F1_1986"), vec![]), &no_overrides()).len(), 16);
    assert!(of_season(&season(Some("F1_1988"), vec![]), &no_overrides()).is_empty());
}

#[test]
fn test_the_next_round_is_the_first_without_a_race() {
    let sessions = vec![
        session("q1", 3, "Jacarepagua", "Jacarepagua_Historic"),
        session("r1", 5, "Jacarepagua", "Jacarepagua_Historic"),
        session("q2", 3, "Cascais", "Cascais_1988"),
    ];
    let cal = of_season(&season(Some("F1_1985"), vec![]), &no_overrides());
    assert_eq!(next_round(&season(Some("F1_1985"), vec![]), &cal, &sessions), Some(0));
    // Round 2 holds only its qualifying, so it is still the one to race.
    let champ = season(Some("F1_1985"), vec![vec!["q1", "r1"], vec!["q2"]]);
    assert_eq!(next_round(&champ, &cal, &sessions), Some(1));
    assert_eq!(next_round(&champ, &[], &sessions), None);
}

#[test]
fn test_a_session_joins_only_the_round_of_its_circuit() {
    let champ = season(Some("F1_1985"), vec![vec![], vec![]]);
    let cal = of_season(&champ, &no_overrides());
    let estoril = session("s", 3, "Cascais", "Cascais_1988");
    assert_eq!(refusal(&champ, &cal, 1, &estoril), None);
    let why = refusal(&champ, &cal, 0, &estoril).unwrap();
    assert!(why.contains("round 1 of “1985” is the Brazilian GP"), "{why}");
    assert!(why.contains("Jacarepaguá (layout Jacarepagua_Historic)"), "{why}");
    assert!(why.contains("recorded at Cascais (Cascais_1988)"), "{why}");
    // Past the calendar's end.
    assert!(refusal(&champ, &cal, 16, &estoril).unwrap().contains("has 16 rounds"));
    // No calendar: anything goes.
    let free = season(None, vec![vec![]]);
    assert_eq!(refusal(&free, &[], 0, &estoril), None);
}

#[test]
fn test_live_status_judges_the_loaded_circuit_against_the_next_round() {
    let sessions = vec![session("r1", 5, "Jacarepagua", "Jacarepagua_Historic")];
    let champ = season(Some("F1_1985"), vec![vec!["r1"]]);
    let (ok, text) = live_status(&champ, &of_season(&champ, &no_overrides()), &sessions, "Cascais", "Cascais_1988").unwrap();
    assert!(ok, "{text}");
    assert!(text.contains("round 2"), "{text}");
    let (ok, text) = live_status(&champ, &of_season(&champ, &no_overrides()), &sessions, "Monza", "Monza_1991").unwrap();
    assert!(!ok);
    assert!(text.starts_with("WRONG CIRCUIT — round 2"), "{text}");
    assert!(text.contains("Quit to the menu and pick Estoril (Cascais)"), "{text}");
    // The menu reports no circuit; a season with no calendar is told nothing.
    assert_eq!(live_status(&champ, &of_season(&champ, &no_overrides()), &sessions, "", ""), None);
    assert_eq!(live_status(&season(None, vec![]), &[], &sessions, "Monza", "Monza_1991"), None);
}

#[test]
fn test_the_users_calendar_wins_over_the_shipped_one_and_reset_brings_it_back() {
    let dir = overrides("wins");
    let mine = vec![round("Monza", &["Monza_1971"])];
    write_override(&dir, "F1_1985", &mine).unwrap();
    assert_eq!(of_prefab(&dir, "F1_1985"), mine);
    assert_eq!(of_season(&season(Some("F1_1985"), vec![]), &dir), mine);
    // A season that ships none can be given one.
    write_override(&dir, "F1_1988", &mine).unwrap();
    assert_eq!(of_prefab(&dir, "F1_1988").len(), 1);
    remove_override(&dir, "F1_1985").unwrap();
    assert_eq!(of_prefab(&dir, "F1_1985").len(), 16);
    remove_override(&dir, "F1_1985").unwrap(); // nothing left to remove is not an error
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_a_calendar_file_that_cannot_be_read_is_never_written_over_or_deleted() {
    let dir = overrides("unreadable");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("F1_1985.json");
    std::fs::write(&path, "{ not json").unwrap();
    assert!(read_override(&dir, "F1_1985").is_err());
    // The shipped calendar applies meanwhile.
    assert_eq!(of_prefab(&dir, "F1_1985").len(), 16);
    assert!(write_override(&dir, "F1_1985", &[round("Monza", &[])]).is_err());
    assert!(remove_override(&dir, "F1_1985").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    // A leading BOM is not a reason to refuse it.
    std::fs::write(&path, "\u{feff}{\"rounds\":[{\"name\":\"A\",\"circuit\":\"B\",\"location\":\"Monza\"}]}").unwrap();
    assert_eq!(read_override(&dir, "F1_1985").unwrap().unwrap()[0].layouts, Vec::<String>::new());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_tidy_trims_and_refuses_what_cannot_be_a_calendar() {
    let typed = CalendarRound {
        name: " Italian GP ".into(),
        circuit: "Monza ".into(),
        location: " Monza".into(),
        layouts: vec![" Monza_1991".into(), "".into(), "monza_1991".into()],
    };
    let tidied = tidy(vec![typed.clone()]).unwrap();
    assert_eq!(tidied[0], round("Monza", &["Monza_1991"]));
    assert!(tidy(vec![]).is_err());
    let unnamed = CalendarRound { name: " ".into(), ..typed.clone() };
    assert!(tidy(vec![typed.clone(), unnamed]).unwrap_err().contains("round 2 needs a name"));
    let nowhere = CalendarRound { location: "_-".into(), ..typed };
    assert!(tidy(vec![nowhere]).unwrap_err().contains("track location"));
}

#[test]
fn test_a_calendar_may_not_contradict_what_has_been_raced() {
    let sessions = vec![session("r1", 5, "Jacarepagua", "Jacarepagua_Historic")];
    let champ = season(Some("F1_1985"), vec![vec!["r1"], vec![]]);
    let shipped = of_season(&champ, &no_overrides());
    assert_eq!(contradiction(&champ, &shipped, &sessions), None);
    let moved = vec![round("Monza", &["Monza_1991"])];
    let why = contradiction(&champ, &moved, &sessions).unwrap();
    assert!(why.contains("round 1 of “1985” already holds a session recorded at Jacarepagua (Jacarepagua_Historic)"), "{why}");
    // Shortened below a round that holds sessions.
    let two = season(Some("F1_1985"), vec![vec![], vec!["r1"]]);
    let one = vec![round("Jacarepagua", &[])];
    assert!(contradiction(&two, &one, &sessions).unwrap().contains("only 1 round"));
}
#[test]
fn test_the_1986_stand_ins_are_all_raced_on_the_shipped_calendar() {
    let p = crate::roster::prefab::find("F1_1986").unwrap();
    let stand_ins = crate::roster::custom_ai::stand_ins_str(p.roster_text());
    assert_eq!(stand_ins.len(), 23);
    assert_eq!(stand_in_warnings(&shipped("F1_1986"), &stand_ins), Vec::<String>::new());
}

#[test]
fn test_the_1987_stand_ins_are_all_raced_on_the_shipped_calendar() {
    let p = crate::roster::prefab::find("F1_1987").unwrap();
    let stand_ins = crate::roster::custom_ai::stand_ins_str(p.roster_text());
    assert_eq!(stand_ins.len(), 4);
    assert_eq!(stand_in_warnings(&shipped("F1_1987"), &stand_ins), Vec::<String>::new());
}

#[test]
fn test_the_1961_stand_ins_are_all_raced_on_the_shipped_calendar() {
    // The pack's per-track blocks for base cars: Moss and Graham Hill at Monaco, Brabham's V8 at
    // Monza, Watkins Glen and the Nürburgring, Burgess in Gregory's car at the Nürburgring.
    let p = crate::roster::prefab::find("F1_1961").unwrap();
    let stand_ins = crate::roster::custom_ai::stand_ins_str(p.roster_text());
    assert_eq!(stand_ins.len(), 4);
    assert_eq!(stand_in_warnings(&shipped("F1_1961"), &stand_ins), Vec::<String>::new());
}

#[test]
fn test_the_1960s_calendars_race_the_period_circuits_and_say_their_stand_ins() {
    let cal = |id: &str| of_season(&season(Some(id), vec![]), &no_overrides());
    // Names the game reports where they were read (1985): the Azure Circuit, Zandvoort's mod,
    // Kyalami, Silverstone, Brands Hatch; the rest as the server lists their layouts.
    let c61 = cal("F1_1961");
    assert!(c61[0].matches("Azure_Circuit", "Azure_Circuit_2021"));
    assert!(c61[1].matches("Zandvoort_Netherlands", "GP"));
    assert!(c61[6].matches("Monza", "Monza_1971_10knc"), "1961 Monza ran the banking");
    assert!(!c61[6].matches("Monza", "Monza_1971"));
    assert!(c61[7].matches("Watkins_Glen", "Watkins_Glen_S"));
    assert!(!c61[7].matches("Watkins_Glen", "Watkins_Glen_GP"), "the short course of the 1960s");
    let c62 = cal("F1_1962");
    assert!(c62[6].matches("Monza", "Monza_1971"));
    assert!(c62[8].matches("Kyalami", "Kyalami_Historic"));
    assert!(c62[8].name.contains("South African"));
    // Rouen is a mod whose names are unread: any layout there.
    assert!(c62[3].matches("Rouen", "anything"));
    let c63 = cal("F1_1963");
    assert!(c63[4].matches("Silverstone", "Silverstone_1975_No_Chicane"));
    assert!(!c63[4].matches("Silverstone", "Silverstone_1975"), "no Woodcote chicane yet");
    let c64 = cal("F1_1964");
    assert!(c64[4].matches("BrandsHatch", "BrandsHatch_GP"));
    assert!(c64[6].matches("Spielberg", "Spielberg_Vintage"));
    let c65 = cal("F1_1965");
    assert!(c65[0].matches("Kyalami", "Kyalami_Historic"));
    // The two Nürburgring rounds of 1965 are told apart by layout.
    assert!(c65[3].matches("Nurburgring_1971", "Nurb_1971_Suds"));
    assert!(!c65[6].matches("Nurburgring_1971", "Nurb_1971_Suds"));
    assert!(c65[6].matches("Nurburgring_1971", "Nurb_1971_Nords"));
}

#[test]
fn test_stand_ins_are_warned_about_only_when_no_round_is_raced_at_their_circuit() {
    let p = crate::roster::prefab::find("F1_1985").unwrap();
    let stand_ins = crate::roster::custom_ai::stand_ins_str(p.roster_text());
    assert_eq!(stand_ins.len(), 5);
    let shipped = shipped("F1_1985");
    assert_eq!(stand_in_warnings(&shipped, &stand_ins), Vec::<String>::new());
    // Another layout of a circuit the stand-in lists: still there.
    let mut monza71 = shipped.clone();
    monza71[11].layouts = vec!["Monza_1971".into()];
    assert!(stand_in_warnings(&monza71, &stand_ins).is_empty());
    // The European GP moved from Brands Hatch: every stand-in set for it is named, and only
    // for the circuit it misses.
    let mut moved = shipped.clone();
    moved[13] = CalendarRound {
        name: "European GP".into(),
        circuit: "Silverstone".into(),
        location: "Silverstone".into(),
        layouts: vec!["Silverstone_1975".into()],
    };
    let warnings = stand_in_warnings(&moved, &stand_ins);
    assert_eq!(warnings.len(), 4, "{warnings:#?}");
    let streiff = warnings.iter().find(|w| w.starts_with("Philippe Streiff (stand-in in Ligier")).unwrap();
    assert!(streiff.contains("is set for BrandsHatch_GP, and no round"), "{streiff}");
    assert!(!streiff.contains("Monza"), "{streiff}");
    assert!(warnings.iter().any(|w| w.starts_with("John Watson (stand-in in McLaren-TAG #2)")));
    // No calendar takes any circuit.
    assert!(stand_in_warnings(&[], &stand_ins).is_empty());
}