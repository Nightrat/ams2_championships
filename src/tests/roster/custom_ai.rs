use super::*;

const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!--Custom AI by jusk - F1 1967 Season
Some comment with a < in it just in case
-->
<custom_ai_drivers>
	<driver livery_name="Brabham-Repco #1 J. Brabham">
		<name>Jack Brabham</name>
		<country>AUS</country>
        <race_skill>0.93</race_skill>
	</driver>
	<driver livery_name="Brabham-Repco #1 J. Brabham" tracks="Kyalami_Historic">
        <qualifying_skill>0.98</qualifying_skill>
	</driver>
	<driver livery_name="Brabham-Repco #2 D. Hulme">
		<name>Denny Hulme</name>
		<country>NZL</country>
	</driver>
</custom_ai_drivers>
"#;

#[test]
fn test_parse_driver_teams_basic_mapping() {
    let map = parse_driver_teams_str(SAMPLE);
    // Only the team name is kept — car number and driver name are stripped.
    assert_eq!(map.get("Jack Brabham"), Some(&"Brabham-Repco".to_string()));
    assert_eq!(map.get("Denny Hulme"), Some(&"Brabham-Repco".to_string()));
}

#[test]
fn test_extract_team_name_strips_number_and_driver() {
    assert_eq!(
        extract_team_name("Brabham-Repco #1 J. Brabham"),
        "Brabham-Repco"
    );
}

#[test]
fn test_extract_team_name_strips_leading_year() {
    assert_eq!(extract_team_name("1986 AGS #31 - I. Capelli"), "AGS");
    assert_eq!(
        extract_team_name("1988 Eurobrun #32 - O. Larrauri"),
        "Eurobrun"
    );
}

#[test]
fn test_extract_team_name_no_hash_returns_trimmed_input() {
    assert_eq!(extract_team_name("  Some Team Only  "), "Some Team Only");
}

#[test]
fn test_extract_team_name_driver_before_number_with_dash_separator() {
    // F-Retro_Gen1.xml's convention: "Team - Driver #Num", unlike the more common
    // "Team #Num Driver" / "Team #Num - Driver" used elsewhere.
    assert_eq!(
        extract_team_name("Marlboro Team Texaco - E. Fittipaldi #5"),
        "Marlboro Team Texaco"
    );
    // Team name itself contains an unspaced hyphen — must not be mistaken for the separator.
    assert_eq!(
        extract_team_name("Dalton-Amon Int. - C. Amon #22"),
        "Dalton-Amon Int."
    );
}

/// The shapes a roster takes when it names AMS2's **stock** liveries rather than a livery mod's,
/// taken from the shipped Formula Renault roster: the usual "Team #N Driver", a team and number
/// with no driver, and a livery with no number at all. Seat accounting needs nothing more than
/// these to split into team and car, which is what lets a stock-livery roster work without mods.
#[test]
fn test_stock_livery_names_split_into_team_and_car() {
    let xml = r#"<custom_ai_drivers>
        <driver livery_name="DAMS #1 C. Sainz Jr."><name>Carlos Sainz Jr.</name></driver>
        <driver livery_name="DAMS #2 N. Nato"><name>Norman Nato</name></driver>
        <driver livery_name="SMS Besmone Racing Team #30"><name>Richie Stanaway</name></driver>
        <driver livery_name="SMS T-Rexergie Racing #31"><name>Oscar Tunjo</name></driver>
        <driver livery_name="Custom Liv"><name>Alfonso Celis Jr.</name></driver>
    </custom_ai_drivers>"#;
    let seats: Vec<(String, String)> = parse_seats_str(xml)
        .into_iter()
        .map(|e| (e.team, e.seat))
        .collect();
    let pair = |t: &str, s: &str| (t.to_string(), s.to_string());
    assert_eq!(
        seats,
        vec![
            pair("DAMS", "DAMS #1"),
            pair("DAMS", "DAMS #2"),
            // Same "SMS" prefix, but three different teams — the number is what ends the name.
            pair("SMS Besmone Racing Team", "SMS Besmone Racing Team #30"),
            pair("SMS T-Rexergie Racing", "SMS T-Rexergie Racing #31"),
            // No number: a one-car team named after the livery, still a seat of its own.
            pair("Custom Liv", "Custom Liv"),
        ]
    );
}

#[test]
fn test_parse_driver_teams_ignores_track_override_blocks() {
    let map = parse_driver_teams_str(SAMPLE);
    // Only two distinct drivers have <name> — the track-specific override block must not add entries.
    assert_eq!(map.len(), 2);
}

#[test]
fn test_parse_driver_teams_empty_xml_returns_empty_map() {
    let map = parse_driver_teams_str("<custom_ai_drivers></custom_ai_drivers>");
    assert!(map.is_empty());
}

#[test]
fn test_parse_driver_teams_malformed_xml_does_not_panic() {
    let map = parse_driver_teams_str("<driver livery_name=\"Oops\"><name>Unclosed");
    // Neither </name> nor </driver> is closed: the name can't be read, so the block is skipped
    // rather than panicking on the truncated input.
    assert!(map.is_empty());
}

#[test]
fn test_parse_driver_teams_file_not_found_returns_empty() {
    let map = parse_driver_teams(std::path::Path::new("Z:/does/not/exist_nope.xml"));
    assert!(map.is_empty());
}

// ── Grid seats and player-team inference ─────────────────────────────────────

/// Mirrors the shape of the real 1986 F-Classic_Gen1 file: Brabham #8 carries two alternate
/// drivers, and Danner appears under two different teams (Osella and Arrows).
const ROSTER: &str = r#"<custom_ai_drivers>
    <driver livery_name="1986 Williams #5 - N. Mansell"><name>Nigel Mansell</name></driver>
    <driver livery_name="1986 Williams #6 - N. Piquet"><name>Nelson Piquet</name></driver>
    <driver livery_name="1986 Brabham #7 - R. Patrese"><name>Riccardo Patrese</name></driver>
    <driver livery_name="1986 Brabham #8 - D. Warwick"><name>Derek Warwick</name></driver>
    <driver livery_name="1986 Brabham #8 - E. De Angelis"><name>Elio De Angelis</name></driver>
    <driver livery_name="1986 McLaren #1 - A. Prost"><name>Alain Prost</name></driver>
    <driver livery_name="1986 Arrows #18 - T. Boutsen"><name>Thierry Boutsen</name></driver>
    <driver livery_name="1986 Arrows #17 - C. Danner"><name>Christian Danner</name></driver>
    <driver livery_name="1986 Osella #22 - C. Danner"><name>Christian Danner</name></driver>
    <driver livery_name="1986 Osella #21 - A. Berg"><name>Allan Berg</name></driver>
</custom_ai_drivers>"#;

const M1: &str = "Formula Classic Gen1 Model1";
const M2: &str = "Formula Classic Gen1 Model2";

fn grid<'a>(rows: &'a [(&'a str, &'a str, bool)]) -> Vec<GridEntry<'a>> {
    rows.iter()
        .map(|(name, car_name, is_player)| GridEntry {
            name,
            car_name,
            is_player: *is_player,
        })
        .collect()
}

/// A grid leaving only Brabham #7 free among the Model1 seats.
const FULL_GRID: &[(&str, &str, bool)] = &[
    ("Nightrat", M1, true),
    ("Nigel Mansell", M1, false),
    ("Nelson Piquet", M1, false),
    ("Derek Warwick", M1, false),
    ("Alain Prost", M2, false),
    ("Thierry Boutsen", M2, false),
    ("Christian Danner", M1, false),
    ("Allen Berg", M1, false),
];

#[test]
fn test_parse_seats_extracts_team_and_number() {
    let seats = parse_seats_str(ROSTER);
    assert_eq!(seats.len(), 10, "one entry per named driver");
    let patrese = seats
        .iter()
        .find(|s| s.driver == "Riccardo Patrese")
        .unwrap();
    assert_eq!(patrese.seat, "Brabham #7");
    assert_eq!(patrese.team, "Brabham");
}

#[test]
fn test_parse_seats_dedupes_to_fewer_seats_than_entries() {
    let seats = parse_seats_str(ROSTER);
    let distinct: std::collections::HashSet<&str> = seats.iter().map(|s| s.seat.as_str()).collect();
    // Brabham #8 has two drivers, so 10 entries collapse to 9 seats.
    assert_eq!(distinct.len(), 9);
}

#[test]
fn test_name_key_matches_across_spelling_variants() {
    // The real roster says "Allan Berg"; AMS2's telemetry reports "Allen Berg".
    assert_eq!(name_key("Allan Berg"), name_key("Allen Berg"));
    // Multi-word surnames key off the last word, matching the livery's "A. De Cesaris".
    assert_eq!(name_key("Andre De Cesaris"), "a|cesaris");
}

#[test]
fn test_name_key_ignores_stock_ai_marker() {
    assert_eq!(name_key("Aires Silva  (AI)"), name_key("Aires Silva"));
}

#[test]
fn test_infer_derives_single_empty_seat() {
    let seats = parse_seats_str(ROSTER);
    let g = grid(FULL_GRID);
    match infer_player_seat(&seats, &g) {
        PlayerSeat::Derived(seat) => assert_eq!(seat.seat, "Brabham #7"),
        other => panic!("expected Derived, got {other:?}"),
    }
}

#[test]
fn test_a_per_track_block_under_the_drivers_own_name_still_rules_their_car_out() {
    // The 1961 roster retunes Moss and Graham Hill at Monaco in blocks naming them again: two
    // entries, one car. On track they occupy it, like anyone else; read as two cars they left
    // both "free", and the seat proof saw four empty cars on a full grid.
    let xml = r#"<custom_ai_drivers>
        <driver livery_name="Stirling Moss 1961"><!-- team: Rob Walker Racing --><!-- number: 14 --><name>Stirling Moss</name></driver>
        <driver livery_name="Stirling Moss 1961" tracks="Azure_Circuit_2021"><!-- team: Rob Walker Racing --><!-- number: 14 --><name>Stirling Moss</name></driver>
        <driver livery_name="Graham Hill 1961"><!-- team: BRM-Climax --><!-- number: 38 --><name>Graham Hill</name></driver>
        <driver livery_name="Graham Hill 1961" tracks="Azure_Circuit_2021"><!-- team: BRM-Climax --><!-- number: 38 --><name>Graham Hill</name></driver>
        <driver livery_name="Jackie Lewis 1961"><!-- team: H&L Motors --><!-- number: 40 --><name>Jackie Lewis</name></driver>
    </custom_ai_drivers>"#;
    let seats = parse_seats_str(xml);
    let g = grid(&[
        ("Nightrat", "Formula Junior", true),
        ("Stirling Moss", "Formula Junior", false),
        ("Graham Hill", "Formula Junior", false),
    ]);
    match infer_player_seat(&seats, &g) {
        PlayerSeat::Derived(seat) => assert_eq!(seat.seat, "H&L Motors #40"),
        other => panic!("expected Derived, got {other:?}"),
    }
    let check = check_locked_seat(&seats, &g, "H&L Motors #40", "Jackie Lewis", SeatProof::Exact);
    assert!(matches!(check, TeamCheck::Passed(_)), "{check:?}");
}

#[test]
fn test_infer_resolves_dual_livery_driver_by_car_model() {
    let seats = parse_seats_str(ROSTER);
    // Danner on Model1 must be read as Osella #22, leaving Arrows #17 free rather than Osella.
    // If he were mis-seated at Arrows #17, Osella #22 would show as a free Model1 seat and the
    // result would be Candidates instead of Derived.
    assert!(matches!(
        infer_player_seat(&seats, &grid(FULL_GRID)),
        PlayerSeat::Derived(_)
    ));

    // On Model2 the same driver is the Arrows entry instead, so Osella #22 becomes free.
    let rows: Vec<(&str, &str, bool)> = FULL_GRID
        .iter()
        .map(|&(n, c, p)| {
            if n == "Christian Danner" {
                (n, M2, p)
            } else {
                (n, c, p)
            }
        })
        .collect();
    match infer_player_seat(&seats, &grid(&rows)) {
        PlayerSeat::Candidates(v) => {
            let names: Vec<&str> = v.iter().map(|s| s.seat.as_str()).collect();
            assert!(names.contains(&"Osella #22"), "got {names:?}");
        }
        other => panic!("expected Candidates, got {other:?}"),
    }
}

#[test]
fn test_infer_filters_candidates_by_player_car_model() {
    let seats = parse_seats_str(ROSTER);
    // Drop Warwick: both Brabham seats open up, but Arrows #17 stays excluded because Boutsen
    // pins Arrows to Model2 while the player drove Model1.
    let rows: Vec<(&str, &str, bool)> = FULL_GRID
        .iter()
        .copied()
        .filter(|&(n, _, _)| n != "Derek Warwick")
        .collect();
    match infer_player_seat(&seats, &grid(&rows)) {
        PlayerSeat::Candidates(v) => {
            let mut names: Vec<&str> = v.iter().map(|s| s.seat.as_str()).collect();
            names.sort();
            assert_eq!(names, vec!["Brabham #7", "Brabham #8"]);
        }
        other => panic!("expected Candidates, got {other:?}"),
    }
}

#[test]
fn test_infer_identifies_player_without_is_player_flag() {
    let seats = parse_seats_str(ROSTER);
    // Sessions recorded before the is_player flag existed have it false on every row; the
    // player is still identifiable as the only name absent from the roster, which keeps the
    // car-model filter working (without it, Arrows #17 would survive as a candidate).
    let rows: Vec<(&str, &str, bool)> = FULL_GRID.iter().map(|&(n, c, _)| (n, c, false)).collect();
    match infer_player_seat(&seats, &grid(&rows)) {
        PlayerSeat::Derived(seat) => assert_eq!(seat.seat, "Brabham #7"),
        other => panic!("expected Derived, got {other:?}"),
    }
}

#[test]
fn test_infer_reports_roster_not_detected_for_stock_ai() {
    let seats = parse_seats_str(ROSTER);
    let rows: &[(&str, &str, bool)] = &[
        ("Nightrat", M1, true),
        ("Aires Silva  (AI)", M1, false),
        ("Aldo Conti  (AI)", M1, false),
        ("Alex James  (AI)", M1, false),
    ];
    match infer_player_seat(&seats, &grid(rows)) {
        PlayerSeat::RosterNotDetected { matched, .. } => assert_eq!(matched, 0),
        other => panic!("expected RosterNotDetected, got {other:?}"),
    }
}

#[test]
fn test_infer_reports_no_empty_seat_when_grid_is_full() {
    let seats = parse_seats_str(
        r#"<custom_ai_drivers>
        <driver livery_name="1986 Williams #5 - N. Mansell"><name>Nigel Mansell</name></driver>
    </custom_ai_drivers>"#,
    );
    let rows: &[(&str, &str, bool)] = &[("Nightrat", M1, true), ("Nigel Mansell", M1, false)];
    assert_eq!(
        infer_player_seat(&seats, &grid(rows)),
        PlayerSeat::NoEmptySeat
    );
}

#[test]
fn test_check_player_team_accepts_declared_team_and_seat() {
    let seats = parse_seats_str(ROSTER);
    let g = grid(FULL_GRID);
    assert!(matches!(
        check_player_team(&seats, &g, "Brabham"),
        TeamCheck::Passed(_)
    ));
    // The car number may be included, and case is ignored.
    assert!(matches!(
        check_player_team(&seats, &g, "brabham #7"),
        TeamCheck::Passed(_)
    ));
}

#[test]
fn test_check_player_team_rejects_contradicted_team() {
    let seats = parse_seats_str(ROSTER);
    let g = grid(FULL_GRID);
    // Williams is refuted by both its drivers being on the grid, McLaren by the car model.
    match check_player_team(&seats, &g, "Williams") {
        TeamCheck::Failed(reason) => assert!(reason.contains("Brabham #7"), "got {reason}"),
        other => panic!("expected Failed, got {other:?}"),
    }
    assert!(matches!(
        check_player_team(&seats, &g, "McLaren"),
        TeamCheck::Failed(_)
    ));
}

#[test]
fn test_check_player_team_skips_when_unverifiable() {
    let seats = parse_seats_str(ROSTER);
    let g = grid(FULL_GRID);
    // No declared team, and no roster, are both "accept without checking".
    assert!(matches!(
        check_player_team(&seats, &g, "   "),
        TeamCheck::Skipped(_)
    ));
    assert!(matches!(
        check_player_team(&[], &g, "Brabham"),
        TeamCheck::Skipped(_)
    ));
    let stock: &[(&str, &str, bool)] = &[("Nightrat", M1, true), ("Aires Silva  (AI)", M1, false)];
    assert!(matches!(
        check_player_team(&seats, &grid(stock), "Brabham"),
        TeamCheck::Skipped(_)
    ));
}

// ── The season's car: one seat of the team, not either ───────────────────────

/// FULL_GRID with Patrese back and Warwick out: the *other* Brabham is the free one.
fn brabham_8_grid() -> Vec<(&'static str, &'static str, bool)> {
    FULL_GRID
        .iter()
        .map(|&(n, c, p)| if n == "Derek Warwick" { ("Riccardo Patrese", c, p) } else { (n, c, p) })
        .collect()
}

#[test]
fn test_the_team_check_accepts_either_car_which_is_why_a_seat_is_locked() {
    let seats = parse_seats_str(ROSTER);
    // The weakness this closes: both Brabhams pass the team check, one weekend each.
    let eight = brabham_8_grid();
    assert!(matches!(check_player_team(&seats, &grid(FULL_GRID), "Brabham"), TeamCheck::Passed(_)));
    assert!(matches!(check_player_team(&seats, &grid(&eight), "Brabham"), TeamCheck::Passed(_)));
    // Locked to #7, the team-mate's car is refused and the reason names both cars.
    assert!(matches!(
        check_locked_seat(&seats, &grid(FULL_GRID), "Brabham #7", "Riccardo Patrese", SeatProof::Possible),
        TeamCheck::Passed(_)
    ));
    match check_locked_seat(&seats, &grid(&eight), "Brabham #7", "Riccardo Patrese", SeatProof::Possible) {
        TeamCheck::Failed(reason) => {
            assert!(reason.contains("Brabham #7 (in place of Riccardo Patrese)"), "got {reason}");
            assert!(reason.contains("Brabham #8"), "got {reason}");
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn test_a_locked_seat_still_accepts_a_grid_that_cannot_tell_the_two_apart() {
    let seats = parse_seats_str(ROSTER);
    // No Warwick: both Brabhams are free, so #7 is still possible — only evidence rejects.
    let rows: Vec<(&str, &str, bool)> =
        FULL_GRID.iter().copied().filter(|&(n, _, _)| n != "Derek Warwick").collect();
    assert!(matches!(
        check_locked_seat(&seats, &grid(&rows), "Brabham #7", "", SeatProof::Possible),
        TeamCheck::Passed(_)
    ));
    let stock: &[(&str, &str, bool)] = &[("Nightrat", M1, true), ("Aires Silva  (AI)", M1, false)];
    assert!(matches!(
        check_locked_seat(&seats, &grid(stock), "Brabham #7", "", SeatProof::Possible),
        TeamCheck::Skipped(_)
    ));
}

/// The weakness `SeatProof::Exact` closes: without Warwick both Brabhams are empty, which is
/// what the grid looks like whether the player drove #7 or drove #8 while AMS2 dropped Patrese.
#[test]
fn test_an_exact_seat_refuses_a_grid_that_cannot_tell_the_two_apart() {
    let seats = parse_seats_str(ROSTER);
    let rows: Vec<(&str, &str, bool)> =
        FULL_GRID.iter().copied().filter(|&(n, _, _)| n != "Derek Warwick").collect();
    match check_locked_seat(&seats, &grid(&rows), "Brabham #7", "", SeatProof::Exact) {
        TeamCheck::Failed(reason) => {
            assert!(reason.contains("Brabham #7, Brabham #8"), "names both: {reason}");
            // Nine cars in the roster, so eight opponents.
            assert!(reason.contains("Race with 8 opponents"), "says what to change: {reason}");
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

#[test]
fn test_an_exact_seat_accepts_a_grid_that_leaves_only_that_car() {
    let seats = parse_seats_str(ROSTER);
    // Not every car is on track — Arrows #17 is empty too — but Boutsen shows Arrows runs Model2
    // and the player drove a Model1, so it is ruled out and #7 is the one car left.
    assert!(matches!(
        check_locked_seat(&seats, &grid(FULL_GRID), "Brabham #7", "", SeatProof::Exact),
        TeamCheck::Passed(_)
    ));
}

#[test]
fn test_an_exact_seat_still_refuses_the_wrong_car_and_skips_stock_ai() {
    let seats = parse_seats_str(ROSTER);
    assert!(matches!(
        check_locked_seat(&seats, &grid(&brabham_8_grid()), "Brabham #7", "", SeatProof::Exact),
        TeamCheck::Failed(_)
    ));
    let stock: &[(&str, &str, bool)] = &[("Nightrat", M1, true), ("Aires Silva  (AI)", M1, false)];
    assert!(matches!(
        check_locked_seat(&seats, &grid(stock), "Brabham #7", "", SeatProof::Exact),
        TeamCheck::Skipped(_)
    ));
}

// ── Roster entries that cannot spawn, read off the live grid ─────────────────
//
// Shaped on a real Formula Renault 3.5 session: six cars claimed, but one entry names a real car
// wrongly (a stock driver drives it) and one names no car at all.

const DEAD_ROSTER: &str = r#"<custom_ai_drivers>
    <driver livery_name="Arden #1 A. Ann"><name>Amy Ann</name></driver>
    <driver livery_name="Arden #2 B. Bob"><name>Ben Bob</name></driver>
    <driver livery_name="Pons #3 C. Cid"><name>Carl Cid</name></driver>
    <driver livery_name="Pons #4 D. Dan"><name>Dave Dan</name></driver>
    <driver livery_name="SMS #5 E. Eve"><name>Eva Eve</name></driver>
    <driver livery_name="Custom Liv"><name>Finn Fay</name></driver>
</custom_ai_drivers>"#;
const FR: &str = "Formula Renault 3.5";

#[test]
fn test_roster_fault_names_the_entries_a_full_grid_never_showed() {
    let seats = parse_seats_str(DEAD_ROSTER);
    // Five opponents for a six-car roster, player locked to SMS #5 — yet Pons #4 and Custom Liv
    // never appear, Eve is on track in a reused livery, and a stock driver fills a car.
    let rows: &[(&str, &str, bool)] = &[
        ("Nightrat", FR, true),
        ("Amy Ann", FR, false),
        ("Ben Bob", FR, false),
        ("Carl Cid", FR, false),
        ("Eva Eve", FR, false),
        ("Thiago Izequiel", FR, false),
    ];
    let text = roster_fault(&seats, &grid(rows), Some("SMS #5"), "Formula Renault.xml")
        .expect("two cars missing from a grid with room for all");
    assert!(text.contains("Dave Dan (Pons #4) and Finn Fay (Custom Liv) never appeared"), "{text}");
    assert!(text.contains("unless you are driving one of them"), "{text}");
    assert!(text.contains("(Thiago Izequiel)"), "{text}");
    assert!(text.contains("1 of them names a real car wrongly"), "{text}");
    assert!(text.contains("the other should be removed"), "{text}");
    assert!(text.contains("Formula Renault.xml"), "{text}");
    // Six claimed, two dead, one of those a real car under another name: five.
    assert!(text.contains("fields 5 cars: race with 4 opponents"), "{text}");
}

#[test]
fn test_roster_fault_with_the_locked_car_missing_blames_only_the_others() {
    let seats = parse_seats_str(DEAD_ROSTER);
    // Player in SMS #5 and Eve rightly absent; Custom Liv absent too, with no stock driver.
    let rows: &[(&str, &str, bool)] = &[
        ("Nightrat", FR, true),
        ("Amy Ann", FR, false),
        ("Ben Bob", FR, false),
        ("Carl Cid", FR, false),
        ("Dave Dan", FR, false),
        ("Ben Bob", FR, false),
    ];
    let text = roster_fault(&seats, &grid(rows), Some("SMS #5"), "F.xml").expect("one dead entry");
    assert!(text.starts_with("Ben Bob is on the grid twice"), "{text}");
    assert!(text.contains("Finn Fay (Custom Liv) never appeared"), "{text}");
    assert!(!text.contains("Eva Eve"), "the player's car is not a fault: {text}");
    assert!(!text.contains("unless you are driving"), "{text}");
    assert!(text.contains("Remove the entry from F.xml"), "{text}");
    assert!(text.contains("fields 5 cars: race with 4 opponents"), "{text}");
}

#[test]
fn test_roster_fault_says_nothing_it_cannot_prove() {
    let seats = parse_seats_str(DEAD_ROSTER);
    // Short grid, no repeats: a missing car may just have been left out.
    let short: &[(&str, &str, bool)] = &[
        ("Nightrat", FR, true),
        ("Amy Ann", FR, false),
        ("Ben Bob", FR, false),
        ("Carl Cid", FR, false),
    ];
    assert_eq!(roster_fault(&seats, &grid(short), Some("SMS #5"), "F.xml"), None);
    // Every car but the player's on track.
    let full: &[(&str, &str, bool)] = &[
        ("Nightrat", FR, true),
        ("Amy Ann", FR, false),
        ("Ben Bob", FR, false),
        ("Carl Cid", FR, false),
        ("Dave Dan", FR, false),
        ("Finn Fay", FR, false),
    ];
    assert_eq!(roster_fault(&seats, &grid(full), Some("SMS #5"), "F.xml"), None);
    // One car missing and it is not the locked one: that is the car the player is in.
    let wrong_car: &[(&str, &str, bool)] = &[
        ("Nightrat", FR, true),
        ("Amy Ann", FR, false),
        ("Ben Bob", FR, false),
        ("Carl Cid", FR, false),
        ("Eva Eve", FR, false),
        ("Finn Fay", FR, false),
    ];
    assert_eq!(roster_fault(&seats, &grid(wrong_car), Some("SMS #5"), "F.xml"), None);
}

#[test]
fn test_settle_seat_narrows_across_sessions() {
    let seats = parse_seats_str(ROSTER);
    let both: Vec<(&str, &str, bool)> =
        FULL_GRID.iter().copied().filter(|&(n, _, _)| n != "Derek Warwick").collect();
    let (both, full) = (grid(&both), grid(FULL_GRID));
    // One ambiguous session settles nothing; a second that fields #8 settles #7.
    assert_eq!(settle_seat(&seats, [both.as_slice()], "Brabham"), SeatEvidence::Unknown);
    match settle_seat(&seats, [both.as_slice(), full.as_slice()], "brabham") {
        SeatEvidence::Settled(s) => assert_eq!(s.seat, "Brabham #7"),
        other => panic!("expected Settled, got {other:?}"),
    }
}

#[test]
fn test_settle_seat_sees_a_season_raced_in_two_cars() {
    let seats = parse_seats_str(ROSTER);
    let eight = brabham_8_grid();
    let (seven, eight) = (grid(FULL_GRID), grid(&eight));
    assert_eq!(
        settle_seat(&seats, [seven.as_slice(), eight.as_slice()], "Brabham"),
        SeatEvidence::Contradicted
    );
    // Stock-AI sessions say nothing, and no team means nothing to narrow.
    let stock_rows: &[(&str, &str, bool)] = &[("Nightrat", M1, true), ("Aires Silva  (AI)", M1, false)];
    let stock = grid(stock_rows);
    assert_eq!(settle_seat(&seats, [stock.as_slice()], "Brabham"), SeatEvidence::Unknown);
    assert_eq!(settle_seat(&seats, [seven.as_slice()], " "), SeatEvidence::Unknown);
}

#[test]
fn test_replaced_driver_is_the_regular_holder_never_a_stand_in() {
    let seats = parse_seats_str(ROSTER);
    assert_eq!(replaced_driver(&seats, "Brabham #7"), "Riccardo Patrese");
    // Alternating drivers: AMS2 fields one of them, so both are named.
    assert_eq!(replaced_driver(&seats, "Brabham #8"), "Derek Warwick / Elio De Angelis");

    let with_stand_in = parse_seats_str(
        r#"<custom_ai_drivers>
        <driver livery_name="1971 Ferrari #4 - C. Amon" tracks="Monza"><name>Tino Brambilla</name></driver>
        <driver livery_name="1971 Ferrari #4 - C. Amon"><name>Chris Amon</name></driver>
    </custom_ai_drivers>"#,
    );
    assert!(with_stand_in[0].stand_in && !with_stand_in[1].stand_in);
    assert_eq!(replaced_driver(&with_stand_in, "Ferrari #4"), "Chris Amon");
}

// ── Choosing the car when signing ────────────────────────────────────────────

const CHOICE_ROSTER: &str = r#"<custom_ai_drivers>
    <driver livery_name="1986 Brabham #7 - R. Patrese"><name>Riccardo Patrese</name><race_skill>0.72</race_skill></driver>
    <driver livery_name="1986 Brabham #8 - D. Warwick"><name>Derek Warwick</name><race_skill>0.60</race_skill></driver>
    <driver livery_name="1986 Brabham #8 - E. De Angelis"><name>Elio De Angelis</name><race_skill>0.66</race_skill></driver>
    <driver livery_name="1986 Brabham #7 - R. Patrese" tracks="Monza"><name>Stand In</name><race_skill>0.10</race_skill></driver>
    <driver livery_name="1986 Coloni #31 - N. Larini"><name>Nicola Larini</name><race_skill>0.75</race_skill></driver>
    <driver livery_name="1986 Coloni #32 - G. Tarquini"><name>Gabriele Tarquini</name><race_skill>0.75</race_skill></driver>
    <driver livery_name="1986 AGS #14 - I. Capelli"><name>Ivan Capelli</name></driver>
    <driver livery_name="1986 AGS #15 - P. Streiff"><name>Philippe Streiff</name><race_skill>0.90</race_skill></driver>
</custom_ai_drivers>"#;

fn choice_seats(team: &str) -> Vec<String> {
    seat_choices(&parse_seats_str(CHOICE_ROSTER), team)
        .into_iter()
        .map(|c| c.seat)
        .collect()
}

#[test]
fn test_seat_choices_offers_every_car_of_the_team() {
    // Whoever drives it, and however good they are: any car of the team may be taken.
    assert_eq!(choice_seats("brabham"), vec!["Brabham #7", "Brabham #8"]);
    assert_eq!(choice_seats("Coloni"), vec!["Coloni #31", "Coloni #32"]);
    assert_eq!(choice_seats("AGS"), vec!["AGS #14", "AGS #15"]);
    assert!(choice_seats("Nobody").is_empty());
}

#[test]
fn test_seat_choices_names_the_regular_driver_and_the_weaker_alternate() {
    let c = seat_choices(&parse_seats_str(CHOICE_ROSTER), "Brabham");
    assert_eq!(c[1].seat, "Brabham #8");
    assert_eq!(c[1].replaces, "Derek Warwick / Elio De Angelis");
    assert!((c[1].rating.unwrap() - 60.0).abs() < 1e-3);
    // The Monza stand-in is rated 10 but is nobody's car to take: #7 stays Patrese's 72.
    assert!(c.iter().all(|c| !c.replaces.contains("Stand In")), "{c:?}");
    assert!((c[0].rating.unwrap() - 72.0).abs() < 1e-3);
    // Capelli declares no skill: still offered, with no figure to show.
    assert_eq!(seat_choices(&parse_seats_str(CHOICE_ROSTER), "AGS")[0].rating, None);
}

#[test]
fn test_list_files_filters_xml_and_sorts() {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_custom_ai_test_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b_drivers.xml"), "<x/>").unwrap();
    std::fs::write(dir.join("a_drivers.xml"), "<x/>").unwrap();
    std::fs::write(dir.join("notes.txt"), "ignore me").unwrap();

    let files = list_files(&dir);
    assert_eq!(files, vec!["a_drivers.xml", "b_drivers.xml"]);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_list_files_missing_dir_returns_empty() {
    let files = list_files(std::path::Path::new("Z:/definitely/missing/dir"));
    assert!(files.is_empty());
}

/// An install tree with a class registry naming `F-Vintage_Gen2`, and a Custom AI folder holding
/// that file plus names AMS2 does not register. Returns `(install_root, custom_ai_dir)`.
fn make_class_registry_fixture() -> (std::path::PathBuf, std::path::PathBuf) {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("ams2_class_names_{ns}"));
    let ai_dir = root.join("UserData").join("CustomAIDrivers");
    let hud = root.join("GUI").join("HUD_1_6");
    std::fs::create_dir_all(&ai_dir).unwrap();
    std::fs::create_dir_all(&hud).unwrap();
    std::fs::write(
        hud.join("HUD_ColoursDefs.xml"),
        r##"<Colours>
            <Colour name="F-Vintage_Gen2" value="#fff" />
            <Colour name="F-Retro_Gen1" value="#000" />
        </Colours>"##,
    )
    .unwrap();
    for f in [
        "F-Vintage_Gen2.xml",
        "F-Retro_Gen1.xml",
        // A per-track variant kept beside the real file, and a class spelt the way the UI shows
        // it. AMS2 reads neither.
        "F-Vintage_Gen2_03Nordschleiffe.xml",
        "Formula Renault.xml",
    ] {
        std::fs::write(ai_dir.join(f), "<custom_ai_drivers/>").unwrap();
    }
    (root, ai_dir)
}

#[test]
fn test_list_files_for_known_classes_drops_names_ams2_never_reads() {
    let (root, ai_dir) = make_class_registry_fixture();
    assert_eq!(
        list_files_for_known_classes(&ai_dir),
        vec!["F-Retro_Gen1.xml", "F-Vintage_Gen2.xml"]
    );
    std::fs::remove_dir_all(&root).ok();
}

/// The registry is the only evidence; without it every file must stay listed, or a user whose
/// install layout we cannot walk loses the dropdown entirely.
#[test]
fn test_list_files_for_known_classes_keeps_everything_without_a_registry() {
    let (root, ai_dir) = make_class_registry_fixture();
    std::fs::remove_dir_all(root.join("GUI")).unwrap();
    assert_eq!(list_files_for_known_classes(&ai_dir).len(), 4);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_class_of_file_strips_only_the_extension() {
    // A class name containing dots must keep them — only the final extension is the extension.
    assert_eq!(class_of_file("F-Vintage_Gen2.xml"), "F-Vintage_Gen2");
    assert_eq!(class_of_file("GT3 Gen.2.xml"), "GT3 Gen.2");
    assert_eq!(class_of_file("noext"), "noext");
}

const SAMPLE_WITH_SCALARS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<custom_ai_drivers>
    <driver livery_name="Williams #5 N. Mansell">
        <name>Nigel Mansell</name>
        <power_scalar>1.10</power_scalar>
        <weight_scalar>0.97</weight_scalar>
        <drag_scalar>0.95</drag_scalar>
    </driver>
    <driver livery_name="Williams #6 N. Piquet">
        <name>Nelson Piquet</name>
        <power_scalar>1.10</power_scalar>
        <weight_scalar>0.97</weight_scalar>
        <drag_scalar>0.95</drag_scalar>
    </driver>
    <driver livery_name="Williams #5 N. Mansell" tracks="Monza_1991">
        <qualifying_skill>0.94</qualifying_skill>
    </driver>
    <driver livery_name="AGS #31 I. Capelli">
        <name>Ivan Capelli</name>
        <power_scalar>0.90</power_scalar>
        <weight_scalar>1.05</weight_scalar>
        <drag_scalar>1.10</drag_scalar>
    </driver>
</custom_ai_drivers>
"#;

#[test]
fn test_parse_car_performance_dedupes_by_team() {
    let cars = parse_car_performance_str(SAMPLE_WITH_SCALARS);
    // Two Williams drivers share one physical car — only one row.
    assert_eq!(cars.len(), 2);
    let williams = cars.iter().find(|c| c.team == "Williams").unwrap();
    assert_eq!(williams.power_scalar, 1.10);
    assert_eq!(williams.weight_scalar, 0.97);
    assert_eq!(williams.drag_scalar, 0.95);
}

#[test]
fn test_parse_car_performance_ignores_track_override_blocks() {
    let cars = parse_car_performance_str(SAMPLE_WITH_SCALARS);
    // The Monza override block for Mansell has no <name> and must not add a third row.
    assert_eq!(cars.len(), 2);
}

#[test]
fn test_parse_car_performance_sorted_alphabetically() {
    let cars = parse_car_performance_str(SAMPLE_WITH_SCALARS);
    assert_eq!(cars[0].team, "AGS");
    assert_eq!(cars[1].team, "Williams");
}

#[test]
fn test_parse_car_performance_missing_scalars_default_to_neutral() {
    let xml = r#"<custom_ai_drivers>
        <driver livery_name="Some Team #1 A. Driver">
            <name>A Driver</name>
            <qualifying_skill>0.9</qualifying_skill>
        </driver>
    </custom_ai_drivers>"#;
    let cars = parse_car_performance_str(xml);
    assert_eq!(cars.len(), 1);
    assert_eq!(cars[0].power_scalar, 1.0);
    assert_eq!(cars[0].weight_scalar, 1.0);
    assert_eq!(cars[0].drag_scalar, 1.0);
}

#[test]
fn test_parse_car_performance_empty_xml_returns_empty() {
    let cars = parse_car_performance_str("<custom_ai_drivers></custom_ai_drivers>");
    assert!(cars.is_empty());
}

#[test]
fn test_class_performance_ranks_fastest_first_with_zeroed_best() {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_custom_ai_perf_test_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("F-Test.xml"), SAMPLE_WITH_SCALARS).unwrap();

    let classes = class_performance(&dir);
    assert_eq!(classes.len(), 1);
    assert_eq!(classes[0].class, "F-Test");
    // Williams (power 1.10 / weight 0.97 / drag 0.95) is faster than AGS (0.90 / 1.05 / 1.10).
    assert_eq!(classes[0].cars[0].team, "Williams");
    assert_eq!(classes[0].cars[0].pace_delta_pct, 0.0);
    assert!(classes[0].cars[1].team == "AGS" && classes[0].cars[1].pace_delta_pct > 0.0);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_class_performance_missing_dir_returns_empty() {
    let classes = class_performance(std::path::Path::new("Z:/definitely/missing/dir"));
    assert!(classes.is_empty());
}

// Builds `<tmp>/UserData/CustomAIDrivers` (returned) alongside `<tmp>/GUI/HUD_1_6/HUD_ColoursDefs.xml`
// containing the given registered class names, mimicking the real AMS2 install layout.
fn make_install_with_registry(tag: &str, registered: &[&str]) -> std::path::PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let root = std::env::temp_dir().join(format!("ams2_custom_ai_install_{tag}_{ns}"));
    let ai_dir = root.join("UserData").join("CustomAIDrivers");
    let hud_dir = root.join("GUI").join("HUD_1_6");
    std::fs::create_dir_all(&ai_dir).unwrap();
    std::fs::create_dir_all(&hud_dir).unwrap();
    let colours = registered
        .iter()
        .map(|n| format!("<Colour\n\tname=\"{n}\" \n\tr=\"1\" g=\"2\" b=\"3\"\n/>\n"))
        .collect::<String>();
    std::fs::write(hud_dir.join("HUD_ColoursDefs.xml"), colours).unwrap();
    ai_dir
}

#[test]
fn test_known_class_names_parses_registered_names() {
    let ai_dir = make_install_with_registry("parse", &["F-Classic_Gen1", "F-Classic_Gen1_LD"]);
    let names = known_class_names(&ai_dir).expect("registry should be found");
    assert!(names.contains("F-Classic_Gen1"));
    assert!(names.contains("F-Classic_Gen1_LD"));
    assert!(!names.contains("F-Classic_Gen1_1986"));
    std::fs::remove_dir_all(ai_dir.parent().unwrap().parent().unwrap()).ok();
}

/// A car mod's class is not in Reiza's registry — it is declared in the mod's own `.crd`, laid out
/// as the Formula Renault 3.5 mod ships it. Its roster must be offered like any stock class's.
#[test]
fn test_known_class_names_includes_classes_declared_by_car_mods() {
    let ai_dir = make_install_with_registry("modcar", &["F-Classic_Gen1"]);
    let car = ai_dir
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("Vehicles")
        .join("formula_renault_35");
    std::fs::create_dir_all(&car).unwrap();
    std::fs::write(
        car.join("formula_renault35.crd"),
        "<class name=\"VehicleDetails\" base=\"BPersistent\">\n\
         \t<prop name=\"Vehicle Class\" type=\"String\" />\n\
         </class>\n\
         <data class=\"VehicleDetails\" id=\"0xA441FE8\">\n\
         \t<prop name=\"Vehicle Class\" data=\"Formula Renault\" />\n\
         </data>\n",
    )
    .unwrap();
    std::fs::write(ai_dir.join("Formula Renault.xml"), SAMPLE_WITH_SCALARS).unwrap();
    std::fs::write(ai_dir.join("Formula Renault_old.xml"), SAMPLE_WITH_SCALARS).unwrap();

    let names = known_class_names(&ai_dir).unwrap();
    assert!(names.contains("F-Classic_Gen1"));
    assert!(names.contains("Formula Renault"));
    // The schema's own `type="String"` line declares no class.
    assert!(!names.contains("String"));
    assert_eq!(
        list_files_for_known_classes(&ai_dir),
        vec!["Formula Renault.xml".to_string()]
    );
    std::fs::remove_dir_all(ai_dir.parent().unwrap().parent().unwrap()).ok();
}

#[test]
fn test_known_class_names_missing_registry_returns_none() {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_custom_ai_no_registry_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(known_class_names(&dir).is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_class_performance_filters_out_unregistered_files() {
    let ai_dir = make_install_with_registry("filter", &["F-Classic_Gen1"]);
    std::fs::write(ai_dir.join("F-Classic_Gen1.xml"), SAMPLE_WITH_SCALARS).unwrap();
    // Same content, but this filename isn't a class AMS2 recognizes — must be excluded.
    std::fs::write(ai_dir.join("F-Classic_Gen1_1986.xml"), SAMPLE_WITH_SCALARS).unwrap();

    let classes = class_performance(&ai_dir);
    assert_eq!(classes.len(), 1);
    assert_eq!(classes[0].class, "F-Classic_Gen1");

    std::fs::remove_dir_all(ai_dir.parent().unwrap().parent().unwrap()).ok();
}

#[test]
fn test_class_performance_orders_classes_chronologically() {
    let ai_dir = make_install_with_registry(
        "chrono",
        &[
            "F-Classic_Gen1",
            "F-Vintage_Gen1",
            "F-Retro_Gen1",
            "F-Unmapped-Class",
        ],
    );
    // Written in a deliberately non-chronological, non-alphabetical order on disk.
    std::fs::write(ai_dir.join("F-Classic_Gen1.xml"), SAMPLE_WITH_SCALARS).unwrap(); // 1986
    std::fs::write(ai_dir.join("F-Vintage_Gen1.xml"), SAMPLE_WITH_SCALARS).unwrap(); // 1967
    std::fs::write(ai_dir.join("F-Retro_Gen1.xml"), SAMPLE_WITH_SCALARS).unwrap(); // 1974
    std::fs::write(ai_dir.join("F-Unmapped-Class.xml"), SAMPLE_WITH_SCALARS).unwrap(); // no year

    let classes = class_performance(&ai_dir);
    let names: Vec<&str> = classes.iter().map(|c| c.class.as_str()).collect();
    // Chronological: 1967, 1974, 1986, then the unmapped class last.
    assert_eq!(
        names,
        vec![
            "F-Vintage_Gen1",
            "F-Retro_Gen1",
            "F-Classic_Gen1",
            "F-Unmapped-Class"
        ]
    );
    assert_eq!(classes[0].year, Some(1967));
    assert_eq!(classes[3].year, None);

    std::fs::remove_dir_all(ai_dir.parent().unwrap().parent().unwrap()).ok();
}

#[test]
fn test_class_performance_includes_everything_when_registry_missing() {
    // No GUI/HUD_1_6 registry anywhere above this temp dir — filtering can't be verified,
    // so every file must still be included rather than none.
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_custom_ai_perf_no_registry_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Some_Unverifiable_Class.xml"), SAMPLE_WITH_SCALARS).unwrap();

    let classes = class_performance(&dir);
    assert_eq!(classes.len(), 1);
    assert_eq!(classes[0].class, "Some_Unverifiable_Class");

    std::fs::remove_dir_all(&dir).ok();
}

// ── Writing scalars back ──────────────────────────────────────────────────────

fn scalars(power: f32, weight: f32, drag: f32) -> Scalars {
    Scalars {
        power,
        weight,
        drag,
    }
}

#[test]
fn test_set_team_scalars_updates_every_driver_on_the_team() {
    let out =
        set_team_scalars_str(SAMPLE_WITH_SCALARS, "Williams", scalars(1.02, 1.01, 0.99)).unwrap();
    let cars = parse_car_performance_str(&out);
    let williams = cars.iter().find(|c| c.team == "Williams").unwrap();
    assert_eq!(williams.power_scalar, 1.02);
    assert_eq!(williams.weight_scalar, 1.01);
    assert_eq!(williams.drag_scalar, 0.99);
    // Both Williams entries, not just the first (parse dedupes, so count the text).
    assert_eq!(out.matches("<power_scalar>1.02</power_scalar>").count(), 2);
}

#[test]
fn test_set_team_scalars_leaves_other_teams_alone() {
    let out =
        set_team_scalars_str(SAMPLE_WITH_SCALARS, "Williams", scalars(1.02, 1.01, 0.99)).unwrap();
    let cars = parse_car_performance_str(&out);
    let ags = cars.iter().find(|c| c.team == "AGS").unwrap();
    assert_eq!(ags.power_scalar, 0.90);
    assert_eq!(ags.weight_scalar, 1.05);
    assert_eq!(ags.drag_scalar, 1.10);
}

#[test]
fn test_set_team_scalars_preserves_untouched_text() {
    let out = set_team_scalars_str(SAMPLE_WITH_SCALARS, "AGS", scalars(1.0, 1.0, 1.0)).unwrap();
    // Only the three AGS scalar values change; every other line survives verbatim.
    assert!(out.contains(r#"<driver livery_name="Williams #5 N. Mansell" tracks="Monza_1991">"#));
    assert!(out.contains("<qualifying_skill>0.94</qualifying_skill>"));
    assert!(out.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#));
    assert_eq!(out.lines().count(), SAMPLE_WITH_SCALARS.lines().count());
}

#[test]
fn test_set_team_scalars_does_not_touch_track_override_blocks() {
    let out =
        set_team_scalars_str(SAMPLE_WITH_SCALARS, "Williams", scalars(1.02, 1.01, 0.99)).unwrap();
    // The Monza block carries no <name>, so it stays a two-line block with no scalars added.
    let start = out.find(r#"tracks="Monza_1991""#).unwrap();
    let end = out[start..].find("</driver>").unwrap() + start;
    assert!(!out[start..end].contains("power_scalar"));
}

#[test]
fn test_set_team_scalars_inserts_missing_tags() {
    let xml = r#"<custom_ai_drivers>
    <driver livery_name="Some Team #1 A. Driver">
        <name>A Driver</name>
        <race_skill>0.9</race_skill>
    </driver>
</custom_ai_drivers>
"#;
    let out = set_team_scalars_str(xml, "Some Team", scalars(1.05, 0.95, 1.0)).unwrap();
    let cars = parse_car_performance_str(&out);
    assert_eq!(cars[0].power_scalar, 1.05);
    assert_eq!(cars[0].weight_scalar, 0.95);
    assert_eq!(cars[0].drag_scalar, 1.00);
    // Inserted as last children, indented like the tags already there.
    assert!(out.contains(
        "        <race_skill>0.9</race_skill>\n        <power_scalar>1.05</power_scalar>\n"
    ));
    assert!(out.contains("        <drag_scalar>1.00</drag_scalar>\n    </driver>"));
}

#[test]
fn test_set_team_scalars_matches_team_case_insensitively() {
    let out = set_team_scalars_str(SAMPLE_WITH_SCALARS, "  williams ", scalars(1.02, 1.0, 1.0));
    assert!(out.is_ok());
}

#[test]
fn test_set_team_scalars_unknown_team_is_an_error() {
    let err =
        set_team_scalars_str(SAMPLE_WITH_SCALARS, "Ferrari", scalars(1.0, 1.0, 1.0)).unwrap_err();
    assert!(err.contains("Ferrari"), "{err}");
}

#[test]
fn test_set_team_scalars_ignores_commented_out_drivers() {
    let xml = r#"<custom_ai_drivers>
    <!-- <driver livery_name="Williams #5 N. Mansell">
        <name>Nigel Mansell</name>
        <power_scalar>1.10</power_scalar>
    </driver> -->
    <driver livery_name="Williams #6 N. Piquet">
        <name>Nelson Piquet</name>
        <power_scalar>1.10</power_scalar>
        <weight_scalar>0.97</weight_scalar>
        <drag_scalar>0.95</drag_scalar>
    </driver>
</custom_ai_drivers>
"#;
    let out = set_team_scalars_str(xml, "Williams", scalars(1.02, 1.0, 1.0)).unwrap();
    assert_eq!(out.matches("<power_scalar>1.10</power_scalar>").count(), 1);
    assert_eq!(out.matches("<power_scalar>1.02</power_scalar>").count(), 1);
    // The commented-out block keeps its original value.
    let comment_end = out.find("-->").unwrap();
    assert!(out[..comment_end].contains("<power_scalar>1.10</power_scalar>"));
}

#[test]
fn test_scalars_validate_rejects_out_of_range_and_nan() {
    assert!(scalars(1.0, 1.0, 1.0).validate().is_ok());
    assert!(scalars(SCALAR_MIN, SCALAR_MAX, 1.0).validate().is_ok());
    let err = scalars(10.8, 1.0, 1.0).validate().unwrap_err();
    assert!(err.contains("power_scalar"), "{err}");
    assert!(scalars(1.0, 0.0, 1.0).validate().is_err());
    assert!(scalars(1.0, 1.0, f32::NAN).validate().is_err());
}

#[test]
fn test_set_team_scalars_writes_file_and_backs_it_up_once() {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_scalar_write_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("F-Test.xml");
    std::fs::write(&file, SAMPLE_WITH_SCALARS).unwrap();

    set_team_scalars(&file, "Williams", scalars(1.02, 1.0, 1.0)).unwrap();
    let backup = dir.join("F-Test.xml.bak");
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        SAMPLE_WITH_SCALARS,
        "the backup must hold the original, unedited file"
    );
    assert_eq!(parse_car_performance(&file)[1].power_scalar, 1.02);

    // A second edit must not overwrite the backup with an already-edited copy.
    set_team_scalars(&file, "Williams", scalars(1.04, 1.0, 1.0)).unwrap();
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        SAMPLE_WITH_SCALARS
    );
    assert_eq!(parse_car_performance(&file)[1].power_scalar, 1.04);

    // An invalid value is rejected before the file is opened.
    assert!(set_team_scalars(&file, "Williams", scalars(99.0, 1.0, 1.0)).is_err());
    assert_eq!(parse_car_performance(&file)[1].power_scalar, 1.04);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn test_parse_car_performance_collects_the_team_line_up() {
    let cars = parse_car_performance_str(SAMPLE_WITH_SCALARS);
    let williams = cars.iter().find(|c| c.team == "Williams").unwrap();
    // Both drivers, in document order — the scalars dedupe by team but the line-up accumulates.
    assert_eq!(williams.drivers, vec!["Nigel Mansell", "Nelson Piquet"]);
    let ags = cars.iter().find(|c| c.team == "AGS").unwrap();
    assert_eq!(ags.drivers, vec!["Ivan Capelli"]);
}

#[test]
fn test_parse_car_performance_line_up_skips_track_override_blocks() {
    // Mansell's Monza override block carries no <name>, so he is not listed twice.
    let cars = parse_car_performance_str(SAMPLE_WITH_SCALARS);
    let williams = cars.iter().find(|c| c.team == "Williams").unwrap();
    assert_eq!(williams.drivers.len(), 2);
}

#[test]
fn test_parse_car_performance_line_up_dedupes_repeated_names() {
    // The same driver under two liveries of one team is still one name.
    let xml = r#"<custom_ai_drivers>
        <driver livery_name="Lotus #11 E. de Angelis">
            <name>Elio de Angelis</name>
        </driver>
        <driver livery_name="Lotus #11 E. de Angelis (alt)">
            <name>Elio de Angelis</name>
        </driver>
    </custom_ai_drivers>"#;
    let cars = parse_car_performance_str(xml);
    assert_eq!(cars[0].drivers, vec!["Elio de Angelis"]);
}

// ── Per-driver AI attributes ──────────────────────────────────────────────────

/// Two teams, a per-track substitute sharing a livery with the regular entry (as F-Retro_Gen1
/// does), and the `wet_skills` misspelling that file also uses.
const SAMPLE_DRIVER_ATTRS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<custom_ai_drivers>
    <driver livery_name="Goodyear Racing - C. Pace #8">
        <name>Carlos Pace</name>
        <race_skill>0.87</race_skill>
        <qualifying_skill>0.91</qualifying_skill>
        <wet_skills>0.52</wet_skills>
    </driver>
    <driver livery_name="Goodyear Racing - C. Pace #8" tracks="Interlagos_Historic">
        <name>Richard Robarts</name>
        <race_skill>0.64</race_skill>
    </driver>
    <driver livery_name="AGS #31 I. Capelli">
        <name>Ivan Capelli</name>
        <race_skill>0.70</race_skill>
        <wet_skill>0.60</wet_skill>
    </driver>
</custom_ai_drivers>
"#;

#[test]
fn test_parse_driver_attributes_indexes_entries_in_document_order() {
    let drivers = parse_driver_attributes_str(SAMPLE_DRIVER_ATTRS);
    assert_eq!(drivers.len(), 3);
    assert_eq!(drivers[0].index, 0);
    assert_eq!(drivers[0].driver, "Carlos Pace");
    assert_eq!(drivers[0].team, "Goodyear Racing");
    assert_eq!(drivers[1].index, 1);
    assert_eq!(drivers[1].driver, "Richard Robarts");
    assert_eq!(drivers[2].driver, "Ivan Capelli");
}

#[test]
fn test_parse_driver_attributes_reports_track_scoped_entries() {
    let drivers = parse_driver_attributes_str(SAMPLE_DRIVER_ATTRS);
    assert_eq!(drivers[0].tracks, None);
    assert_eq!(drivers[1].tracks.as_deref(), Some("Interlagos_Historic"));
}

#[test]
fn test_parse_driver_attributes_omits_undeclared_attributes() {
    let drivers = parse_driver_attributes_str(SAMPLE_DRIVER_ATTRS);
    assert_eq!(drivers[0].attrs.get("race_skill"), Some(&0.87));
    // Robarts declares only race_skill — the rest are absent, not defaulted to zero.
    assert_eq!(drivers[1].attrs.len(), 1);
    assert!(!drivers[1].attrs.contains_key("aggression"));
}

#[test]
fn test_parse_driver_attributes_reads_the_wet_skills_misspelling() {
    let drivers = parse_driver_attributes_str(SAMPLE_DRIVER_ATTRS);
    // F-Retro_Gen1 spells it `wet_skills`; it still lands under the canonical key.
    assert_eq!(drivers[0].attrs.get("wet_skill"), Some(&0.52));
    assert_eq!(drivers[2].attrs.get("wet_skill"), Some(&0.60));
}

#[test]
fn test_set_driver_attr_updates_only_the_addressed_entry() {
    let out =
        set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "race_skill", 0.9).unwrap();
    let drivers = parse_driver_attributes_str(&out);
    assert_eq!(drivers[0].attrs.get("race_skill"), Some(&0.90));
    // The substitute sharing the livery keeps his own figure.
    assert_eq!(drivers[1].attrs.get("race_skill"), Some(&0.64));
    assert_eq!(drivers[2].attrs.get("race_skill"), Some(&0.70));
}

#[test]
fn test_set_driver_attr_keeps_the_files_own_wet_skill_spelling() {
    let out = set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "wet_skill", 0.7).unwrap();
    assert!(out.contains("<wet_skills>0.70</wet_skills>"), "{out}");
    // Scoped to Pace's own block — Capelli further down legitimately spells it `wet_skill`.
    let pace = &out[..out.find("Richard Robarts").unwrap()];
    assert!(
        !pace.contains("<wet_skill>"),
        "must not add a second, differently spelled tag: {pace}"
    );
    // And the correctly spelled entry elsewhere is untouched.
    assert!(out.contains("<wet_skill>0.60</wet_skill>"), "{out}");
}

#[test]
fn test_set_driver_attr_adds_an_attribute_the_entry_lacked() {
    let out = set_driver_attr_str(
        SAMPLE_DRIVER_ATTRS,
        1,
        "Richard Robarts",
        "aggression",
        0.55,
    )
    .unwrap();
    let drivers = parse_driver_attributes_str(&out);
    assert_eq!(drivers[1].attrs.get("aggression"), Some(&0.55));
    assert_eq!(drivers[0].attrs.get("aggression"), None);
}

#[test]
fn test_set_driver_attr_rejects_a_stale_index() {
    // Index 2 is Capelli; addressing it as Pace means the client's table is out of date.
    let err =
        set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 2, "Carlos Pace", "race_skill", 0.9).unwrap_err();
    assert!(err.contains("Ivan Capelli"), "{err}");
    let missing =
        set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 99, "Carlos Pace", "race_skill", 0.9).unwrap_err();
    assert!(missing.contains("99"), "{missing}");
}

#[test]
fn test_set_driver_attr_rejects_unknown_fields_and_out_of_range_values() {
    let field = set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "power_scalar", 1.0)
        .unwrap_err();
    assert!(field.contains("power_scalar"), "{field}");
    let high =
        set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "race_skill", 8.7).unwrap_err();
    assert!(high.contains("race_skill"), "{high}");
    // A track override may carry a negative offset, so the floor is -1.0, not 0.0.
    assert!(set_driver_attr_str(
        SAMPLE_DRIVER_ATTRS,
        1,
        "Richard Robarts",
        "vehicle_reliability",
        -0.25
    )
    .is_ok());
}

#[test]
fn test_set_driver_attr_leaves_the_rest_of_the_file_byte_identical() {
    let out =
        set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 2, "Ivan Capelli", "race_skill", 0.75).unwrap();
    assert_eq!(out.lines().count(), SAMPLE_DRIVER_ATTRS.lines().count());
    assert!(out.contains(
        r#"<driver livery_name="Goodyear Racing - C. Pace #8" tracks="Interlagos_Historic">"#
    ));
    assert_eq!(out.matches("<race_skill>0.87</race_skill>").count(), 1);
}

#[test]
fn test_set_driver_attr_writes_file_and_backs_it_up() {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_attr_write_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("F-Test.xml");
    std::fs::write(&file, SAMPLE_DRIVER_ATTRS).unwrap();

    set_driver_attr(&file, 2, "Ivan Capelli", "consistency", 0.81).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("F-Test.xml.bak")).unwrap(),
        SAMPLE_DRIVER_ATTRS
    );
    assert_eq!(
        parse_driver_attributes(&file)[2].attrs.get("consistency"),
        Some(&0.81)
    );

    // A rejected edit leaves the file alone.
    let before = std::fs::read_to_string(&file).unwrap();
    assert!(set_driver_attr(&file, 2, "Ivan Capelli", "race_skill", 9.9).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    std::fs::remove_dir_all(&dir).ok();
}

// ── Phantom entries (liveries AMS2 does not own) ──────────────────────────────

fn livery_set(items: &[&str]) -> std::collections::HashSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn test_mark_phantom_entries_flags_the_entry_with_no_livery() {
    let mut drivers = parse_driver_attributes_str(SAMPLE_DRIVER_ATTRS);
    // Capelli's livery is not installed; the other two are.
    let installed = livery_set(&["Goodyear Racing - C. Pace #8"]);
    mark_phantom_entries(&mut drivers, Some(&installed));
    assert_eq!(drivers[0].phantom, Some(false));
    // The per-track substitute shares Pace's livery, so it is real too.
    assert_eq!(drivers[1].phantom, Some(false));
    assert_eq!(drivers[2].phantom, Some(true));
}

#[test]
fn test_mark_phantom_entries_leaves_unknown_when_nothing_matches() {
    let mut drivers = parse_driver_attributes_str(SAMPLE_DRIVER_ATTRS);
    let installed = livery_set(&["A Completely Different Class #1 X. Y"]);
    mark_phantom_entries(&mut drivers, Some(&installed));
    // No livery mod for this class — absence proves nothing, so nothing is claimed.
    assert!(drivers.iter().all(|d| d.phantom.is_none()));
    mark_phantom_entries(&mut drivers, None);
    assert!(drivers.iter().all(|d| d.phantom.is_none()));
}

#[test]
fn test_without_phantom_seats_removes_seats_that_can_never_be_filled() {
    let seats = parse_seats_str(ROSTER);
    let all: Vec<String> = seats.iter().map(|s| s.livery.clone()).collect();
    // Everything installed except Brabham #8's De Angelis entry.
    let installed: std::collections::HashSet<String> = all
        .iter()
        .filter(|l| !l.contains("E. De Angelis"))
        .cloned()
        .collect();
    let kept = without_phantom_seats(seats.clone(), Some(&installed));
    assert_eq!(kept.len(), seats.len() - 1);
    assert!(!kept.iter().any(|s| s.driver == "Elio De Angelis"));
    // Warwick shares the Brabham #8 seat under his own livery, so the seat itself survives.
    assert!(kept.iter().any(|s| s.seat == "Brabham #8"));
}

#[test]
fn test_without_phantom_seats_is_a_no_op_when_unverifiable() {
    let seats = parse_seats_str(ROSTER);
    let unrelated = livery_set(&["Some Other Class #1 A. Driver"]);
    assert_eq!(
        without_phantom_seats(seats.clone(), Some(&unrelated)).len(),
        seats.len()
    );
    assert_eq!(
        without_phantom_seats(seats.clone(), None).len(),
        seats.len()
    );
}

#[test]
fn test_phantom_seat_removal_rescues_player_seat_inference() {
    // Reproduces the shipped 1978 problem: Shadow #17 is in the roster but AMS2 has no livery
    // for it, so no AI can ever fill it and it looks free in every session — competing with
    // ATS #9, the seat the player is really in.
    let roster = r#"<custom_ai_drivers>
        <driver livery_name="Shadow #16 H. Stuck"><name>Hans Stuck</name></driver>
        <driver livery_name="Shadow #17 C. Regazzoni"><name>Clay Regazzoni</name></driver>
        <driver livery_name="Arrows #35 R. Patrese"><name>Riccardo Patrese</name></driver>
        <driver livery_name="ATS #9 J. Mass"><name>Jochen Mass</name></driver>
    </custom_ai_drivers>"#;
    let seats = parse_seats_str(roster);
    let car = "Formula Retro Gen2";
    let rows: [(&str, &str, bool); 3] = [
        ("Nightrat", car, true),
        ("Hans Stuck", car, false),
        ("Riccardo Patrese", car, false),
    ];
    let g = grid(&rows);

    // Unfiltered, the dead seat is indistinguishable from the player's, so neither can be named.
    match infer_player_seat(&seats, &g) {
        PlayerSeat::Candidates(v) => {
            let names: Vec<&str> = v.iter().map(|s| s.seat.as_str()).collect();
            assert_eq!(names, vec!["Shadow #17", "ATS #9"]);
        }
        other => panic!("expected two candidates before filtering, got {other:?}"),
    }

    // With the phantom removed, only the player's real seat is left and it resolves outright.
    let installed = livery_set(&[
        "Shadow #16 H. Stuck",
        "Arrows #35 R. Patrese",
        "ATS #9 J. Mass",
    ]);
    let real = without_phantom_seats(seats, Some(&installed));
    match infer_player_seat(&real, &g) {
        PlayerSeat::Derived(seat) => assert_eq!(seat.seat, "ATS #9"),
        other => panic!("expected the player's seat to be derived, got {other:?}"),
    }
}

// ── Composite driver rating ───────────────────────────────────────────────────

fn attrs_of(pairs: &[(&str, f32)]) -> std::collections::BTreeMap<String, f32> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

#[test]
fn test_rating_weights_total_one_hundred() {
    let total: f32 = RATING_WEIGHTS.iter().map(|(_, w)| w).sum();
    assert_eq!(total, 100.0, "a driver at 1.00 everywhere must rate 100");
}

#[test]
fn test_rating_weights_only_use_real_attributes() {
    for (field, _) in RATING_WEIGHTS {
        assert!(
            DRIVER_ATTRS.contains(&field),
            "{field} is weighted but is not an attribute that gets parsed"
        );
    }
}

#[test]
fn test_rating_weights_exclude_non_skill_attributes() {
    // Higher is not better for these, so they must never move the rating.
    for field in [
        "aggression",
        "overdrive_style",
        "primary_path",
        "setup_downforce",
        "setup_downforce_randomness",
        "blue_flag_conceding",
        "weather_tyre_changes",
        "vehicle_reliability",
    ] {
        assert!(
            !RATING_WEIGHTS.iter().any(|(f, _)| *f == field),
            "{field} must not count toward a driver rating"
        );
    }
}

#[test]
fn test_rate_driver_is_100_at_the_ceiling_and_0_at_the_floor() {
    let top: Vec<(&str, f32)> = RATING_WEIGHTS.iter().map(|(f, _)| (*f, 1.0)).collect();
    assert_eq!(rate_driver(&attrs_of(&top)), Some(100.0));
    let bottom: Vec<(&str, f32)> = RATING_WEIGHTS.iter().map(|(f, _)| (*f, 0.0)).collect();
    assert_eq!(rate_driver(&attrs_of(&bottom)), Some(0.0));
}

#[test]
fn test_rate_driver_renormalises_over_declared_attributes_only() {
    // race_skill alone at 0.90 is a 90, not 27 — the other 70 points of weight are absent, not
    // zero, and a sparse entry must be rated on what it declares.
    let sparse = attrs_of(&[("race_skill", 0.90)]);
    assert_eq!(rate_driver(&sparse), Some(90.0));

    // Adding a weaker second attribute pulls it down by that attribute's share of the weight
    // present: (30*0.9 + 15*0.6) / 45 = 0.8.
    let two = attrs_of(&[("race_skill", 0.90), ("qualifying_skill", 0.60)]);
    assert_eq!(rate_driver(&two).map(|r| r.round()), Some(80.0));
}

#[test]
fn test_rate_driver_ignores_unweighted_attributes() {
    let plain = attrs_of(&[("race_skill", 0.80)]);
    let with_noise = attrs_of(&[
        ("race_skill", 0.80),
        ("aggression", 1.0),
        ("blue_flag_conceding", 0.0),
        ("vehicle_reliability", -0.25),
    ]);
    assert_eq!(rate_driver(&plain), rate_driver(&with_noise));
}

#[test]
fn test_rate_driver_needs_race_skill() {
    // Everything but pace: no basis for a number, so none is offered.
    let no_pace = attrs_of(&[("consistency", 0.9), ("stamina", 0.9), ("defending", 0.9)]);
    assert_eq!(rate_driver(&no_pace), None);
    assert_eq!(rate_driver(&attrs_of(&[])), None);
}

#[test]
fn test_parse_driver_attributes_carries_the_rating() {
    let drivers = parse_driver_attributes_str(SAMPLE_DRIVER_ATTRS);
    // Pace has 0.87 at weight 30 and 0.91 at weight 15; wet_skill 0.52 at weight 6.
    // (26.1 + 13.65 + 3.12) / 51 = 0.8406…
    assert_eq!(drivers[0].driver, "Carlos Pace");
    let r = drivers[0].rating.unwrap();
    assert!((r - 84.06).abs() < 0.01, "{r}");
    // Robarts declares race_skill only, so his rating is that alone.
    let robarts = drivers[1].rating.unwrap();
    assert!((robarts - 64.0).abs() < 0.01, "{robarts}");
}

// ── Documented value ranges ───────────────────────────────────────────────────
//
// Reiza publishes these in the thread `UserData/CustomAIDrivers/README.txt` links to. They are
// asserted literally so that loosening them has to be a deliberate edit to a test, not a quiet
// drift in a constant.

#[test]
fn test_scalar_range_matches_the_documented_one() {
    // "Valid values range from 0.900 to 1.100, where 1.000 means no change".
    assert_eq!(SCALAR_MIN, 0.9);
    assert_eq!(SCALAR_MAX, 1.1);
}

#[test]
fn test_scalars_validate_accepts_the_bounds_and_rejects_just_outside() {
    assert!(
        scalars(0.9, 1.0, 1.1).validate().is_ok(),
        "bounds are inclusive"
    );
    for bad in [(0.89, 1.0, 1.0), (1.0, 1.11, 1.0), (1.0, 1.0, 1.2)] {
        let s = scalars(bad.0, bad.1, bad.2);
        assert!(s.validate().is_err(), "{s:?} is outside 0.900-1.100");
    }
}

#[test]
fn test_attr_range_is_zero_to_one_for_personality_values() {
    // "valid personality values range is between 0 and 1 (inclusive)".
    assert_eq!(ATTR_MIN, 0.0);
    assert_eq!(ATTR_MAX, 1.0);
    for field in DRIVER_ATTRS {
        if field == "vehicle_reliability" {
            continue;
        }
        assert_eq!(attr_range(field), (0.0, 1.0), "{field}");
    }
}

#[test]
fn test_style_skills_at_neutral_or_absent_leave_the_rating_alone() {
    let base = [("race_skill", 0.9), ("qualifying_skill", 0.8), ("consistency", 0.85)];
    let plain = rate_driver(&attrs_of(&base)).unwrap();
    let mut neutral = base.to_vec();
    neutral.extend([("traction_skill", 0.5), ("brake_skill", 0.5), ("line_skill", 0.5)]);
    assert_eq!(rate_driver(&attrs_of(&neutral)).unwrap(), plain);
}

#[test]
fn test_style_skills_add_points_for_distance_from_neutral() {
    let base = [("race_skill", 0.8)];
    let plain = rate_driver(&attrs_of(&base)).unwrap();
    // Senna's shipped values: 8 * 0.05 + 8 * 0.20 + 4 * 0.15 = 2.6.
    let senna = attrs_of(&[
        ("race_skill", 0.8),
        ("traction_skill", 0.55),
        ("brake_skill", 0.7),
        ("line_skill", 0.65),
    ]);
    assert!((rate_driver(&senna).unwrap() - plain - 2.6).abs() < 1e-3);
    // And below 0.5 takes points: the whole range of one tag is ±4.
    let timid = attrs_of(&[("race_skill", 0.8), ("brake_skill", 0.0)]);
    assert!((rate_driver(&timid).unwrap() - plain + 4.0).abs() < 1e-3);
}

#[test]
fn test_style_bonus_keeps_the_rating_within_0_to_100() {
    let mut top: Vec<(&str, f32)> = RATING_WEIGHTS.iter().map(|(f, _)| (*f, 1.0)).collect();
    top.extend(STYLE_BONUS.iter().map(|(f, _)| (*f, 1.0)));
    assert_eq!(rate_driver(&attrs_of(&top)), Some(100.0));
    let mut bottom: Vec<(&str, f32)> = RATING_WEIGHTS.iter().map(|(f, _)| (*f, 0.0)).collect();
    bottom.extend(STYLE_BONUS.iter().map(|(f, _)| (*f, 0.0)));
    assert_eq!(rate_driver(&attrs_of(&bottom)), Some(0.0));
}

#[test]
fn test_style_bonus_does_not_rate_an_entry_without_race_skill() {
    assert_eq!(rate_driver(&attrs_of(&[("brake_skill", 0.9)])), None);
}

#[test]
fn test_style_bonus_only_counts_skills_and_never_a_weighted_tag() {
    for (field, w) in STYLE_BONUS {
        assert!(DRIVER_ATTRS.contains(&field), "{field}");
        assert!(w > 0.0, "{field}");
        assert!(!RATING_WEIGHTS.iter().any(|(f, _)| *f == field), "{field} counted twice");
    }
}

#[test]
fn test_rating_explanation_names_every_term() {
    let text = rating_explanation();
    for (field, _) in RATING_WEIGHTS.iter().chain(STYLE_BONUS.iter()) {
        assert!(text.contains(field), "{field} missing from: {text}");
    }
}

#[test]
fn test_the_v1_7_and_line_and_downforce_tags_are_read_and_written() {
    // Reiza's doc, V1.6.9.8 to V1.7.0: each is per driver and 0-1.
    let fields = [
        "traction_skill",
        "brake_skill",
        "line_skill",
        "overdrive_style",
        "primary_path",
        "setup_downforce",
        "setup_downforce_randomness",
    ];
    let mut xml = SAMPLE_DRIVER_ATTRS.to_string();
    for (i, field) in fields.iter().enumerate() {
        assert!(DRIVER_ATTRS.contains(field), "{field}");
        assert_eq!(attr_range(field), (0.0, 1.0), "{field}");
        let value = 0.3 + 0.05 * i as f32;
        xml = set_driver_attr_str(&xml, 0, "Carlos Pace", field, value).unwrap();
        assert!(set_driver_attr_str(&xml, 0, "Carlos Pace", field, 1.2).is_err());
    }
    let pace = &parse_driver_attributes_str(&xml)[0];
    for (i, field) in fields.iter().enumerate() {
        let got = pace.attrs[*field];
        assert!((got - (0.3 + 0.05 * i as f32)).abs() < 1e-4, "{field}: {got}");
    }
}

#[test]
fn test_vehicle_reliability_is_the_documented_exception() {
    // "if you go below 0.0 or above 1.0, that can be done too" — and the shipped files rely on
    // it, with 166 entries at -0.25 in F-Classic_Gen1 alone.
    let (lo, hi) = attr_range("vehicle_reliability");
    assert!(lo < 0.0 && hi > 1.0, "got {lo}..{hi}");
}

#[test]
fn test_attr_ranges_covers_every_editable_attribute() {
    let ranges = attr_ranges();
    assert_eq!(ranges.len(), DRIVER_ATTRS.len());
    for (field, lo, hi) in ranges {
        assert!(DRIVER_ATTRS.contains(&field));
        assert_eq!((lo, hi), attr_range(field));
    }
}

#[test]
fn test_set_driver_attr_enforces_the_documented_range_per_field() {
    // 1.02 race_skill exists in the shipped F-Classic_Gen2 but is outside the documented range,
    // so the writer refuses it rather than propagating a value the docs call invalid.
    let err =
        set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "race_skill", 1.02).unwrap_err();
    assert!(err.contains("race_skill"), "{err}");
    assert!(set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "race_skill", 1.0).is_ok());
    assert!(set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "race_skill", 0.0).is_ok());
    assert!(
        set_driver_attr_str(SAMPLE_DRIVER_ATTRS, 0, "Carlos Pace", "aggression", -0.1).is_err()
    );

    // The same values are fine for reliability, which the docs leave unbounded.
    for v in [-0.25, 1.15] {
        assert!(
            set_driver_attr_str(
                SAMPLE_DRIVER_ATTRS,
                0,
                "Carlos Pace",
                "vehicle_reliability",
                v
            )
            .is_ok(),
            "reliability {v} must be allowed"
        );
    }
}

// ── Baselines ────────────────────────────────────────────────────────────────

/// A class file on disk, in its own temp folder, for the baseline tests.
fn baseline_fixture(tag: &str) -> std::path::PathBuf {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ams2_baseline_{tag}_{ns}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("F-Classic_Gen1.xml");
    std::fs::write(&file, SAMPLE_WITH_SCALARS).unwrap();
    file
}

#[test]
fn test_a_baseline_is_taken_once_and_holds_the_original() {
    // The whole point: a file already backed up keeps the copy it has. Re-taking it after an edit
    // would quietly redefine what "reset" means, and the original would be gone.
    let file = baseline_fixture("once");
    assert!(!has_baseline(&file), "a fresh class has none");

    ensure_baseline(&file).unwrap();
    assert!(has_baseline(&file));
    assert_eq!(
        std::fs::read_to_string(baseline_path(&file)).unwrap(),
        SAMPLE_WITH_SCALARS
    );

    set_team_scalars(&file, "Williams", scalars(1.02, 1.01, 0.99)).unwrap();
    ensure_baseline(&file).unwrap();
    assert_eq!(
        std::fs::read_to_string(baseline_path(&file)).unwrap(),
        SAMPLE_WITH_SCALARS,
        "the baseline still holds the file as it was before any edit"
    );

    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn test_the_first_edit_records_a_baseline_by_itself() {
    // Nothing has to remember to call `ensure_baseline` before writing — the writer does it.
    let file = baseline_fixture("implicit");
    set_team_scalars(&file, "Williams", scalars(1.02, 1.01, 0.99)).unwrap();
    assert_eq!(
        std::fs::read_to_string(baseline_path(&file)).unwrap(),
        SAMPLE_WITH_SCALARS
    );
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn test_reset_restores_the_file_and_leaves_the_baseline_in_place() {
    let file = baseline_fixture("reset");
    set_team_scalars(&file, "Williams", scalars(1.02, 1.01, 0.99)).unwrap();
    assert_ne!(
        std::fs::read_to_string(&file).unwrap(),
        SAMPLE_WITH_SCALARS,
        "the edit landed"
    );

    reset_from_baseline(&file).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), SAMPLE_WITH_SCALARS);
    assert!(has_baseline(&file), "resetting is repeatable");

    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn test_reset_without_a_baseline_refuses_rather_than_emptying_the_file() {
    let file = baseline_fixture("no_baseline");
    let err = reset_from_baseline(&file).expect_err("there is nothing to restore from");
    assert!(err.contains("no baseline"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        SAMPLE_WITH_SCALARS,
        "and the file is untouched"
    );
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn test_set_baseline_adopts_the_current_file() {
    // The escape hatch from the one-time rule, for a roster hand-tuned after the app first
    // recorded a baseline. Without it the baseline holds the older version forever and a reset
    // would throw that tuning away.
    let file = baseline_fixture("adopt");
    set_team_scalars(&file, "Williams", scalars(1.02, 1.01, 0.99)).unwrap();
    let tuned = std::fs::read_to_string(&file).unwrap();

    set_baseline(&file).unwrap();
    assert_eq!(std::fs::read_to_string(baseline_path(&file)).unwrap(), tuned);

    // And reset now returns to the new baseline, not the shipped file.
    set_team_scalars(&file, "AGS", scalars(1.0, 1.0, 1.0)).unwrap();
    reset_from_baseline(&file).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), tuned);

    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn test_a_baseline_sits_beside_the_file_where_ams2_ignores_it() {
    // The game loads a CustomAIDrivers file only when its stem is a class in its own registry.
    // `F-Classic_Gen1.xml.bak` has the stem `F-Classic_Gen1.xml`, which is not a class name — so
    // keeping the baseline in the install folder cannot put a second roster on the grid.
    let file = std::path::Path::new("/ams2/UserData/CustomAIDrivers/F-Classic_Gen1.xml");
    let backup = baseline_path(file);
    assert_eq!(backup.file_name().unwrap(), "F-Classic_Gen1.xml.bak");
    assert_eq!(backup.parent(), file.parent());
    assert_eq!(
        class_of_file(backup.file_name().unwrap().to_str().unwrap()),
        "F-Classic_Gen1.xml",
        "not a class name, so AMS2 skips it"
    );
}

#[test]
fn test_baseline_operations_refuse_a_file_that_is_not_there() {
    let missing = std::env::temp_dir().join("ams2_baseline_missing_xyz/F-Classic_Gen1.xml");
    assert!(ensure_baseline(&missing).is_err());
    assert!(set_baseline(&missing).is_err());
    assert!(reset_from_baseline(&missing).is_err());
}

// ── GridFit: the grid raced against the grid it is judged on ─────────────────

/// [`ROSTER`] holds ten entries but nine cars: Brabham #8 is listed twice, once per driver who
/// sat in it that season. Counting liveries would call it a ten-car grid and report every full
/// one as short.
#[test]
fn test_seats_counts_cars_not_entries() {
    let seats = parse_seats_str(ROSTER);
    assert_eq!(seats.len(), 10);
    assert_eq!(car_count(&seats), 9);
}

/// The whole roster on track, with the player in one of its cars.
fn full_grid<'a>() -> Vec<(&'a str, &'a str, bool)> {
    vec![
        ("Nigel Mansell", M1, false),
        ("Nelson Piquet", M1, false),
        ("Riccardo Patrese", M1, false),
        ("Derek Warwick", M1, false),
        ("Alain Prost", M1, false),
        ("Thierry Boutsen", M1, false),
        ("Christian Danner", M1, false),
        ("Allan Berg", M1, false),
        ("Me", M1, true),
    ]
}

#[test]
fn test_a_full_grid_has_nothing_to_report() {
    let seats = parse_seats_str(ROSTER);
    let rows = full_grid();
    let fit = GridFit::measure(&seats, &grid(&rows));

    assert_eq!(fit.cars, 9);
    assert_eq!(fit.seats, 9);
    assert!(fit.is_full());
    assert_eq!(fit.note(), None);
}

#[test]
fn test_a_short_grid_says_so_and_names_both_numbers() {
    let seats = parse_seats_str(ROSTER);
    let rows: Vec<(&str, &str, bool)> = full_grid().into_iter().take(4).collect();
    let fit = GridFit::measure(&seats, &grid(&rows));

    assert_eq!(fit.short_by(), 5);
    assert_eq!(fit.stock_fill(), 0);
    let note = fit.note().expect("a short grid is worth saying");
    assert!(note.contains("4 cars"), "{note}");
    assert!(note.contains("9"), "{note}");
}

#[test]
fn test_stock_ai_padding_is_reported_separately_from_a_short_grid() {
    let seats = parse_seats_str(ROSTER);
    let mut rows = full_grid();
    rows.push(("Stock Driver 1", M1, false));
    rows.push(("Stock Driver 2", M1, false));
    let fit = GridFit::measure(&seats, &grid(&rows));

    assert_eq!(fit.stock_fill(), 2);
    assert_eq!(fit.short_by(), 0);
    assert!(!fit.is_full());
    let note = fit.note().expect("cars outside the roster are worth saying");
    assert!(note.contains("2 cars"), "{note}");
    assert!(note.contains("stock AI"), "{note}");
}

/// The case that matters most: the session was not run on this roster at all, so nothing can be
/// derived from it. Said first, because a short grid is beside the point when the grid is
/// somebody else's.
#[test]
fn test_a_grid_that_is_mostly_strangers_is_not_this_roster() {
    let seats = parse_seats_str(ROSTER);
    let rows = vec![
        ("Nigel Mansell", M1, false),
        ("Stranger A", M1, false),
        ("Stranger B", M1, false),
        ("Stranger C", M1, false),
        ("Me", M1, true),
    ];
    let fit = GridFit::measure(&seats, &grid(&rows));

    assert!(fit.not_roster());
    let note = fit.note().expect("a foreign grid is worth saying");
    assert!(note.contains("Not raced on this roster"), "{note}");
    assert!(note.contains("rating"), "{note}");
}

/// The same majority test [`infer_player_seat`] uses, so the two cannot disagree about whether
/// a session identifies its roster.
#[test]
fn test_not_roster_uses_the_same_threshold_as_seat_inference() {
    let seats = parse_seats_str(ROSTER);
    // Four of eight AI in the roster: exactly half, which is not a minority.
    let rows = vec![
        ("Nigel Mansell", M1, false),
        ("Nelson Piquet", M1, false),
        ("Riccardo Patrese", M1, false),
        ("Derek Warwick", M1, false),
        ("Stranger A", M1, false),
        ("Stranger B", M1, false),
        ("Stranger C", M1, false),
        ("Stranger D", M1, false),
        ("Me", M1, true),
    ];
    let g = grid(&rows);
    assert!(!GridFit::measure(&seats, &g).not_roster());
    assert!(!matches!(
        infer_player_seat(&seats, &g),
        PlayerSeat::RosterNotDetected { .. }
    ));
}

/// Nothing to measure against is not the same as a clean grid — the caller must be able to tell
/// "no roster" from "all fine", or it would report a career with no rosters as perfect.
#[test]
fn test_no_roster_means_no_verdict() {
    let rows = full_grid();
    let fit = GridFit::measure(&[], &grid(&rows));
    assert_eq!(fit.seats, 0);
    assert!(!fit.is_full());
    assert!(!fit.not_roster());
    assert_eq!(fit.note(), None);
}

// ── Per-track overrides are not extra drivers ────────────────────────────────
//
// Mirrors F-Vintage_Gen2: Ferrari #11 is Amon's car, with Tino Brambilla standing in for one
// race, and the other two entries carry a per-track tweak without renaming anyone. Reading an
// override as a full-time entry made that file 27 drivers of a 26-car grid, and handed Ferrari
// the stand-in's weaker skill as the bar a newcomer had to beat.
const STAND_IN_ROSTER: &str = r#"<custom_ai_drivers>
    <driver livery_name="Ferrari #11 C. Amon">
        <name>Chris Amon</name>
        <race_skill>0.87</race_skill>
    </driver>
    <driver livery_name="Ferrari #11 C. Amon" tracks="Monza_1971">
        <name>Tino Brambilla</name>
        <race_skill>0.68</race_skill>
    </driver>
    <driver livery_name="Ferrari #12 P. Rodriguez">
        <name>Pedro Rodriguez</name>
        <race_skill>0.73</race_skill>
    </driver>
    <driver livery_name="BRM #14 J. Surtees">
        <name>John Surtees</name>
        <race_skill>0.85</race_skill>
    </driver>
    <driver livery_name="BRM #14 J. Surtees" tracks="Silverstone_1975_No_Chicane">
        <race_skill>0.89</race_skill>
    </driver>
</custom_ai_drivers>"#;

#[test]
fn test_a_per_track_stand_in_is_not_an_extra_car() {
    let seats = parse_seats_str(STAND_IN_ROSTER);
    // The stand-in keeps an entry — see the next test for what it is for — but the roster
    // still fields three cars.
    assert_eq!(seats.len(), 4);
    assert_eq!(car_count(&seats), 3);
}

/// The reason the stand-in stays in the seat list. At Monza, AMS2 fields Brambilla instead of
/// Amon; drop him and that grid reads as a car the roster does not know, with Ferrari #11
/// apparently free for the player to have claimed.
#[test]
fn test_a_stand_in_still_fills_the_seat_they_replace() {
    let seats = parse_seats_str(STAND_IN_ROSTER);
    let rows = vec![
        ("Tino Brambilla", M1, false),
        ("Pedro Rodriguez", M1, false),
        ("Me", M1, true),
    ];
    let g = grid(&rows);

    let fit = GridFit::measure(&seats, &g);
    assert_eq!(fit.stock_fill(), 0, "the stand-in is a roster car");
    assert_eq!(fit.note(), None, "a full grid, whoever is in the Ferrari");

    match infer_player_seat(&seats, &g) {
        PlayerSeat::Derived(seat) => assert_eq!(seat.seat, "BRM #14"),
        other => panic!("both Ferraris were taken, so BRM #14 is the only seat left: {other:?}"),
    }
}

/// The bar is the seat a newcomer would displace, and nobody displaces a driver who is there
/// for one weekend. Ferrari asks for Rodriguez's 0.73, not Brambilla's 0.68.
#[test]
fn test_a_per_track_stand_in_is_not_the_incumbent() {
    let skills = parse_team_skills_str(STAND_IN_ROSTER);
    assert_eq!(skills.get("Ferrari"), Some(&0.73));
    // The unnamed override is a tweak to Surtees, not a second BRM driver.
    assert_eq!(skills.get("BRM"), Some(&0.85));
}

#[test]
fn test_a_per_track_stand_in_is_not_one_of_the_teams_drivers() {
    let cars = parse_car_performance_str(STAND_IN_ROSTER);
    let ferrari = cars.iter().find(|c| c.team == "Ferrari").unwrap();
    assert_eq!(ferrari.drivers, vec!["Chris Amon", "Pedro Rodriguez"]);
}

/// A stand-in is still driving that team's car, so the live grid names them correctly.
#[test]
fn test_a_stand_in_resolves_to_the_team_they_drive_for() {
    let teams = parse_driver_teams_str(STAND_IN_ROSTER);
    assert_eq!(teams.get("Tino Brambilla").map(String::as_str), Some("Ferrari"));
}

/// The Driver Performance tab lists every override, including the ones that only retune the
/// regular driver. Those used to be dropped entirely — the tab had a Tracks column it could
/// only ever fill from the rarer kind of override, the kind that renames the driver.
#[test]
fn test_an_override_with_no_name_is_listed_under_the_driver_it_modifies() {
    let rows = parse_driver_attributes_str(STAND_IN_ROSTER);
    assert_eq!(rows.len(), 5, "three regular entries and two overrides");

    let surtees_tweak = &rows[4];
    assert_eq!(surtees_tweak.driver, "John Surtees");
    assert_eq!(
        surtees_tweak.tracks.as_deref(),
        Some("Silverstone_1975_No_Chicane")
    );
    assert_eq!(surtees_tweak.attrs.get("race_skill"), Some(&0.89));

    // The one that does rename keeps its own name rather than inheriting.
    assert_eq!(rows[1].driver, "Tino Brambilla");
    assert_eq!(rows[1].tracks.as_deref(), Some("Monza_1971"));
}

/// The index the tab sends back must land on the block it was shown. An override row and the
/// entry it modifies carry the same driver name, so nothing but the position separates them.
#[test]
fn test_editing_a_track_override_row_writes_to_that_block() {
    let out = set_driver_attr_str(STAND_IN_ROSTER, 4, "John Surtees", "race_skill", 0.91).unwrap();
    let rows = parse_driver_attributes_str(&out);

    assert_eq!(rows[4].attrs.get("race_skill"), Some(&0.91), "the override");
    assert_eq!(rows[3].attrs.get("race_skill"), Some(&0.85), "Surtees himself");
}

/// The staleness guard still bites on a row whose name is inherited: an index from a table
/// loaded before the file changed must not retune whoever now sits at that position.
#[test]
fn test_editing_a_track_override_row_still_checks_the_driver() {
    let err = set_driver_attr_str(STAND_IN_ROSTER, 4, "Chris Amon", "race_skill", 0.91)
        .expect_err("position 4 is Surtees' override, not Amon");
    assert!(err.contains("John Surtees"), "{err}");
}

/// A per-track block is left as it is, so its tuning still wins at those tracks. That now holds
/// for one that names a stand-in, which used to be written like a regular entry.
#[test]
fn test_team_scalars_leave_a_stand_ins_block_alone() {
    let out = set_team_scalars_str(STAND_IN_ROSTER, "Ferrari", scalars(0.97, 1.0, 1.0)).unwrap();
    let brambilla = out
        .split("<driver")
        .find(|b| b.contains("Monza_1971"))
        .unwrap();
    assert!(
        !brambilla.contains("power_scalar"),
        "the override should be untouched: {brambilla}"
    );
    // The regular entries did get the edit.
    assert_eq!(out.matches("<power_scalar>0.97</power_scalar>").count(), 2);
}


/// `note` and `confirmation` are opposite halves of the same judgement: exactly one of them
/// ever has something to say, so a caller cannot put a warning and a tick on screen together.
#[test]
fn test_a_grid_is_either_worth_warning_about_or_worth_confirming() {
    let seats = parse_seats_str(STAND_IN_ROSTER);
    let full = vec![
        ("Chris Amon", M1, false),
        ("Pedro Rodriguez", M1, false),
        ("Me", M1, true),
    ];
    let short: Vec<(&str, &str, bool)> = full.iter().take(2).cloned().collect();

    for rows in [&full, &short] {
        let fit = GridFit::measure(&seats, &grid(rows));
        assert_ne!(
            fit.note().is_some(),
            fit.confirmation().is_some(),
            "exactly one of the two speaks: {fit:?}"
        );
    }

    let fit = GridFit::measure(&seats, &grid(&full));
    assert!(fit.confirmation().unwrap().contains("all 3 cars"), "{fit:?}");

    // Nothing to measure against stays silent both ways: it is not good news.
    let nothing = GridFit::measure(&[], &grid(&full));
    assert_eq!(nothing.note(), None);
    assert_eq!(nothing.confirmation(), None);
}

// ── Removing per-track entries ───────────────────────────────────────────────

#[test]
fn test_removing_a_per_track_entry_leaves_the_rest_of_the_file_alone() {
    let out = remove_driver_entry_str(STAND_IN_ROSTER, 1, "Tino Brambilla").unwrap();
    let rows = parse_driver_attributes_str(&out);

    assert_eq!(rows.len(), 4, "one entry fewer");
    assert!(
        !rows.iter().any(|r| r.driver == "Tino Brambilla"),
        "the stand-in is gone"
    );
    // The car he stood in for is untouched, and still a car.
    let seats = parse_seats_str(&out);
    assert_eq!(car_count(&seats), 3);
    assert_eq!(
        parse_team_skills_str(&out).get("Ferrari"),
        Some(&0.73),
        "removing a stand-in cannot move the bar, which was never his"
    );
}

/// The entry that only retunes its driver — the kind that has no name of its own. It is listed
/// under the driver it modifies, so that is the name the guard is given.
#[test]
fn test_removing_an_unnamed_per_track_entry_works_too() {
    let out = remove_driver_entry_str(STAND_IN_ROSTER, 4, "John Surtees").unwrap();
    let rows = parse_driver_attributes_str(&out);

    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|r| r.tracks.as_deref() != Some("Silverstone_1975_No_Chicane")));
    // Surtees himself is still there, on his own value.
    let him = rows.iter().find(|r| r.driver == "John Surtees").unwrap();
    assert_eq!(him.attrs.get("race_skill"), Some(&0.85));
}

/// The rule that makes this safe to offer at all: a regular entry is a car on the grid, and
/// removing one would shrink the field every expected finishing position is derived from.
#[test]
fn test_a_regular_entry_cannot_be_removed() {
    let err = remove_driver_entry_str(STAND_IN_ROSTER, 0, "Chris Amon")
        .expect_err("Amon holds a seat");
    assert!(err.contains("per-track"), "{err}");
}

#[test]
fn test_removing_checks_the_driver_at_that_position() {
    let err = remove_driver_entry_str(STAND_IN_ROSTER, 1, "Chris Amon")
        .expect_err("position 1 is the stand-in, not Amon");
    assert!(err.contains("Tino Brambilla"), "{err}");
}

#[test]
fn test_removing_leaves_no_blank_line_behind() {
    let out = remove_driver_entry_str(STAND_IN_ROSTER, 1, "Tino Brambilla").unwrap();
    assert!(!out.contains("\n\n"), "a hole was left in the file:\n{out}");
}

#[test]
fn test_clearing_a_class_removes_every_per_track_entry_and_nothing_else() {
    let (out, removed) = remove_track_entries_str(STAND_IN_ROSTER);
    assert_eq!(removed, 2);

    let rows = parse_driver_attributes_str(&out);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.tracks.is_none()));
    // Every car and every regular driver survives, which is what makes it safe to offer as one
    // click: the grid is the grid it was.
    assert_eq!(car_count(&parse_seats_str(&out)), 3);
    assert_eq!(
        rows.iter().map(|r| r.driver.as_str()).collect::<Vec<_>>(),
        vec!["Chris Amon", "Pedro Rodriguez", "John Surtees"]
    );
}

#[test]
fn test_clearing_a_class_with_nothing_to_clear_changes_nothing() {
    let (out, removed) = remove_track_entries_str(ROSTER);
    assert_eq!(removed, 0);
    assert_eq!(out, ROSTER);
}

/// A 1984 grid on a 1983 skinpack: the Osella can only be fielded in the Theodore livery, and
/// Mansell's Lotus-Renault in the old Lotus-Ford one.
const ANNOTATED_ROSTER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<custom_ai_drivers>
    <!-- team: Not A Team, this comment sits outside every driver -->
    <driver livery_name="Lotus-Renault #11 de Angelis">
        <name>Elio de Angelis</name>
        <power_scalar>0.97</power_scalar>
        <race_skill>0.92</race_skill>
    </driver>
    <driver livery_name="Lotus-Ford #12 Mansell">
        <!-- team: Lotus-Renault -->
        <name>Nigel Mansell</name>
        <power_scalar>1.00</power_scalar>
        <race_skill>0.90</race_skill>
    </driver>
    <driver livery_name="Theodore-Ford #34 Cecotto">
        <!-- TEAM:   Osella-Alfa Romeo   -->
        <name>Piercarlo Ghinzani</name>
        <race_skill>0.75</race_skill>
    </driver>
    <driver livery_name="Theodore-Ford #34 Cecotto" tracks="Monza">
        <name>Jo Gartner</name>
    </driver>
    <driver livery_name="Spirit-Honda #40 Johansson">
        <!-- team: -->
        <!-- Spirit-Hart 101 -->
        <name>Mauro Baldi</name>
    </driver>
</custom_ai_drivers>
"#;

#[test]
fn test_a_team_annotation_names_the_team_instead_of_the_livery() {
    let teams = parse_driver_teams_str(ANNOTATED_ROSTER);
    assert_eq!(teams["Nigel Mansell"], "Lotus-Renault");
    // Case and padding are forgiven: it is a hand-written comment.
    assert_eq!(teams["Piercarlo Ghinzani"], "Osella-Alfa Romeo");
    // An entry without one, an empty one, or an unrelated comment keeps the livery's team.
    assert_eq!(teams["Elio de Angelis"], "Lotus-Renault");
    assert_eq!(teams["Mauro Baldi"], "Spirit-Honda");
}

#[test]
fn test_a_team_annotation_applies_only_to_its_own_block() {
    // A per-track block carries none of its own, so it falls back to the livery — an
    // annotation is not inherited, and one outside every block names nobody.
    let teams = parse_driver_teams_str(ANNOTATED_ROSTER);
    assert_eq!(teams["Jo Gartner"], "Theodore-Ford");
    assert!(!teams.values().any(|t| t.starts_with("Not A Team")));
}

#[test]
fn test_annotated_entries_join_the_team_they_name() {
    let cars = parse_car_performance_str(ANNOTATED_ROSTER);
    let lotus = cars.iter().find(|c| c.team == "Lotus-Renault").unwrap();
    assert_eq!(lotus.drivers, vec!["Elio de Angelis", "Nigel Mansell"]);
    // First occurrence wins, as for any team.
    assert_eq!(lotus.power_scalar, 0.97);
    assert!(!cars.iter().any(|c| c.team == "Lotus-Ford"));

    // The team bar is the weaker of the two, as for any two-car team.
    let skills = parse_team_skills_str(ANNOTATED_ROSTER);
    assert_eq!(skills["Lotus-Renault"], 0.90);
    assert_eq!(skills["Osella-Alfa Romeo"], 0.75);

    let liveries = parse_team_liveries_str(ANNOTATED_ROSTER);
    assert_eq!(
        liveries["Lotus-Renault"],
        vec!["Lotus-Renault #11 de Angelis", "Lotus-Ford #12 Mansell"]
    );
}

#[test]
fn test_annotated_seats_keep_their_own_car_number() {
    let seats = parse_seats_str(ANNOTATED_ROSTER);
    let seat = |driver: &str| seats.iter().find(|s| s.driver == driver).unwrap();
    assert_eq!(seat("Nigel Mansell").seat, "Lotus-Renault #12");
    assert_eq!(seat("Elio de Angelis").seat, "Lotus-Renault #11");
    assert_eq!(seat("Piercarlo Ghinzani").seat, "Osella-Alfa Romeo #34");
    // Still the livery AMS2 binds to: the phantom check must keep matching the manifest.
    assert_eq!(seat("Nigel Mansell").livery, "Lotus-Ford #12 Mansell");

    let rows = parse_driver_attributes_str(ANNOTATED_ROSTER);
    assert_eq!(rows[1].team, "Lotus-Renault");
    assert_eq!(rows[1].livery, "Lotus-Ford #12 Mansell");
}

/// A pack that names each livery for its driver alone (the F1 1961-1965 pack): neither team nor
/// number is in the name, so the roster gives both.
const NUMBERED_ROSTER: &str = r#"<custom_ai_drivers>
    <driver livery_name="Jim Clark 1961">
        <!-- team: Lotus-Climax -->
        <!-- number: 34 -->
        <name>Jim Clark</name>
    </driver>
    <driver livery_name="Innes Ireland 1961">
        <!-- team: Lotus-Climax -->
        <!-- Number: 32 -->
        <name>Innes Ireland</name>
    </driver>
    <driver livery_name="Masten Gregory 1961">
        <!-- team: Camoradi -->
        <!-- number: 44 -->
        <name>Masten Gregory</name>
    </driver>
    <driver livery_name="Masten Gregory 1961" tracks="Nurb_1971_Nords">
        <!-- team: Camoradi -->
        <!-- number: 44 -->
        <name>Ian Burgess</name>
    </driver>
    <driver livery_name="Carel Godin de Beaufort 1961">
        <!-- team: Ecurie Maarsbergen -->
        <!-- number: one -->
        <name>Carel Godin de Beaufort</name>
    </driver>
    <driver livery_name="Lotus-Ford #12 Mansell">
        <!-- number: 5 -->
        <name>Nigel Mansell</name>
    </driver>
</custom_ai_drivers>
"#;

#[test]
fn test_a_number_annotation_keeps_two_annotated_cars_two_seats() {
    let seats = parse_seats_str(NUMBERED_ROSTER);
    let seat = |driver: &str| seats.iter().find(|s| s.driver == driver).unwrap().seat.clone();
    assert_eq!(seat("Jim Clark"), "Lotus-Climax #34");
    assert_eq!(seat("Innes Ireland"), "Lotus-Climax #32");
    // A stand-in sits in the car they stand in for.
    assert_eq!(seat("Ian Burgess"), "Camoradi #44");
    // Not a number: no annotation, and the livery has none either.
    assert_eq!(seat("Carel Godin de Beaufort"), "Ecurie Maarsbergen");
    // The annotation wins over the livery's own number, as the team annotation does.
    assert_eq!(seat("Nigel Mansell"), "Lotus-Ford #5");
    assert_eq!(car_count(&seats), 5);

    let stand_ins = stand_ins_str(NUMBERED_ROSTER);
    assert_eq!(stand_ins.len(), 1);
    assert_eq!(stand_ins[0].seat, "Camoradi #44");
}

#[test]
fn test_team_scalars_reach_annotated_entries_and_keep_the_annotation() {
    let out =
        set_team_scalars_str(ANNOTATED_ROSTER, "Lotus-Renault", scalars(0.95, 1.0, 1.0)).unwrap();
    assert_eq!(out.matches("<power_scalar>0.95</power_scalar>").count(), 2);
    assert!(out.contains("<!-- team: Lotus-Renault -->"));
    assert_eq!(parse_driver_teams_str(&out)["Nigel Mansell"], "Lotus-Renault");

    // The livery's own team is no longer a team of this file.
    assert!(set_team_scalars_str(ANNOTATED_ROSTER, "Lotus-Ford", scalars(1.0, 1.0, 1.0)).is_err());
}

#[test]
fn test_a_twin_the_roster_declares_is_a_car_on_the_grid_not_a_fault() {
    // As the 1989 grid saved at Monza, while a livery pack made the second Ferrari model show
    // the first one's names: opponents drawn from more cars than seats ran Berger and Mansell
    // twice and left Boutsen and Warwick out — AMS2's draw, not a roster fault. Here 8 seats are
    // 10 cars, and 7 opponents are drawn from the 9 the player leaves.
    let roster = "<custom_ai_drivers>\
        <driver livery_name=\"Ferrari #27\"><!-- cars: 2 --><name>Nigel Mansell</name></driver>\
        <driver livery_name=\"Ferrari #28\"><!-- cars: 2 --><name>Gerhard Berger</name></driver>\
        <driver livery_name=\"Williams-Renault #5\"><name>Thierry Boutsen</name></driver>\
        <driver livery_name=\"Williams-Renault #6\"><name>Riccardo Patrese</name></driver>\
        <driver livery_name=\"Arrows-Ford #9\"><name>Derek Warwick</name></driver>\
        <driver livery_name=\"Arrows-Ford #10\"><name>Eddie Cheever</name></driver>\
        <driver livery_name=\"Minardi-Ford #23\"><name>Pierluigi Martini</name></driver>\
        <driver livery_name=\"Minardi-Ford #24\"><name>Luis Perez-Sala</name></driver>\
        </custom_ai_drivers>";
    let seats = parse_seats_str(roster);
    assert_eq!(car_count(&seats), 8);
    assert_eq!(grid_cars(&seats), 10);
    let ferraris: Vec<&str> =
        seats.iter().filter(|s| s.extra_cars == 1).map(|s| s.driver.as_str()).collect();
    assert_eq!(ferraris, ["Nigel Mansell", "Gerhard Berger"]);

    let driver_of = |seat: &str| seats.iter().find(|s| s.seat == seat).unwrap().driver.clone();
    let out = [driver_of("Williams-Renault #5"), driver_of("Arrows-Ford #9"), driver_of("Minardi-Ford #24")];
    let mut names: Vec<String> = seats
        .iter()
        .filter(|s| !s.stand_in && !out.contains(&s.driver))
        .map(|s| s.driver.clone())
        .collect();
    names.extend(ferraris.iter().map(|s| s.to_string()));
    assert_eq!(names.len(), 7);
    let mut rows: Vec<(&str, &str, bool)> = names.iter().map(|n| (n.as_str(), "car", false)).collect();
    rows.push(("Nightrat", "car", true));
    let monza = grid(&rows);
    assert_eq!(roster_fault(&seats, &monza, Some("Minardi-Ford #24"), "F-Classic_Gen3.xml"), None);
    let fit = GridFit::measure(&seats, &monza);
    assert_eq!(fit.short_by(), 2, "10 cars fit, 8 raced");

    // 25 opponents: every car, the twins included, is a full grid.
    let mut full = names.clone();
    full.extend(out[..2].iter().cloned());
    let mut rows: Vec<(&str, &str, bool)> = full.iter().map(|n| (n.as_str(), "car", false)).collect();
    rows.push(("Nightrat", "car", true));
    let full_grid = grid(&rows);
    assert!(GridFit::measure(&seats, &full_grid).is_full());
    assert_eq!(roster_fault(&seats, &full_grid, Some("Minardi-Ford #24"), "F-Classic_Gen3.xml"), None);
}

#[test]
fn test_a_cars_annotation_counts_only_a_number_of_two_or_more() {
    let xml = "<custom_ai_drivers>\
        <driver livery_name=\"A #1\"><!-- cars: 3 --><name>A</name></driver>\
        <driver livery_name=\"B #2\"><!-- cars: two --><name>B</name></driver>\
        <driver livery_name=\"C #3\"><!-- cars: 1 --><name>C</name></driver>\
        <driver livery_name=\"C #3\" tracks=\"monza\"><!-- cars: 5 --><name>D</name></driver>\
        </custom_ai_drivers>";
    let seats = parse_seats_str(xml);
    let extra: Vec<usize> = seats.iter().map(|s| s.extra_cars).collect();
    assert_eq!(extra, [2, 0, 0, 4]);
    // A stand-in's annotation is not the car's.
    assert_eq!(grid_cars(&seats), 3 + 2);
}
