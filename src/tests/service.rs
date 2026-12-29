//! The application layer driven directly — no TCP, no JSON. The HTTP routes are covered end to
//! end in `src/tests/server.rs`; these pin that the rules hold for any front end calling `App`.

use super::*;
use crate::career::data_store::{CareerMode, ChampionshipStatus};
use std::sync::{Arc, Mutex, RwLock};

/// An `App` over a fresh folder-layout career in its own temp directory. Dropping the returned
/// path's parent cleans everything up.
fn test_app(tag: &str, mode: CareerMode) -> (App, PathBuf) {
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("ams2_service_{tag}_{ns}"));
    let career = root.join("career").join("career.json");
    std::fs::create_dir_all(career.parent().unwrap()).unwrap();
    let store = Arc::new(RwLock::new(CareerData {
        mode,
        ..CareerData::default()
    }));
    let app = App::new(
        store,
        Arc::new(RwLock::new(career)),
        root.clone(),
        root.join("track_layouts"),
        root.join("config.json"),
        Arc::new(Mutex::new(crate::game::spotter::SpotterConfig::default())),
    );
    (app, root)
}

fn season(name: &str) -> NewChampionship {
    NewChampionship {
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn test_mode_can_be_set_once_and_never_changed() {
    let (app, root) = test_app("mode", CareerMode::Unset);
    assert!(matches!(
        app.set_career_mode(CareerMode::Unset),
        Err(AppError::BadRequest(_))
    ));
    assert_eq!(
        app.set_career_mode(CareerMode::Multiplayer),
        Ok(CareerMode::Multiplayer)
    );
    assert!(matches!(
        app.set_career_mode(CareerMode::Singleplayer),
        Err(AppError::Conflict(_))
    ));
    // The answer reached the file, not only memory.
    let saved = crate::career::data_store::try_load_data(&app.active_path()).unwrap();
    assert_eq!(saved.mode, CareerMode::Multiplayer);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_singleplayer_season_needs_a_roster_and_a_calendar() {
    let (app, root) = test_app("sp_new", CareerMode::Singleplayer);
    assert!(matches!(
        app.create_championship(season("1978")),
        Err(AppError::BadRequest(_))
    ));
    let with_roster = NewChampionship {
        custom_ai_file: Some("F-Classic_Gen1.xml".into()),
        ..season("1978")
    };
    match app.create_championship(with_roster.clone()) {
        Err(AppError::BadRequest(msg)) => assert!(msg.contains("how many races"), "{msg}"),
        other => panic!("expected a refusal for the missing calendar, got {other:?}"),
    }
    let champ = app
        .create_championship(NewChampionship {
            planned_rounds: Some(10),
            ..with_roster
        })
        .unwrap();
    // A singleplayer season is the current one the moment it exists.
    assert_eq!(champ.status, ChampionshipStatus::Active);
    assert_eq!(app.data().championships.len(), 1);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_singleplayer_runs_one_season_at_a_time() {
    let (app, root) = test_app("sp_one", CareerMode::Singleplayer);
    let new = |name: &str| NewChampionship {
        custom_ai_file: Some("F-Classic_Gen1.xml".into()),
        planned_rounds: Some(8),
        ..season(name)
    };
    let first = app.create_championship(new("1978")).unwrap();
    assert!(matches!(
        app.create_championship(new("1979")),
        Err(AppError::Conflict(_))
    ));
    app.patch_championship(
        &first.id,
        ChampionshipPatch {
            status: Some(ChampionshipStatus::Final),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(app.create_championship(new("1979")).is_ok());
    // And the finished one stays finished.
    assert!(matches!(
        app.patch_championship(
            &first.id,
            ChampionshipPatch {
                status: Some(ChampionshipStatus::Active),
                ..Default::default()
            },
        ),
        Err(AppError::Conflict(_))
    ));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_multiplayer_refuses_a_roster() {
    let (app, root) = test_app("mp_roster", CareerMode::Multiplayer);
    let refused = app.create_championship(NewChampionship {
        custom_ai_file: Some("F-Classic_Gen1.xml".into()),
        ..season("League")
    });
    assert!(matches!(refused, Err(AppError::Conflict(_))));
    assert!(app.create_championship(season("League")).is_ok());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_missing_things_are_not_found_rather_than_empty() {
    let (app, root) = test_app("missing", CareerMode::Singleplayer);
    assert!(matches!(app.offers("nope"), Err(AppError::NotFound(_))));
    assert!(matches!(app.grid_check("nope"), Err(AppError::NotFound(_))));
    assert!(matches!(app.add_round("nope"), Err(AppError::NotFound(_))));
    assert!(matches!(
        app.delete_championship("nope"),
        Err(AppError::NotFound(_))
    ));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_spotter_patch_changes_only_what_it_names_and_is_remembered() {
    let (app, root) = test_app("spotter", CareerMode::Unset);
    app.patch_spotter(SpotterPatch {
        enabled: Some(true),
        voice: Some(Some("Zira".into())),
        ..Default::default()
    });
    let status = app.patch_spotter(SpotterPatch {
        player: Some(Some("Senna".into())),
        ..Default::default()
    });
    assert_eq!(
        status,
        SpotterStatus {
            enabled: true,
            player: Some("Senna".into()),
            voice: Some("Zira".into()),
        }
    );
    // `Some(None)` clears, rather than leaving alone.
    let cleared = app.patch_spotter(SpotterPatch {
        voice: Some(None),
        ..Default::default()
    });
    assert_eq!(cleared.voice, None);
    let cfg = app.config();
    assert!(cfg.spotter_enabled);
    assert_eq!(cfg.spotter_name.as_deref(), Some("Senna"));
    assert_eq!(cfg.spotter_voice, None);
    std::fs::remove_dir_all(&root).ok();
}

// ── The live frame ────────────────────────────────────────────────────────────

fn driver(name: &str, player: bool, lap: f32, sectors: [f32; 3], in_pits: bool) -> crate::game::shared_memory::ParticipantData {
    crate::game::shared_memory::ParticipantData {
        name: name.into(),
        car_name: "F3".into(),
        car_class: String::new(),
        is_active: true,
        is_player: player,
        race_position: 1,
        laps_completed: 3,
        current_lap: 4,
        current_lap_distance: 0.0,
        cur_s1: -1.0,
        cur_s2: -1.0,
        cur_s3: -1.0,
        best_s1: sectors[0],
        best_s2: sectors[1],
        best_s3: sectors[2],
        fastest_lap_time: lap,
        last_lap_time: 0.0,
        world_pos_x: 0.0,
        world_pos_z: 0.0,
        interval_gap_secs: 0.0,
        interval_gap_laps: 0,
        in_pits,
        race_state: 0,
    }
}

/// A connected practice session at Spa with the player on track at `ride` cm per corner.
fn live(ride: [f32; 4]) -> crate::game::shared_memory::LiveSessionData {
    let mut d = crate::game::shared_memory::disconnected();
    d.connected = true;
    d.game_state = 2;
    d.session_state = crate::career::data_store::SESSION_PRACTICE;
    d.track_location = "Spa".into();
    d.track_variation = "GP".into();
    d.car_name = "F3".into();
    d.participants = vec![driver("Me", true, 0.0, [0.0; 3], false)];
    d.num_participants = 1;
    d.player_telemetry.ride_height = ride;
    d
}

#[test]
fn test_session_bests_ignore_unset_times() {
    let mut d = live([0.0; 4]);
    d.participants = vec![
        driver("A", false, 101.0, [30.0, -1.0, 40.0], false),
        driver("B", false, 0.0, [31.0, 33.0, 0.0], false),
        driver("C", false, 99.5, [32.0, 34.0, 39.0], false),
    ];
    assert_eq!(
        session_bests(&d),
        SessionBests { lap: 99.5, s1: 30.0, s2: 33.0, s3: 39.0 }
    );
    d.participants.clear();
    assert_eq!(session_bests(&d), SessionBests::default());
}

/// A driver whose best sectors are 25 / 30 / 35, with `cur` as this lap's.
fn timed(cur: [f32; 3]) -> crate::game::shared_memory::ParticipantData {
    let mut p = driver("A", false, 90.0, [25.0, 30.0, 35.0], false);
    (p.cur_s1, p.cur_s2, p.cur_s3) = (cur[0], cur[1], cur[2]);
    p
}

fn cells_of(participants: Vec<crate::game::shared_memory::ParticipantData>) -> Vec<[SectorCell; 3]> {
    let mut d = live([0.0; 4]);
    d.participants = participants;
    sector_cells(&d, &session_bests(&d))
}

fn cell(time: f32, mark: SectorMark) -> SectorCell {
    SectorCell { time, mark }
}

#[test]
fn test_a_sector_faster_than_the_drivers_best_is_a_partial_and_not_shown() {
    // Monza 1984 as AMS2 reported it: S1 01.737 for a car that left the pits mid-sector. It
    // never entered the best, so it is a fragment — showing it purple called it the session's
    // fastest. The driver's best stands in for it.
    let cells = cells_of(vec![timed([1.737, -1.0, -1.0])]);
    assert_eq!(cells[0][0], cell(25.0, SectorMark::Best));
}

#[test]
fn test_a_sector_spent_partly_in_the_garage_is_not_shown() {
    // 9:09.152: the sector the car sat out in the garage.
    let cells = cells_of(vec![timed([-1.0, 549.152, -1.0])]);
    assert_eq!(cells[0][1].time, 30.0);
}

#[test]
fn test_a_counted_sector_is_shown_and_coloured() {
    let cells = cells_of(vec![
        timed([25.0, 31.5, -1.0]),
        // A second driver with faster bests, so the first one's are only personal.
        {
            let mut p = driver("B", false, 89.0, [24.0, 29.0, 34.0], false);
            p.cur_s1 = 24.5;
            p
        },
    ]);
    // This lap's S1 equals the driver's own best: green. S2 is slower: plain. No S3 yet this
    // lap: the best stands, plain because the session's is faster.
    assert_eq!(
        cells[0],
        [
            cell(25.0, SectorMark::Personal),
            cell(31.5, SectorMark::Plain),
            cell(35.0, SectorMark::Plain),
        ]
    );
    // B's 24.5 is slower than B's own 24.0, which is the session's best.
    assert_eq!(cells[1][0], cell(24.5, SectorMark::Plain));
    assert_eq!(cells[1][1], cell(29.0, SectorMark::Best));
}

#[test]
fn test_a_sector_with_no_best_behind_it_is_not_shown() {
    // A first out-lap: a current time, but nothing the game counted yet.
    let mut p = driver("A", false, 0.0, [-1.0, -1.0, -1.0], false);
    p.cur_s1 = 12.0;
    let cells = cells_of(vec![p]);
    assert_eq!(cells[0], [SectorCell::default(); 3]);
}

#[test]
fn test_the_frame_carries_one_row_of_sectors_per_participant() {
    let (app, root) = test_app("sectors", CareerMode::Unset);
    let mut d = live([0.0; 4]);
    d.participants.push(timed([25.0, -1.0, -1.0]));
    let frame = app.frame_of(d);
    assert_eq!(frame.sectors.len(), frame.data.participants.len());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_ride_record_keeps_each_corners_extremes_on_track_only() {
    let (app, root) = test_app("ride", CareerMode::Unset);
    assert_eq!(app.frame_of(live([0.0; 4])).ride_seen, None, "zero is unset, not a reading");
    app.frame_of(live([5.0, 5.5, 0.0, 7.0]));
    let f = app.frame_of(live([4.0, 6.0, 0.0, 7.5]));
    assert!(f.on_track);
    assert_eq!(
        f.ride_seen,
        Some(RideSeen { min: [4.0, 5.5, 0.0, 7.0], max: [5.0, 6.0, 0.0, 7.5] })
    );
    // In the pit lane: held, not folded in.
    let mut pitting = live([1.0; 4]);
    pitting.participants[0].in_pits = true;
    let f = app.frame_of(pitting);
    assert!(!f.on_track);
    assert_eq!(f.ride_seen.unwrap().min[0], 4.0);
    // Returned to the garage through the menu: pit_mode alone says so.
    let mut garage = live([1.0; 4]);
    garage.pit_mode = 4;
    assert_eq!(app.frame_of(garage).ride_seen.unwrap().min[0], 4.0);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_ride_record_starts_over_for_a_new_run_a_reset_or_a_lost_game() {
    let (app, root) = test_app("ride_run", CareerMode::Unset);
    app.frame_of(live([4.0; 4]));
    let mut other_car = live([6.0; 4]);
    other_car.car_name = "GT3".into();
    assert_eq!(app.frame_of(other_car).ride_seen.unwrap().min, [6.0; 4], "a new car is a new run");

    app.reset_ride_record();
    assert_eq!(app.frame_of(live([0.0; 4])).ride_seen, None);

    app.frame_of(live([4.0; 4]));
    assert_eq!(app.frame_of(crate::game::shared_memory::disconnected()).ride_seen, None);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_can_record_is_the_record_routes_own_test() {
    let (app, root) = test_app("can_record", CareerMode::Unset);
    assert!(app.frame_of(live([0.0; 4])).can_record);
    let mut menu = live([0.0; 4]);
    menu.session_state = 0;
    assert!(!app.frame_of(menu).can_record);
    let mut replay = live([0.0; 4]);
    replay.game_state = 6;
    assert!(!app.frame_of(replay).can_record, "a replay is not the session");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_championships_and_sessions_come_ready_to_list() {
    let (app, root) = test_app("listing", CareerMode::Multiplayer);
    for name in ["b league", "A league"] {
        app.create_championship(season(name)).unwrap();
    }
    let names: Vec<String> = app.championships().into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["A league", "b league"]);
    std::fs::remove_dir_all(&root).ok();
}

// ── The HTML export ───────────────────────────────────────────────────────────

#[test]
fn test_the_export_carries_standings_rounds_and_the_lap_chart() {
    use crate::career::data_store::{LapChartEntry, RecordedSession, SessionResult};
    let (app, root) = test_app("export", CareerMode::Multiplayer);
    let champ = app.create_championship(season("Club <Cup> & Co")).unwrap();
    app.add_round(&champ.id).unwrap();
    let result = |name: &str, pos: u32| SessionResult {
        name: name.into(),
        car_name: "F3".into(),
        car_class: String::new(),
        race_position: pos,
        laps_completed: 2,
        fastest_lap: 90.0 + pos as f32,
        last_lap: 0.0,
        dnf: false,
        is_player: false,
    };
    app.store.write().unwrap().sessions.push(RecordedSession {
        id: "s1".into(),
        recorded_at: 1_709_210_096,
        track: "Spa".into(),
        track_variation: "GP".into(),
        car_name: "F3".into(),
        car_class: String::new(),
        session_type: crate::career::data_store::SESSION_RACE,
        results: vec![result("Bob", 2), result("Alice", 1)],
        // Inline: this test career's chart file does not exist, so the reader falls back to it.
        lap_chart: vec![
            LapChartEntry { lap: 1, driver: "Bob".into(), position: 1 },
            LapChartEntry { lap: 1, driver: "Alice".into(), position: 2 },
            LapChartEntry { lap: 2, driver: "Alice".into(), position: 1 },
        ],
    });
    app.add_session_to_round(&champ.id, 0, "s1").unwrap();

    let html = app.career_export_html();
    assert!(html.starts_with("<!DOCTYPE html>"));
    // Names are escaped, never pasted in as markup.
    assert!(html.contains("Club &lt;Cup&gt; &amp; Co"), "{html}");
    assert!(!html.contains("<Cup>"));
    // The round names its track and winner, and the standings lead with her.
    assert!(html.contains(
        "<span class=\"round-no\">R1</span><span class=\"round-track\">Spa \
         <span class=\"session-track-var\">(GP)</span></span><span class=\"round-meta\">&#127942; Alice</span>"
    ), "{html}");
    // The contents line links to the season it names.
    assert!(html.contains("<a href=\"#season-0\">Club &lt;Cup&gt; &amp; Co</a>"), "{html}");
    assert!(html.contains("id=\"season-0\""));
    assert!(html.contains("<td class=\"pos\">1</td><td>Alice"));
    // The lap chart is filled in, not an empty box: Alice leads lap 2.
    assert!(html.contains("Lap Chart"));
    assert!(html.contains("<td class=\"lap-p1\">1</td></tr>"), "{html}");
    assert!(app.career_export_file_name().starts_with("ams2_career_"));
    std::fs::remove_dir_all(&root).ok();
}

// ── The session picker and the offer sentences ────────────────────────────────

#[test]
fn test_the_picker_offers_only_sessions_no_round_holds() {
    use crate::career::data_store::RecordedSession;
    let (app, root) = test_app("picker", CareerMode::Multiplayer);
    let champ = app.create_championship(season("League")).unwrap();
    app.add_round(&champ.id).unwrap();
    for id in ["a", "b", "c"] {
        app.store.write().unwrap().sessions.push(RecordedSession {
            id: id.into(),
            recorded_at: 1,
            track: "Spa".into(),
            track_variation: String::new(),
            car_name: String::new(),
            car_class: String::new(),
            session_type: crate::career::data_store::SESSION_RACE,
            results: vec![],
            lap_chart: vec![],
        });
    }
    app.add_session_to_round(&champ.id, 0, "b").unwrap();
    let picker = app.available_sessions(&champ.id).unwrap();
    let ids: Vec<&str> = picker.sessions.iter().map(|s| s.session.id.as_str()).collect();
    assert_eq!(ids, ["a", "c"]);
    // Nothing to enforce without a roster and a team, so nothing is hidden.
    assert_eq!(picker.hidden, 0);
    assert_eq!(app.unassigned_sessions().len(), 2);
    assert!(matches!(app.available_sessions("nope"), Err(AppError::NotFound(_))));
    std::fs::remove_dir_all(&root).ok();
}

fn offer(kind: crate::career::contracts::OfferKind, required: f32) -> crate::career::contracts::Offer {
    crate::career::contracts::Offer {
        team: "Osella".into(),
        kind,
        renewal: false,
        salary: 50_000,
        objective: Some(12),
        rank: 8,
        buy_in: 0,
        required,
        expected_position: 17.6,
    }
}

#[test]
fn test_the_offer_sentence_names_the_rule_that_applied() {
    use super::signing::offer_why;
    use crate::career::contracts::{OfferKind, Standing};
    let none = Standing::default();

    let clear = offer_why(&offer(OfferKind::Paid, 40.0), 52.0, 21, &none, 0);
    assert!(clear.why.starts_with("9th-fastest of 21 teams · its car should finish around P18"), "{}", clear.why);
    assert!(clear.why.contains("wants 40 and you have 52 — clear of their bar"));
    assert!(clear.affordable);

    // A team asking more than the driver has, still offering: the sentence must say why.
    let reach = offer_why(&offer(OfferKind::Paid, 57.0), 50.0, 21, &none, 0);
    assert!(reach.why.contains("short of their bar but within reach"), "{}", reach.why);

    // A back-marker charging a driver who clears its bar, and a price the career cannot pay.
    let mut bought = offer(OfferKind::Pay, 49.0);
    bought.buy_in = 80_000;
    bought.objective = None;
    let note = offer_why(&bought, 50.0, 21, &none, 10_000);
    assert!(note.why.contains("you clear their bar of 49, but not by enough"), "{}", note.why);
    assert!(note.why.contains("too far back for a finishing target"));
    assert!(note.why.ends_with("more than the career is worth"));
    assert!(!note.affordable);

    let mut renewal = offer(OfferKind::Paid, 90.0);
    renewal.renewal = true;
    let delivered = Standing { delivered: Some(true), ..Standing::default() };
    let note = offer_why(&renewal, 50.0, 21, &delivered, 0);
    assert!(note.why.contains("your own team: they re-sign you whatever the rating says, and pay more"));
}

#[test]
fn test_the_offers_summary_says_when_the_last_seat_was_another_series() {
    use super::signing::offers_summary;
    use crate::career::contracts::Standing;
    let held = Standing {
        incumbent: Some("Brabham".into()),
        class: "F-Classic_Gen1".into(),
        delivered: Some(true),
        tenure: 1,
        mood: None,
    };
    assert_eq!(
        offers_summary(51.6, 1_500_000, &held, "F-Classic_Gen1", None, None),
        "Rating 52/100 · Balance 1,500,000 · Last seat: Brabham (target met)"
    );
    assert_eq!(
        offers_summary(51.6, 0, &held, "F-Retro_Gen1", None, None),
        "Rating 52/100 · Balance 0 · Last seat: Brabham (F-Classic_Gen1 — different series, no renewal)"
    );
}

#[test]
fn test_a_config_saved_unchanged_through_the_gui_patch_comes_back_the_same() {
    let (app, root) = test_app("config_patch", CareerMode::Unset);
    let mut cfg = app.config_view().cfg;
    cfg.starting_rating = 42.0;
    cfg.custom_ai_dir = Some("   ".into()); // A blank box is "not set", not a folder named spaces.
    let saved = app
        .patch_config(ConfigPatch::from_config(&cfg, Default::default()))
        .unwrap()
        .config;
    assert_eq!(saved.starting_rating, 42.0);
    assert_eq!(saved.custom_ai_dir, None);
    // Saved again untouched, nothing moves — the patch says exactly what the config held.
    let again = app
        .patch_config(ConfigPatch::from_config(&saved, Default::default()))
        .unwrap()
        .config;
    assert_eq!(
        serde_json::to_value(&saved).unwrap(),
        serde_json::to_value(&again).unwrap()
    );
    std::fs::remove_dir_all(&root).ok();
}

/// A config on disk holding an AI key, as the user may enter it by hand.
fn config_with_ai_key(app: &App, key: &str) {
    let mut cfg = app.config();
    cfg.ai.api_key = Some(key.into());
    cfg.ai.story_model = Some("vendor/model".into());
    crate::config::save(&app.config_path, &cfg).unwrap();
}

#[test]
fn test_the_config_view_says_a_key_is_set_without_carrying_it() {
    let (app, root) = test_app("ai_view", CareerMode::Unset);
    assert!(!app.config_view().ai_key_set);

    config_with_ai_key(&app, "sk-or-view-secret");
    let view = app.config_view();
    assert!(view.ai_key_set);
    assert_eq!(view.cfg.ai.story_model.as_deref(), Some("vendor/model"));
    let json = serde_json::to_string(&view).unwrap();
    assert!(!json.contains("sk-or-view-secret"), "the key reached the view: {json}");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_saving_the_config_tab_keeps_the_ai_key_and_does_not_echo_it() {
    // The form never holds the key, so a save from it must carry the stored one through rather
    // than clear it — and its answer must not carry it either.
    let (app, root) = test_app("ai_patch", CareerMode::Unset);
    config_with_ai_key(&app, "sk-or-patch-secret");
    let form = ConfigPatch::from_config(&app.config_view().cfg, Default::default());
    let patched = app.patch_config(form).unwrap();
    assert!(!serde_json::to_string(&patched).unwrap().contains("sk-or-patch-secret"));
    assert_eq!(app.config().ai.api_key(), Some("sk-or-patch-secret"));
    assert_eq!(app.config().ai.story_model.as_deref(), Some("vendor/model"));
    std::fs::remove_dir_all(&root).ok();
}

fn key_patch(key: &str) -> AiPatch {
    AiPatch {
        api_key: Some(key.into()),
        ..Default::default()
    }
}

#[test]
fn test_the_ai_key_is_set_kept_by_a_blank_box_and_removed_only_on_request() {
    let (app, root) = test_app("ai_key", CareerMode::Unset);
    assert!(!app.ai_view().key_set);

    let view = app.patch_ai(key_patch("  sk-or-new  ")).unwrap();
    assert!(view.key_set);
    assert!(!serde_json::to_string(&view).unwrap().contains("sk-or-new"));
    assert_eq!(app.config().ai.api_key(), Some("sk-or-new"));

    // The box starts empty every time the page shows it: blank is "not changing it".
    app.patch_ai(key_patch("   ")).unwrap();
    app.patch_ai(AiPatch {
        engineer_model: Some("vendor/model".into()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(app.config().ai.api_key(), Some("sk-or-new"));

    let view = app
        .patch_ai(AiPatch {
            clear_key: true,
            ..Default::default()
        })
        .unwrap();
    assert!(!view.key_set);
    assert_eq!(app.config().ai.api_key, None);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_new_key_and_removing_the_key_at_once_is_refused_and_stores_nothing() {
    let (app, root) = test_app("ai_both", CareerMode::Unset);
    app.patch_ai(key_patch("sk-or-old")).unwrap();
    let refused = app.patch_ai(AiPatch {
        api_key: Some("sk-or-other".into()),
        clear_key: true,
        engineer_model: Some("vendor/model".into()),
        ..Default::default()
    });
    assert!(matches!(refused, Err(AppError::BadRequest(_))));
    assert_eq!(app.config().ai.api_key(), Some("sk-or-old"));
    assert_eq!(app.config().ai.engineer_model, None);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_neither_use_can_be_switched_on_unable_to_answer() {
    let (app, root) = test_app("ai_enable", CareerMode::Unset);
    let engineer_on = |model: Option<&str>| AiPatch {
        engineer_enabled: Some(true),
        engineer_model: model.map(Into::into),
        ..Default::default()
    };
    let story_on = |model: Option<&str>| AiPatch {
        story_enabled: Some(true),
        story_model: model.map(Into::into),
        ..Default::default()
    };
    // No model.
    assert!(matches!(app.patch_ai(engineer_on(None)), Err(AppError::BadRequest(_))));
    assert!(matches!(app.patch_ai(story_on(None)), Err(AppError::BadRequest(_))));
    // OpenRouter, the default, with no key.
    assert!(matches!(app.patch_ai(engineer_on(Some("vendor/fast"))), Err(AppError::BadRequest(_))));
    assert!(matches!(app.patch_ai(story_on(Some("vendor/writer"))), Err(AppError::BadRequest(_))));
    let cfg = app.config().ai;
    assert!(!cfg.engineer_enabled && !cfg.story_enabled, "a refused change stores nothing");

    // A local server needs no key.
    let local = app
        .patch_ai(AiPatch {
            endpoint: Some("http://localhost:11434/v1".into()),
            ..engineer_on(Some("llama3.1:8b"))
        })
        .unwrap();
    assert!(local.engineer_enabled && !local.story_enabled);

    // And OpenRouter is fine once it has one; the two uses keep their own models.
    let hosted = app
        .patch_ai(AiPatch {
            endpoint: Some(String::new()),
            api_key: Some("sk-or-key".into()),
            ..story_on(Some("vendor/writer"))
        })
        .unwrap();
    assert_eq!(hosted.endpoint, crate::config::DEFAULT_AI_ENDPOINT);
    assert!(hosted.engineer_enabled && hosted.story_enabled);
    assert_eq!(hosted.engineer_model.as_deref(), Some("llama3.1:8b"));
    assert_eq!(hosted.story_model.as_deref(), Some("vendor/writer"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_ai_endpoint_models_and_voice_are_tidied_or_refused() {
    let (app, root) = test_app("ai_fields", CareerMode::Unset);
    let view = app
        .patch_ai(AiPatch {
            endpoint: Some(" http://localhost:1234/v1/ ".into()),
            engineer_model: Some(" local-model ".into()),
            engineer_voice: Some("Microsoft Sonia".into()),
            story_model: Some(" writer ".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(view.endpoint, "http://localhost:1234/v1");
    assert_eq!(view.engineer_model.as_deref(), Some("local-model"));
    assert_eq!(view.engineer_voice.as_deref(), Some("Microsoft Sonia"));
    assert_eq!(view.story_model.as_deref(), Some("writer"));

    // Blank clears a model and goes back to the default voice.
    let view = app
        .patch_ai(AiPatch {
            engineer_model: Some("  ".into()),
            engineer_voice: Some(String::new()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(view.engineer_model, None);
    assert_eq!(view.engineer_voice, None);
    assert_eq!(view.story_model.as_deref(), Some("writer"), "left out, left alone");
    assert_eq!(view.endpoint, "http://localhost:1234/v1", "left out, left alone");

    assert!(matches!(
        app.patch_ai(AiPatch {
            endpoint: Some("localhost:1234/v1".into()),
            ..Default::default()
        }),
        Err(AppError::BadRequest(_))
    ));
    assert_eq!(app.config().ai.endpoint, "http://localhost:1234/v1");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_model_dropdowns_list_named_models_sorted_by_what_they_show() {
    let (app, root) = test_app("ai_models", CareerMode::Unset);
    let (url, seen) = crate::llm::tests::stand_in(
        "200 OK",
        r#"{"data":[{"id":"zeta/small","name":"Alpha: Small"},{"id":"beta/plain"},
                    {"id":"gamma/same","name":"gamma/same"}]}"#,
    );
    let listed = app.ai_models(Some(&format!("{url}/"))).unwrap();
    seen.join().unwrap();
    assert_eq!(listed.endpoint, url, "asked as it would be stored");
    assert_eq!(listed.error, None);
    assert_eq!(listed.note, format!("3 models offered by {url}."));
    let labels: Vec<&str> = listed.models.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(labels, ["Alpha: Small — zeta/small", "beta/plain", "gamma/same"]);
    assert_eq!(listed.models[0].id, "zeta/small");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_model_dropdowns_show_the_price_and_the_engineers_what_a_race_would_cost() {
    // A race is costed at 50 calls of 1,500 tokens in and 40 out.
    let (app, root) = test_app("ai_prices", CareerMode::Unset);
    let (url, seen) = crate::llm::tests::stand_in(
        "200 OK",
        r#"{"data":[
          {"id":"a/flat","pricing":{"prompt":"0.00000015","completion":"0.0000006"}},
          {"id":"b/free","pricing":{"prompt":"0","completion":"0"}},
          {"id":"c/peak","pricing":{"prompt":"0.00000015","completion":"0.0000006","overrides":[
             {"utc_days":"monday","utc_start":100,"utc_end":400,"prompt":"0.0000003","completion":"0.0000012"}]}},
          {"id":"d/long","pricing":{"prompt":"0.000008","completion":"0.00004","overrides":[
             {"min_prompt_tokens":272000,"prompt":"0.000016","completion":"0.00006"}]}},
          {"id":"e/cheap","pricing":{"prompt":"0.0000001","completion":"0.00000005"}},
          {"id":"f/local"}
        ]}"#,
    );
    let listed = app.ai_models(Some(&url)).unwrap();
    seen.join().unwrap();
    let story: Vec<&str> = listed.models.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(
        story,
        [
            "a/flat · $0.15 / $0.60 per M tokens",
            "b/free · free",
            "c/peak · $0.15 / $0.60 per M tokens",
            "d/long · $8.00 / $40.00 per M tokens",
            // $0.10 and $0.05 a million, read as such rather than "$0.100" / "$0.050".
            "e/cheap · $0.10 / $0.05 per M tokens",
            "f/local",
        ]
    );
    let engineer: Vec<&str> = listed.models.iter().map(|m| m.engineer_label.as_str()).collect();
    assert_eq!(
        engineer,
        [
            // 50 × (1500 × 0.15 + 40 × 0.60) per million = $0.01245.
            "a/flat · $0.15 / $0.60 per M tokens, ≈ $0.004 per race",
            "b/free · free",
            // Twice that at the peak hours: a range.
            "c/peak · $0.15 / $0.60 per M tokens, ≈ $0.004–$0.008 per race",
            // The surcharge from 272,000 tokens on never applies to a 1,500-token prompt.
            "d/long · $8.00 / $40.00 per M tokens, ≈ $0.22 per race",
            "e/cheap · $0.10 / $0.05 per M tokens, ≈ $0.002 per race",
            "f/local",
        ]
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_stored_key_goes_only_to_the_stored_endpoint() {
    let (app, root) = test_app("ai_models_key", CareerMode::Unset);
    let (stored, seen) = crate::llm::tests::stand_in("200 OK", r#"{"data":[]}"#);
    app.patch_ai(AiPatch {
        endpoint: Some(stored.clone()),
        api_key: Some("sk-or-only-here".into()),
        ..Default::default()
    })
    .unwrap();

    // The stored endpoint, asked for by default.
    app.ai_models(None).unwrap();
    assert!(seen.join().unwrap().contains("Bearer sk-or-only-here"));

    // A different address typed in the box is asked without it.
    let (typed, seen) = crate::llm::tests::stand_in("200 OK", r#"{"data":[]}"#);
    let listed = app.ai_models(Some(&typed)).unwrap();
    let request = seen.join().unwrap();
    assert!(!request.to_ascii_lowercase().contains("authorization"), "{request}");
    assert_eq!(listed.note, format!("{typed} offers no models."));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_an_endpoint_that_cannot_list_is_a_note_not_a_failure() {
    let (app, root) = test_app("ai_models_fail", CareerMode::Unset);
    let (url, seen) = crate::llm::tests::stand_in("500 Internal Server Error", "{}");
    let listed = app.ai_models(Some(&url)).unwrap();
    seen.join().unwrap();
    assert!(listed.models.is_empty());
    assert!(listed.error.as_deref().unwrap().contains("500"));
    assert_eq!(listed.note, listed.error.clone().unwrap());

    assert!(matches!(
        app.ai_models(Some("localhost:11434/v1")),
        Err(AppError::BadRequest(_))
    ));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_spotter_change_keeps_the_ai_key() {
    let (app, root) = test_app("ai_spotter", CareerMode::Unset);
    config_with_ai_key(&app, "sk-or-spotter-secret");
    app.patch_spotter(SpotterPatch {
        enabled: Some(true),
        ..Default::default()
    });
    assert_eq!(app.config().ai.api_key(), Some("sk-or-spotter-secret"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_live_frame_says_the_career_is_not_saved_until_a_save_succeeds() {
    // The recorder fails with nobody asking, usually just as AMS2 disconnects, so the frame
    // carries the reason whatever the game is doing — and saving by hand is what clears it.
    let (app, root) = test_app("unsaved", CareerMode::Unset);
    let career = app.active_path();
    std::fs::write(&career, "{ damaged").unwrap();
    app.adopt_rating().expect_err("the damaged file must not be written over");
    let frame = app.frame_of(crate::game::shared_memory::disconnected());
    assert!(
        frame.save_error.as_deref().is_some_and(|e| e.contains("refusing to overwrite")),
        "{:?}",
        frame.save_error
    );

    app.save_career().expect_err("still damaged, still refused");
    std::fs::remove_file(&career).unwrap();
    app.save_career().expect("nothing is in the way any more");
    assert_eq!(app.frame_of(crate::game::shared_memory::disconnected()).save_error, None);
    let saved = crate::career::data_store::try_load_data(&career).unwrap();
    assert!(saved.rating_params.is_some(), "the change made while unsaved reached the file");
    std::fs::remove_dir_all(&root).ok();
}

// ── A session recorded while the active career changes ────────────────────────

/// A folder save at `<root>/<name>/career.json` holding one championship called `season`.
fn career_on_disk(root: &Path, name: &str, season: &str) -> PathBuf {
    let file = root.join(name).join("career.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let json = format!(
        r#"{{"sessions":[],"championships":[{{"id":"{season}","name":"{season}","points_system":[25],"rounds":[]}}]}}"#
    );
    std::fs::write(&file, json).unwrap();
    file
}

fn season_names(data: &CareerData) -> Vec<String> {
    data.championships.iter().map(|c| c.name.clone()).collect()
}

/// The recorder filing a session with a lap chart, on a thread of its own.
fn capture_on_a_thread(app: &App) -> std::thread::JoinHandle<Result<(), String>> {
    let app = app.clone();
    std::thread::spawn(move || {
        let chart = vec![crate::career::data_store::LapChartEntry {
            lap: 1,
            driver: "Me".into(),
            position: 1,
        }];
        crate::game::recorder::capture(&app.store, &app.data_path, &live([0.0; 4]), chart, None)
    })
}

#[test]
fn test_a_session_filed_while_switching_careers_lands_whole_in_one_of_them() {
    // Both orders are legitimate: filed into A before the switch, or into B after it. What must
    // never happen is a mix — B written into A's file, or the session in one career with its
    // chart beside the other. The test holds the save lock while both start, so they are
    // waiting on it together when it is let go.
    let (app, root) = test_app("switch_race", CareerMode::Unset);
    let a = career_on_disk(&root, "career", "A");
    assert_eq!(a, app.active_path());
    *app.store.write().unwrap() = crate::career::data_store::try_load_data(&a).unwrap();
    let b = career_on_disk(&root, "b", "B");

    let held = crate::career::data_store::saving();
    let recorder = capture_on_a_thread(&app);
    let switch = {
        let app = app.clone();
        std::thread::spawn(move || app.activate_save("b").map(|_| ()))
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(held);
    recorder.join().unwrap().expect("the session is saved");
    switch.join().unwrap().expect("the switch goes through");

    let in_a = crate::career::data_store::try_load_data(&a).unwrap();
    let in_b = crate::career::data_store::try_load_data(&b).unwrap();
    assert_eq!(season_names(&in_a), ["A"], "A's file holds A");
    assert_eq!(season_names(&in_b), ["B"], "B's file holds B");
    let (holder, folder) = match (in_a.sessions.len(), in_b.sessions.len()) {
        (1, 0) => (&in_a, a.parent().unwrap()),
        (0, 1) => (&in_b, b.parent().unwrap()),
        counts => panic!("the session must be in exactly one career: {counts:?}"),
    };
    let chart = folder.join("laps").join(format!("{}.json", holder.sessions[0].id));
    assert!(chart.exists(), "the chart sits beside the career holding the session");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_session_filed_while_the_active_career_is_renamed_follows_it() {
    // A capture that read the old path and wrote after the move would recreate the old folder —
    // writing a lap chart creates its own — and save a second copy of the career there.
    let (app, root) = test_app("rename_race", CareerMode::Unset);
    let a = career_on_disk(&root, "career", "A");
    *app.store.write().unwrap() = crate::career::data_store::try_load_data(&a).unwrap();

    let held = crate::career::data_store::saving();
    let recorder = capture_on_a_thread(&app);
    let rename = {
        let app = app.clone();
        std::thread::spawn(move || app.rename_save("career", "renamed").map(|_| ()))
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(held);
    recorder.join().unwrap().expect("the session is saved");
    rename.join().unwrap().expect("the rename goes through");

    assert!(!root.join("career").exists(), "the old folder is not brought back");
    let renamed = root.join("renamed").join("career.json");
    assert_eq!(app.active_path(), renamed);
    let saved = crate::career::data_store::try_load_data(&renamed).unwrap();
    assert_eq!(season_names(&saved), ["A"]);
    assert_eq!(saved.sessions.len(), 1, "the session followed the career");
    let chart = root
        .join("renamed")
        .join("laps")
        .join(format!("{}.json", saved.sessions[0].id));
    assert!(chart.exists(), "and so did its chart");
    std::fs::remove_dir_all(&root).ok();
}

// ── The season's story ───────────────────────────────────────────────────────────────────────

/// Williams and Osella, two cars each. The file spells "Allan Berg"; telemetry says "Allen".
const STORY_ROSTER: &str = r##"<custom_ai_drivers>
    <driver livery_name="1986 Williams #5 - N. Mansell"><name>Nigel Mansell</name><race_skill>0.98</race_skill></driver>
    <driver livery_name="1986 Williams #6 - N. Piquet"><name>Nelson Piquet</name><race_skill>0.98</race_skill></driver>
    <driver livery_name="1986 Osella #21 - P. Ghinzani"><name>Piercarlo Ghinzani</name><race_skill>0.55</race_skill></driver>
    <driver livery_name="1986 Osella #22 - A. Berg"><name>Allan Berg</name><race_skill>0.54</race_skill></driver>
    <driver livery_name="1986 Zakspeed #14 - J. Palmer"><name>Jonathan Palmer</name><race_skill>0.60</race_skill></driver>
</custom_ai_drivers>"##;

/// An app whose config points at a Custom AI folder holding [`STORY_ROSTER`], with one season on
/// it driven for `team`: a qualifying and a race against the Osellas.
fn story_app(tag: &str, mode: CareerMode, team: Option<&str>) -> (App, PathBuf) {
    use crate::career::data_store::{RecordedSession, Round, SessionResult};
    let (app, root) = test_app(tag, mode);
    let ai_dir = root.join("CustomAIDrivers");
    std::fs::create_dir_all(&ai_dir).unwrap();
    std::fs::write(ai_dir.join("F-Classic_Gen1.xml"), STORY_ROSTER).unwrap();
    std::fs::write(
        &app.config_path,
        format!(
            "{{\"custom_ai_dir\":{}}}",
            serde_json::to_string(&ai_dir.display().to_string()).unwrap()
        ),
    )
    .unwrap();
    let result = |name: &str, pos: u32, is_player: bool| SessionResult {
        name: name.into(),
        car_name: String::new(),
        car_class: "F-Classic_Gen1".into(),
        race_position: pos,
        laps_completed: 10,
        fastest_lap: 90.0,
        last_lap: 90.0,
        dnf: false,
        is_player,
    };
    let session = |id: &str, session_type: u32, results: Vec<SessionResult>| RecordedSession {
        id: id.into(),
        recorded_at: 1,
        track: "Monza".into(),
        track_variation: String::new(),
        car_name: String::new(),
        car_class: "F-Classic_Gen1".into(),
        session_type,
        results,
        lap_chart: vec![],
    };
    {
        let mut data = app.store.write().unwrap();
        data.sessions = vec![
            session("q1", 3, vec![result("Allen Berg", 1, false), result("Nightrat", 2, true)]),
            session(
                "r1",
                5,
                vec![
                    result("Nightrat", 1, true),
                    result("Allen Berg", 2, false),
                    result("Piercarlo Ghinzani", 3, false),
                ],
            ),
        ];
        data.championships.push(Championship {
            id: "c1".into(),
            name: "1986".into(),
            status: ChampionshipStatus::Active,
            points_system: vec![9, 6, 4],
            manufacturer_scoring: false,
            rounds: vec![Round {
                session_ids: vec!["q1".into(), "r1".into()],
            }],
            session_ids: vec![],
            custom_ai_file: (mode != CareerMode::Multiplayer).then(|| "F-Classic_Gen1.xml".into()),
            player_team: team.map(String::from),
            player_seat: Some(crate::career::data_store::SeatLock {
                seat: format!("{} car", team.unwrap_or_default()),
                replaces: if team == Some("Zakspeed") { "Jonathan Palmer" } else { "Piercarlo Ghinzani" }.into(),
            }),
            planned_rounds: Some(10),
            team_lineage: Vec::new(),
            prefab: None,
        });
    }
    (app, root)
}

#[test]
fn test_the_story_measures_the_player_against_the_teams_other_car() {
    let (app, root) = story_app("story_h2h", CareerMode::Singleplayer, Some("Osella"));
    let t = app.season_story("c1").unwrap().teammates;

    assert_eq!(t.reason, None);
    assert_eq!(t.team.as_deref(), Some("Osella"));
    // Ghinzani's car is the player's, so Berg is the only teammate — found despite the spelling.
    assert_eq!(t.head_to_head.len(), 1, "{t:?}");
    let h = &t.head_to_head[0];
    assert_eq!(h.teammate, "Allan Berg");
    assert_eq!((h.qualifying.player, h.qualifying.teammate), (0, 1));
    assert_eq!((h.race.player, h.race.teammate), (1, 0));
    assert_eq!((h.points.player, h.points.teammate), (9, 6));
    assert_eq!(
        t.summary.as_deref(),
        Some("Against Allan Berg: races 1–0, qualifying 0–1")
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_story_says_why_there_is_no_teammate() {
    let cases = [
        ("story_mp", CareerMode::Multiplayer, None, "multiplayer"),
        ("story_noteam", CareerMode::Singleplayer, None, "No team yet"),
        ("story_onecar", CareerMode::Singleplayer, Some("Zakspeed"), "Zakspeed runs no other car"),
    ];
    for (tag, mode, team, expected) in cases {
        let (app, root) = story_app(tag, mode, team);
        let t = app.season_story("c1").unwrap().teammates;
        assert!(t.head_to_head.is_empty(), "{tag}: {t:?}");
        assert!(t.summary.is_none(), "{tag}");
        let reason = t.reason.unwrap_or_default();
        assert!(reason.contains(expected), "{tag}: {reason}");
        std::fs::remove_dir_all(&root).ok();
    }
}

#[test]
fn test_the_story_of_an_unknown_season_is_not_found() {
    let (app, root) = test_app("story_404", CareerMode::Singleplayer);
    assert!(matches!(app.season_story("nope"), Err(AppError::NotFound(_))));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_story_carries_the_news_newest_round_first() {
    let (app, root) = story_app("story_news", CareerMode::Singleplayer, Some("Osella"));
    let news = app.season_story("c1").unwrap().news;
    assert_eq!(news.reason, None);
    assert_eq!(news.rounds.len(), 1);
    assert_eq!(news.rounds[0].track, "Monza");
    let keys: Vec<&str> = news.rounds[0].headlines.iter().map(|h| h.key).collect();
    assert!(keys.contains(&"win.maiden"), "{keys:?}");
    assert!(news.rounds[0].headlines.iter().all(|h| !h.text.is_empty()));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_news_works_in_multiplayer_where_there_is_no_teammate() {
    let (app, root) = story_app("story_news_mp", CareerMode::Multiplayer, None);
    let story = app.season_story("c1").unwrap();
    assert!(story.teammates.reason.is_some());
    assert!(!story.news.rounds.is_empty());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_an_earlier_season_makes_a_win_no_longer_a_maiden() {
    use crate::career::data_store::{RecordedSession, Round, SessionResult};
    let (app, root) = story_app("story_history", CareerMode::Singleplayer, Some("Osella"));
    {
        let mut data = app.store.write().unwrap();
        // A season won before this one was recorded.
        data.sessions.push(RecordedSession {
            id: "old".into(),
            recorded_at: 0,
            track: "Imola".into(),
            track_variation: String::new(),
            car_name: String::new(),
            car_class: String::new(),
            session_type: 5,
            results: vec![SessionResult {
                name: "Nightrat".into(),
                car_name: String::new(),
                car_class: String::new(),
                race_position: 1,
                laps_completed: 10,
                fastest_lap: 90.0,
                last_lap: 90.0,
                dnf: false,
                is_player: true,
            }],
            lap_chart: vec![],
        });
        let mut old = data.championships[0].clone();
        old.id = "c0".into();
        old.rounds = vec![Round { session_ids: vec!["old".into()] }];
        data.championships.push(old);
    }
    let news = app.season_story("c1").unwrap().news;
    let keys: Vec<&str> = news.rounds[0].headlines.iter().map(|h| h.key).collect();
    assert!(keys.contains(&"win") && !keys.contains(&"win.maiden"), "{keys:?}");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_taking_a_session_out_of_a_season_takes_its_news_too() {
    let (app, root) = story_app("story_news_removed", CareerMode::Singleplayer, Some("Osella"));
    app.store.write().unwrap().championships[0].rounds[0].session_ids.clear();
    let news = app.season_story("c1").unwrap().news;
    assert!(news.rounds.is_empty());
    assert!(news.reason.is_some());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_title_line_says_where_the_player_stands_on_the_calendar() {
    let (app, root) = story_app("story_title", CareerMode::Singleplayer, Some("Osella"));
    let title = app.season_story("c1").unwrap().title;
    assert_eq!(title.reason, None);
    // The player won the only race: 9 against Berg's 6.
    assert_eq!(title.summary.as_deref(), Some("1 of 10 races run — leading by 3 points"));
    assert!(title.clinch.is_none(), "nine races left");
    assert!(title.objective.is_none(), "no contract");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_title_reads_the_objective_off_the_contract() {
    let (app, root) = story_app("story_objective", CareerMode::Singleplayer, Some("Osella"));
    app.store.write().unwrap().contracts.push(
        serde_json::from_value(serde_json::json!({
            "champ_id": "c1", "team": "Osella", "salary": 50000, "objective": 1
        }))
        .unwrap(),
    );
    let title = app.season_story("c1").unwrap().title;
    assert_eq!(
        title.objective.as_deref(),
        Some("The team wants 1st or better. You are 1st: on target.")
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_no_calendar_no_title_fight_and_it_says_why() {
    let (app, root) = story_app("story_nocal", CareerMode::Multiplayer, None);
    app.store.write().unwrap().championships[0].planned_rounds = None;
    let title = app.season_story("c1").unwrap().title;
    assert!(title.fight.is_none() && title.summary.is_none());
    assert!(title.reason.unwrap().contains("Set Races"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_season_past_its_calendar_is_told_to_finish_unless_it_is_final() {
    let (app, root) = story_app("story_past_plan", CareerMode::Singleplayer, Some("Osella"));
    app.store.write().unwrap().championships[0].planned_rounds = Some(1);
    assert!(app.season_story("c1").unwrap().title.past_plan.is_some());
    app.store.write().unwrap().championships[0].status = ChampionshipStatus::Final;
    assert!(app.season_story("c1").unwrap().title.past_plan.is_none());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_rival_needs_two_races_and_then_comes_with_a_sentence() {
    let (app, root) = story_app("story_rival", CareerMode::Singleplayer, Some("Osella"));
    let rival = app.season_story("c1").unwrap().rival;
    assert!(rival.rival.is_none());
    assert!(rival.reason.is_some());

    {
        let mut data = app.store.write().unwrap();
        let mut again = data.sessions[1].clone();
        again.id = "r2".into();
        again.recorded_at = 2;
        data.sessions.push(again);
        data.championships[0]
            .rounds
            .push(crate::career::data_store::Round { session_ids: vec!["r2".into()] });
    }
    let rival = app.season_story("c1").unwrap().rival;
    // Berg is the player's teammate and never the rival, so it is Ghinzani's car — the
    // seat the player took — whose driver still raced in this fixture.
    let r = rival.rival.expect("two races in");
    assert_eq!(r.name, "Piercarlo Ghinzani");
    assert_eq!(r.since_round, 2);
    assert_eq!(rival.points_ahead, 18 - 8);
    assert_eq!(
        rival.summary.as_deref(),
        Some("Your rival since round 2. This season you have finished ahead of them twice, they ahead of you 0 times; you are 10 points ahead in the championship.")
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_targets_judge_each_raced_round_and_set_the_next() {
    let (app, root) = story_app("story_targets", CareerMode::Singleplayer, Some("Osella"));
    let t = app.season_story("c1").unwrap().targets;
    assert_eq!(t.reason, None);
    assert_eq!(t.judged.len(), 1);
    assert_eq!(t.judged[0].round, 1);
    assert_eq!(t.judged[0].track, "Monza");
    assert!(t.record.as_deref().unwrap().starts_with("Targets met: "), "{t:?}");
    assert!(t.next.as_deref().unwrap().starts_with("The team's target for round 2: "), "{t:?}");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_targets_say_why_there_are_none() {
    let (app, root) = story_app("story_targets_mp", CareerMode::Multiplayer, None);
    assert!(app.season_story("c1").unwrap().targets.reason.unwrap().contains("multiplayer"));
    std::fs::remove_dir_all(&root).ok();
    let (app, root) = story_app("story_targets_noteam", CareerMode::Singleplayer, None);
    assert!(app.season_story("c1").unwrap().targets.reason.unwrap().contains("No team yet"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_mood_says_where_the_team_stands_and_why_it_moved() {
    let (app, root) = story_app("story_mood", CareerMode::Singleplayer, Some("Osella"));
    let m = app.season_story("c1").unwrap().mood;
    assert_eq!(m.reason, None);
    // The player won, ahead of the teammate Berg: the mood can only have gone up.
    assert!(m.mood.unwrap() > 60, "{m:?}");
    assert_eq!(m.trend.len(), 1);
    let why = m.why.unwrap();
    assert!(why.starts_with("Up ") && why.contains("finished ahead of your teammate"), "{why}");
    assert!(m.says.unwrap().contains("Osella"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_mood_says_why_there_is_none() {
    let (app, root) = story_app("story_mood_mp", CareerMode::Multiplayer, None);
    assert!(app.season_story("c1").unwrap().mood.reason.unwrap().contains("multiplayer"));
    std::fs::remove_dir_all(&root).ok();
}

// ── Team lineage ─────────────────────────────────────────────────────────────────────────────

/// A singleplayer career that finished 1983 for Spirit-Honda (the season keeps its own copy of the
/// shipped 1983 roster) and has just created 1984 on the shipped 1984 roster, now in the game's
/// folder — the real hand-over the lineage exists for.
fn lineage_app(tag: &str) -> (App, PathBuf) {
    let (app, root) = test_app(tag, CareerMode::Singleplayer);
    let shipped = |season: &str| {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("custom_ai_files_with_perf_scalars")
                .join(season)
                .join("F-Retro_Gen3.xml"),
        )
        .unwrap()
    };
    let ai_dir = root.join("CustomAIDrivers");
    std::fs::create_dir_all(&ai_dir).unwrap();
    std::fs::write(ai_dir.join("F-Retro_Gen3.xml"), shipped("F1_1984")).unwrap();
    let rosters = app.active_path().parent().unwrap().join("rosters");
    std::fs::create_dir_all(&rosters).unwrap();
    std::fs::write(rosters.join("c83.xml"), shipped("F1_1983")).unwrap();
    std::fs::write(
        &app.config_path,
        format!("{{\"custom_ai_dir\":{}}}", serde_json::to_string(&ai_dir.display().to_string()).unwrap()),
    )
    .unwrap();
    let season = |id: &str, name: &str, status: ChampionshipStatus, team: Option<&str>| Championship {
        id: id.into(),
        name: name.into(),
        status,
        points_system: vec![9, 6, 4, 3, 2, 1],
        manufacturer_scoring: false,
        rounds: vec![],
        session_ids: vec![],
        custom_ai_file: Some("F-Retro_Gen3.xml".into()),
        player_team: team.map(String::from),
        player_seat: None,
        planned_rounds: Some(15),
        team_lineage: Vec::new(),
        prefab: None,
    };
    {
        let mut data = app.store.write().unwrap();
        data.championships.push(season("c83", "1983", ChampionshipStatus::Final, Some("Spirit-Honda")));
        data.championships.push(season("c84", "1984", ChampionshipStatus::Active, None));
        data.contracts.push(
            serde_json::from_value(serde_json::json!({
                "champ_id": "c83", "team": "Spirit-Honda", "salary": 50000
            }))
            .unwrap(),
        );
    }
    (app, root)
}

#[test]
fn test_lineage_proposes_spirit_hart_for_spirit_honda_and_leaves_lotus_open() {
    let (app, root) = lineage_app("lineage_view");
    let v = app.lineage("c84").unwrap();
    assert_eq!(v.reason, None);
    assert_eq!(v.previous.as_ref().map(|p| p.name.as_str()), Some("1983"));
    assert_eq!(v.your_team.as_deref(), Some("Spirit-Honda"));
    assert!(!v.locked);
    let link = |from: &str| v.links.iter().find(|l| l.from == from).unwrap();
    assert_eq!(link("Spirit-Honda").to.as_deref(), Some("Spirit-Hart"));
    assert_eq!(link("Spirit-Honda").source, crate::career::lineage::Source::Proposed);
    assert_eq!(link("Lotus-Ford").source, crate::career::lineage::Source::Unmatched);
    assert!(v.teams.contains(&"Spirit-Hart".to_string()));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_linked_team_renews_and_an_unlinked_one_does_not() {
    let (app, root) = lineage_app("lineage_renew");
    let offers = app.offers("c84").unwrap();
    let spirit = offers.offers.iter().find(|o| o.team == "Spirit-Hart").expect("Spirit-Hart makes an offer");
    assert!(spirit.renewal, "the team that continues Spirit-Honda renews the seat");
    assert!(offers.summary.contains("Last seat: Spirit-Honda, now Spirit-Hart"), "{}", offers.summary);

    app.set_lineage(
        "c84",
        LineagePatch { links: vec![crate::career::lineage::Link { from: "Spirit-Honda".into(), to: None }] },
    )
    .unwrap();
    let offers = app.offers("c84").unwrap();
    assert!(offers.offers.iter().all(|o| !o.renewal), "nobody continues the seat now");
    assert!(offers.summary.contains("no team on this grid continues"), "{}", offers.summary);
    // The choice reached the file.
    let saved = crate::career::data_store::try_load_data(&app.active_path()).unwrap();
    assert_eq!(saved.championships[1].team_lineage.len(), 1);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_lineage_refuses_teams_that_are_not_there_and_changes_after_signing() {
    let (app, root) = lineage_app("lineage_refuse");
    let link = |from: &str, to: Option<&str>| crate::career::lineage::Link { from: from.into(), to: to.map(String::from) };
    assert!(matches!(
        app.set_lineage("c84", LineagePatch { links: vec![link("Spirit-Honda", Some("Minardi"))] }),
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        app.set_lineage("c84", LineagePatch { links: vec![link("Brawn", Some("Spirit-Hart"))] }),
        Err(AppError::BadRequest(_))
    ));
    app.store.write().unwrap().contracts.push(
        serde_json::from_value(serde_json::json!({ "champ_id": "c84", "team": "Spirit-Hart", "salary": 1 })).unwrap(),
    );
    assert!(app.lineage("c84").unwrap().locked);
    assert!(matches!(
        app.set_lineage("c84", LineagePatch { links: vec![link("Spirit-Honda", None)] }),
        Err(AppError::Conflict(_))
    ));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_lineage_needs_a_finished_season_in_the_same_series() {
    let (app, root) = lineage_app("lineage_none");
    app.store.write().unwrap().championships[0].status = ChampionshipStatus::Active;
    assert!(app.lineage("c84").unwrap().reason.is_some());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_how_the_team_ended_last_season_reaches_the_renewal() {
    use crate::career::data_store::{RecordedSession, Round, SessionResult};
    let (app, root) = lineage_app("lineage_mood");
    {
        // Four races in 1983, the player winning each in the slowest car: the team ends delighted.
        let mut data = app.store.write().unwrap();
        let mut rounds = Vec::new();
        for i in 0..4u64 {
            let mut results = vec![SessionResult {
                name: "Nightrat".into(),
                car_name: String::new(),
                car_class: String::new(),
                race_position: 1,
                laps_completed: 10,
                fastest_lap: 90.0,
                last_lap: 90.0,
                dnf: false,
                is_player: true,
            }];
            let me = results[0].clone();
            results.extend((2..=24).map(|p| SessionResult {
                name: format!("Driver {p}"),
                race_position: p,
                is_player: false,
                ..me.clone()
            }));
            let id = format!("s{i}");
            data.sessions.push(RecordedSession {
                id: id.clone(),
                recorded_at: i + 1,
                track: "Monza".into(),
                track_variation: String::new(),
                car_name: String::new(),
                car_class: String::new(),
                session_type: 5,
                results,
                lap_chart: vec![],
            });
            rounds.push(Round { session_ids: vec![id] });
        }
        data.championships[0].rounds = rounds;
    }
    let offers = app.offers("c84").unwrap();
    assert!(offers.summary.contains("the team ended it delighted with you"), "{}", offers.summary);
    let why = &offers.notes["Spirit-Hart"].why;
    assert!(why.contains("delighted"), "{why}");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_interest_starts_two_thirds_of_the_way_through_and_leaves_out_your_team() {
    let (app, root) = story_app("story_interest", CareerMode::Singleplayer, Some("Osella"));
    // One race of ten: two thirds is seven races.
    let i = app.season_story("c1").unwrap().interest;
    assert!(i.teams.is_empty());
    assert!(i.reason.unwrap().contains("6 more races"));

    app.store.write().unwrap().championships[0].planned_rounds = Some(2);
    assert!(app.season_story("c1").unwrap().interest.reason.unwrap().contains("1 more race."));

    app.store.write().unwrap().championships[0].planned_rounds = Some(1);
    let i = app.season_story("c1").unwrap().interest;
    assert!(i.note.unwrap().contains("this season's grid"));
    assert!(i.teams.iter().all(|t| t.team != "Osella"), "{:?}", i.teams);
    assert!(!i.teams.is_empty() || i.reason.is_some());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_interest_is_a_singleplayer_market() {
    let (app, root) = story_app("story_interest_mp", CareerMode::Multiplayer, None);
    assert!(app.season_story("c1").unwrap().interest.reason.unwrap().contains("singleplayer"));
    std::fs::remove_dir_all(&root).ok();
}

// ── Season review and career biography ───────────────────────────────────────────────────────

#[test]
fn test_a_finished_season_gets_a_review_and_an_open_one_says_when() {
    let (app, root) = story_app("story_review", CareerMode::Singleplayer, Some("Osella"));
    let open = app.season_story("c1").unwrap().review;
    assert!(open.lines.is_empty() && open.reason.is_some());

    app.store.write().unwrap().championships[0].status = ChampionshipStatus::Final;
    let r = app.season_story("c1").unwrap().review;
    assert_eq!(r.reason, None);
    // The player won the only race, so they are the champion.
    assert_eq!(r.lines[0], "You won the championship with 9 points!");
    assert!(r.lines.iter().any(|l| l.starts_with("Best weekend: 1st at Monza")), "{:?}", r.lines);
    assert!(!r.headlines.is_empty());
    std::fs::remove_dir_all(&root).ok();
}

fn paddock_cards(story: &crate::service::SeasonStory) -> Vec<(&'static str, Vec<&'static str>)> {
    story.views.iter().map(|v| (v.key, v.cards.clone())).collect()
}

#[test]
fn test_the_paddock_groups_its_cards_into_season_team_and_career() {
    let (app, root) = story_app("story_views", CareerMode::Singleplayer, Some("Osella"));
    let story = app.season_story("c1").unwrap();
    assert_eq!(story.opens, "season");
    assert_eq!(
        paddock_cards(&story),
        vec![
            ("season", vec!["title", "targets", "rival", "teammates"]),
            ("team", vec!["mood", "interest"]),
            ("career", vec!["career"]),
        ]
    );
    // Between seasons the Paddock opens on the finished season's review.
    app.store.write().unwrap().championships[0].status = ChampionshipStatus::Final;
    let story = app.season_story("c1").unwrap();
    assert_eq!(story.opens, "career");
    assert_eq!(story.views.iter().find(|v| v.key == "career").unwrap().cards, vec!["review", "career"]);
    assert_eq!(story.views.iter().find(|v| v.key == "team").unwrap().cards, vec!["mood"]);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_multiplayer_paddock_has_no_team_view_and_no_team_cards() {
    let (app, root) = story_app("story_views_mp", CareerMode::Multiplayer, None);
    let story = app.season_story("c1").unwrap();
    assert_eq!(
        paddock_cards(&story),
        vec![("season", vec!["title", "rival"]), ("career", vec!["career"])]
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_career_is_told_season_by_season_with_its_firsts() {
    let (app, root) = story_app("story_career", CareerMode::Singleplayer, Some("Osella"));
    let c = app.career_story();
    assert_eq!(c.seasons.len(), 1);
    assert_eq!(c.seasons[0].line, "Osella · 1st of 3 · 9 points · 1 win");
    assert!(c.milestones.iter().any(|m| m.starts_with("First win: Monza, round 1 of 1986")), "{:?}", c.milestones);
    assert_eq!(c.latest_finished, None);

    app.store.write().unwrap().championships[0].status = ChampionshipStatus::Final;
    let c = app.career_story();
    assert_eq!(c.seasons[0].line, "Osella · Champion · 9 points · 1 win");
    assert_eq!(c.latest_finished.as_deref(), Some("c1"));
    assert!(c.milestones.iter().any(|m| m == "First title: 1986."));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_export_carries_the_career_and_the_review_of_a_finished_season() {
    let (app, root) = story_app("story_export", CareerMode::Singleplayer, Some("Osella"));
    app.store.write().unwrap().championships[0].status = ChampionshipStatus::Final;
    let html = app.career_export_html();
    assert!(html.contains("<h2>Career</h2>"));
    assert!(html.contains("Osella · Champion"));
    assert!(html.contains("<h3>Season review</h3>"));
    assert!(html.contains("You won the championship with 9 points!"));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_live_player_is_the_careers_driver_not_the_car_the_camera_is_on() {
    use crate::career::data_store::{RecordedSession, SessionResult};
    use crate::service::live::live_player_index;
    let result = |name: &str, is_player: bool| SessionResult {
        name: name.into(),
        car_name: String::new(),
        car_class: "F-Retro_Gen3".into(),
        race_position: 1,
        laps_completed: 10,
        fastest_lap: 90.0,
        last_lap: 90.0,
        dnf: false,
        is_player,
    };
    let session = |results: Vec<SessionResult>| RecordedSession {
        id: "s".into(),
        recorded_at: 1,
        track: "Jacarepagua".into(),
        track_variation: String::new(),
        car_name: String::new(),
        car_class: "F-Retro_Gen3".into(),
        session_type: 5,
        results,
        lap_chart: vec![],
    };
    // One earlier session misflagged by the camera; the career's driver is still Nightrat.
    let sessions = vec![
        session(vec![result("Nightrat", true), result("Niki Lauda", false)]),
        session(vec![result("Nightrat", true), result("Niki Lauda", false)]),
        session(vec![result("Nightrat", false), result("Niki Lauda", true)]),
    ];
    let grid = ["Alain Prost", "Niki Lauda", "Nightrat"];

    // The 1984 bug: AMS2's camera sits on Lauda (index 1) while the session loads.
    assert_eq!(live_player_index(&sessions, &grid, Some(1)), Some(2));
    // Nothing recorded yet, or the name not on this grid: the viewed car is all there is.
    assert_eq!(live_player_index(&[], &grid, Some(1)), Some(1));
    assert_eq!(live_player_index(&sessions, &["Alain Prost", "Niki Lauda"], Some(0)), Some(0));
    assert_eq!(live_player_index(&[], &grid, None), None);
}
#[test]
fn test_a_finished_season_is_read_only() {
    let (app, root) = test_app("final_ro", CareerMode::Singleplayer);
    let champ = app
        .create_championship(NewChampionship {
            custom_ai_file: Some("F-Classic_Gen1.xml".into()),
            planned_rounds: Some(8),
            ..season("1983")
        })
        .unwrap();
    app.add_round(&champ.id).unwrap();
    let finish = ChampionshipPatch {
        status: Some(ChampionshipStatus::Final),
        ..Default::default()
    };
    app.patch_championship(&champ.id, finish.clone()).unwrap();

    let refused = |r: AppResult<Championship>| match r {
        Err(AppError::Conflict(msg)) => assert!(msg.contains("is finished"), "{msg}"),
        other => panic!("expected a finished-season refusal, got {other:?}"),
    };
    refused(app.patch_championship(
        &champ.id,
        ChampionshipPatch { name: Some("1983 again".into()), ..Default::default() },
    ));
    refused(app.patch_championship(
        &champ.id,
        ChampionshipPatch { planned_rounds: Some(16), ..Default::default() },
    ));
    refused(app.add_round(&champ.id));
    refused(app.remove_round(&champ.id, 0));
    refused(app.add_session_to_round(&champ.id, 0, "s1"));
    refused(app.remove_session_from_round(&champ.id, 0, "s1"));
    assert!(matches!(app.delete_championship(&champ.id), Err(AppError::Conflict(_))));
    assert!(matches!(
        app.sign(&champ.id, &SignRequest { team: "Lotus".into(), seat: None }),
        Err(AppError::Conflict(_))
    ));
    // Restating its status is not a change.
    assert!(app.patch_championship(&champ.id, finish).is_ok());
    // Nothing reached the season.
    let kept = app.data().championships[0].clone();
    assert_eq!((kept.name.as_str(), kept.rounds.len(), kept.planned_rounds), ("1983", 1, Some(8)));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_finished_multiplayer_season_reopens_to_be_edited() {
    let (app, root) = test_app("final_mp", CareerMode::Multiplayer);
    let champ = app.create_championship(season("League")).unwrap();
    let status = |s| ChampionshipPatch { status: Some(s), ..Default::default() };
    app.patch_championship(&champ.id, status(ChampionshipStatus::Final)).unwrap();
    match app.add_round(&champ.id) {
        Err(AppError::Conflict(msg)) => assert!(msg.contains("back to Progress"), "{msg}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    app.patch_championship(&champ.id, status(ChampionshipStatus::Progress)).unwrap();
    assert!(app.add_round(&champ.id).is_ok());
    std::fs::remove_dir_all(&root).ok();
}
#[test]
fn test_deleting_an_unraced_season_tears_up_its_contract() {
    // The bug a real save hit: a signed, unraced season deleted, and its contract left behind as
    // a season still "Racing" — the Finances tab took it for the current one.
    let (app, root) = lineage_app("delete_unraced");
    app.store.write().unwrap().contracts.push(
        serde_json::from_value(serde_json::json!({
            "champ_id": "c84", "team": "ATS-BMW", "salary": 34696, "bought_for": 30135
        }))
        .unwrap(),
    );
    let before = app.finances().finances.balance;
    app.delete_championship("c84").unwrap();
    let data = app.data();
    assert!(data.contracts.iter().all(|c| c.champ_id != "c84"), "the deal went with the season");
    assert_eq!(app.finances().finances.balance, before + 30135, "sponsorship paid back");
    let saved = crate::career::data_store::try_load_data(&app.active_path()).unwrap();
    assert_eq!(saved.contracts.len(), 1, "only 1983's contract reached the file");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_deleting_a_started_season_keeps_its_contract_as_a_deleted_row() {
    use crate::career::data_store::Round;
    let (app, root) = lineage_app("delete_started");
    {
        let mut data = app.store.write().unwrap();
        data.championships[1].rounds.push(Round { session_ids: vec!["s1".into()] });
        data.contracts.push(
            serde_json::from_value(serde_json::json!({
                "champ_id": "c84", "team": "ATS-BMW", "salary": 34696, "bought_for": 30135
            }))
            .unwrap(),
        );
    }
    app.delete_championship("c84").unwrap();
    let f = app.finances().finances;
    let row = f.seasons.iter().find(|s| s.champ_id == "c84").expect("the money spent keeps a row");
    assert!(row.deleted && !row.complete);
    assert_eq!(row.bought_for, 30135);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_race_brief_carries_the_active_seasons_target_teammate_and_title_fight() {
    let (app, root) = story_app("brief", CareerMode::Singleplayer, Some("Osella"));
    let b = app.race_brief().expect("an Active season");
    // The roster's spelling: the spotter matches it to the telemetry's "Allen Berg" itself.
    assert_eq!(b.teammates, vec!["Allan Berg".to_string()]);
    // Round 2's target, as the Paddock words it after "The team's target for round 2: ".
    let next = app.season_story("c1").unwrap().targets.next.unwrap();
    let target = b.target.clone().expect("a target for round 2");
    assert!(next.ends_with(&format!("{target}.")), "{next} / {target}");
    assert_eq!(b.beat_teammates, target.starts_with("finish ahead of"));
    // One race run: too soon for a rival.
    assert_eq!(b.rival, None);
    // The player won the only race of ten: 9 against Berg's 6 and Ghinzani's 4.
    let t = b.title.expect("still a title fight");
    assert_eq!(t.player_points, 9);
    assert_eq!(
        t.rivals,
        vec![("Allen Berg".to_string(), 6), ("Piercarlo Ghinzani".to_string(), 4)]
    );
    assert_eq!(t.races_left_after, 8);
    assert_eq!(t.points_system, vec![9, 6, 4]);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_no_race_brief_without_an_active_season() {
    let (app, root) = story_app("brief_none", CareerMode::Singleplayer, Some("Osella"));
    app.store.write().unwrap().championships[0].status = ChampionshipStatus::Progress;
    assert_eq!(app.race_brief(), None);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_multiplayer_race_brief_has_no_team_but_keeps_the_title_fight() {
    let (app, root) = story_app("brief_mp", CareerMode::Multiplayer, None);
    let b = app.race_brief().expect("an Active season");
    assert!(b.teammates.is_empty() && b.target.is_none() && !b.beat_teammates);
    assert!(b.title.is_some());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_race_brief_has_no_title_fight_once_the_player_is_out_of_it() {
    let (app, root) = story_app("brief_out", CareerMode::Singleplayer, Some("Osella"));
    // One race planned and run: nothing left to race for.
    app.store.write().unwrap().championships[0].planned_rounds = Some(1);
    assert_eq!(app.race_brief().unwrap().title, None);
    std::fs::remove_dir_all(&root).ok();
}

// ── Prepared F1 seasons ─────────────────────────────────────────────────────────────────────

/// A singleplayer app whose config points at an empty Custom AI Drivers folder.
fn prefab_app(tag: &str, mode: CareerMode) -> (App, PathBuf, PathBuf) {
    let (app, root) = test_app(tag, mode);
    let ai_dir = root.join("install").join("UserData").join("CustomAIDrivers");
    std::fs::create_dir_all(&ai_dir).unwrap();
    std::fs::write(
        &app.config_path,
        format!("{{\"custom_ai_dir\":{}}}", serde_json::to_string(&ai_dir.display().to_string()).unwrap()),
    )
    .unwrap();
    (app, root, ai_dir)
}

#[test]
fn test_a_prepared_season_is_installed_and_raced_on() {
    let (app, root, ai_dir) = prefab_app("prefab_sp", CareerMode::Singleplayer);
    let champ = app
        .create_championship(NewChampionship {
            prefab: Some("F1_1985".into()),
            ..season("F1 1985")
        })
        .unwrap();
    let p = crate::roster::prefab::find("F1_1985").unwrap();
    assert_eq!(champ.custom_ai_file.as_deref(), Some("F-Classic_Gen1.xml"));
    // The real calendar when none was given.
    assert_eq!(champ.planned_rounds, Some(16));
    assert_eq!(std::fs::read(ai_dir.join("F-Classic_Gen1.xml")).unwrap(), p.roster);
    // The roster says which season it holds; the class keeps its car year, and the config is
    // left alone.
    assert!(app.config().class_years().is_empty());
    let perf = app.driver_performance();
    let class = perf.classes.iter().find(|c| c.class == "F-Classic_Gen1").unwrap();
    assert_eq!((class.year, class.season), (Some(1986), Some(1985)));
    assert_eq!(class.years_label.as_deref(), Some("1986 cars \u{b7} 1985 season"));
    let files = app.custom_ai_files();
    let file = files.iter().find(|f| f.file == "F-Classic_Gen1.xml").unwrap();
    assert_eq!(file.label, "F-Classic_Gen1.xml \u{2014} 1985 season");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_prepared_season_is_singleplayer_only_and_installs_nothing_when_refused() {
    let (app, root, ai_dir) = prefab_app("prefab_mp", CareerMode::Multiplayer);
    let req = NewChampionship {
        prefab: Some("F1_1985".into()),
        planned_rounds: Some(16),
        ..season("F1 1985")
    };
    assert!(matches!(app.create_championship(req), Err(AppError::Conflict(_))));
    assert!(!ai_dir.join("F-Classic_Gen1.xml").exists());
    std::fs::remove_dir_all(&root).ok();

    // A season still running refuses the next one before the game's file is touched.
    let (app, root, ai_dir) = prefab_app("prefab_busy", CareerMode::Singleplayer);
    std::fs::write(ai_dir.join("F-Retro_Gen3.xml"), "<custom_ai_drivers/>").unwrap();
    app.create_championship(NewChampionship {
        custom_ai_file: Some("F-Retro_Gen3.xml".into()),
        planned_rounds: Some(15),
        ..season("1983")
    })
    .unwrap();
    assert!(matches!(
        app.create_championship(NewChampionship {
            prefab: Some("F1_1985".into()),
            ..season("F1 1985")
        }),
        Err(AppError::Conflict(_))
    ));
    assert!(!ai_dir.join("F-Classic_Gen1.xml").exists());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_prepared_season_must_be_one_that_ships_and_match_its_file() {
    let (app, root, _) = prefab_app("prefab_bad", CareerMode::Singleplayer);
    let unknown = NewChampionship { prefab: Some("F1_2099".into()), ..season("x") };
    assert!(matches!(app.create_championship(unknown), Err(AppError::BadRequest(_))));
    let other_file = NewChampionship {
        prefab: Some("F1_1985".into()),
        custom_ai_file: Some("F-Retro_Gen3.xml".into()),
        ..season("x")
    };
    assert!(matches!(app.create_championship(other_file), Err(AppError::BadRequest(_))));
    std::fs::remove_dir_all(&root).ok();

    // No Custom AI Drivers folder configured: nowhere to install it.
    let (app, root) = test_app("prefab_nodir", CareerMode::Singleplayer);
    let req = NewChampionship { prefab: Some("F1_1985".into()), ..season("x") };
    assert!(matches!(app.create_championship(req), Err(AppError::BadRequest(_))));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_prepared_seasons_are_listed_oldest_first_with_what_they_replace() {
    let (app, root, _) = prefab_app("prefab_list", CareerMode::Singleplayer);
    let list = app.prefab_rosters();
    assert_eq!(list.len(), crate::roster::prefab::PREFABS.len());
    let p85 = list.iter().find(|p| p.id == "F1_1985").unwrap();
    assert_eq!((p85.title.as_str(), p85.rounds, p85.cars), ("F1 1985", 16, 26));
    assert!(p85.note.contains("F-Classic_Gen1.xml"), "{}", p85.note);
    // No livery mod in this install: the note says the grid needs one.
    assert!(p85.note.contains("livery mod"), "{}", p85.note);
    std::fs::remove_dir_all(&root).ok();
}


#[test]
fn test_the_live_tab_says_when_a_prepared_seasons_liveries_no_longer_match() {
    let (app, root, ai_dir) = prefab_app("prefab_liveries", CareerMode::Singleplayer);
    let p = crate::roster::prefab::find("F1_1985").unwrap();
    let m = &p.manifests[0];
    let dir = crate::roster::liveries::overrides_dir(&ai_dir).unwrap().join(m.model);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{}.xml", m.model)), m.original).unwrap();
    let champ = app
        .create_championship(NewChampionship { prefab: Some("F1_1985".into()), ..season("RAM") })
        .unwrap();
    // The season remembers what it was created on, and starts out matching it.
    assert_eq!(champ.prefab.as_deref(), Some("F1_1985"));
    assert_eq!(app.live_teams().liveries, None);

    let (gone, _) = m.files[0];
    std::fs::remove_file(dir.join(gone)).unwrap();
    let banner = app.live_teams().liveries.expect("a missing texture is said");
    assert_eq!(banner.champ_id, champ.id);
    assert!(banner.restorable);
    assert!(banner.text.contains("prepared F1 1985 season"), "{}", banner.text);
    assert!(banner.text.contains(&format!("Overrides/{}/{gone} is missing", m.model)), "{}", banner.text);
    app.restore_prefab_liveries(&champ.id).unwrap();
    assert_eq!(app.live_teams().liveries, None);

    // A manifest the app will not write over: said, with nothing to press.
    std::fs::write(dir.join(format!("{}.xml", m.model)), "<USER_OVERRIDES/>").unwrap();
    let banner = app.live_teams().liveries.unwrap();
    assert!(!banner.restorable);
    assert!(!banner.text.contains("Put the season's files back"), "{}", banner.text);
    assert!(matches!(app.restore_prefab_liveries(&champ.id), Err(AppError::Conflict(_))));
    assert!(matches!(app.restore_prefab_liveries("nope"), Err(AppError::NotFound(_))));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_season_on_a_roster_of_ones_own_has_no_liveries_to_restore() {
    let (app, root, ai_dir) = prefab_app("own_liveries", CareerMode::Singleplayer);
    std::fs::write(ai_dir.join("Mine.xml"), "<custom_ai_drivers/>").unwrap();
    let champ = app
        .create_championship(NewChampionship {
            custom_ai_file: Some("Mine.xml".into()),
            planned_rounds: Some(3),
            ..season("Mine")
        })
        .unwrap();
    assert_eq!(champ.prefab, None);
    assert_eq!(app.live_teams().liveries, None);
    assert!(matches!(app.restore_prefab_liveries(&champ.id), Err(AppError::Conflict(_))));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_season_from_before_prefabs_were_recorded_is_known_by_its_unedited_roster() {
    let (app, root, ai_dir) = prefab_app("prefab_older", CareerMode::Singleplayer);
    let p = crate::roster::prefab::find("F1_1985").unwrap();
    let m = &p.manifests[0];
    let dir = crate::roster::liveries::overrides_dir(&ai_dir).unwrap().join(m.model);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{}.xml", m.model)), m.original).unwrap();
    p.install(&ai_dir).unwrap();
    // Created on the file by hand, as every season before `prefab` was recorded.
    let champ = app
        .create_championship(NewChampionship {
            custom_ai_file: Some("F-Classic_Gen1.xml".into()),
            planned_rounds: Some(16),
            ..season("1985")
        })
        .unwrap();
    assert_eq!(champ.prefab, None);
    assert_eq!(app.live_teams().liveries, None);

    let (gone, _) = m.files[0];
    std::fs::remove_file(dir.join(gone)).unwrap();
    assert!(app.live_teams().liveries.is_some_and(|b| b.restorable));
    app.restore_prefab_liveries(&champ.id).unwrap();
    assert_eq!(app.live_teams().liveries, None);

    // Tuned since: no longer the shipped roster, so nothing says it is that season.
    std::fs::remove_file(dir.join(gone)).unwrap();
    let mut tuned = p.roster.to_vec();
    tuned.extend_from_slice(b"<!-- tuned -->");
    std::fs::write(ai_dir.join("F-Classic_Gen1.xml"), tuned).unwrap();
    assert_eq!(app.live_teams().liveries, None);
    std::fs::remove_dir_all(&root).ok();
}

// ── The Server tab ───────────────────────────────────────────────────────────────────────────

fn server_folder(root: &std::path::Path) -> PathBuf {
    root.join(crate::game::server_setups::FOLDER)
}

/// A folder holding a file named like the server's exe — enough for every check that does not
/// run it.
fn fake_install(root: &std::path::Path) -> String {
    let dir = root.join("Automobilista 2 - Dedicated Server");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(crate::game::server_setups::EXE), b"").unwrap();
    dir.display().to_string()
}

fn machine_patch() -> ServerMachinePatch {
    ServerMachinePatch {
        install_dir: None,
        bind_ip: String::new(),
        steam_port: 8766,
        host_port: 27015,
        query_port: 27016,
        http_api_port: 9000,
    }
}

fn new_setup(name: &str) -> NewServerSetup {
    NewServerSetup { name: name.into(), setup: None }
}

#[test]
fn test_the_server_tab_shows_for_a_multiplayer_career_only_and_reading_it_writes_nothing() {
    let (mp, mp_root) = test_app("srv_mp", CareerMode::Multiplayer);
    let v = mp.server_view();
    assert!(v.status.show_tab);
    assert_eq!(v.status.state, "stopped");
    assert_eq!(v.status.sentence, "Not running.");
    assert!(v.setups.is_empty());
    assert_eq!(v.selected, None);
    assert_eq!(v.setup, crate::game::server_setups::ServerSetup::default());
    assert!(v.install_problem.is_some());
    assert_eq!(v.options, None);
    assert_eq!(v.lists_note, crate::game::server_setups::NO_LISTS);
    assert_eq!(v.folder, server_folder(&mp_root).display().to_string());
    assert!(!server_folder(&mp_root).exists(), "reading the tab must not create its folder");
    std::fs::remove_dir_all(&mp_root).ok();

    for mode in [CareerMode::Singleplayer, CareerMode::Unset] {
        let (app, root) = test_app("srv_sp", mode);
        assert!(!app.server_status(0).show_tab, "{mode:?}");
        std::fs::remove_dir_all(&root).ok();
    }
}

#[test]
fn test_setups_are_created_loaded_renamed_and_deleted_by_name() {
    let (app, root) = test_app("srv_setups", CareerMode::Multiplayer);
    let v = app.create_server_setup(new_setup("Sunday GT3")).unwrap();
    assert_eq!(v.selected.as_deref(), Some("Sunday GT3"), "a new setup is loaded");

    let night = crate::game::server_setups::ServerSetup {
        server_name: "Night league".into(),
        ..Default::default()
    };
    let v = app
        .create_server_setup(NewServerSetup { name: "night".into(), setup: Some(night.clone()) })
        .unwrap();
    assert_eq!(v.selected.as_deref(), Some("night"));
    assert_eq!(v.setup, night);
    let names: Vec<&str> = v.setups.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["night", "Sunday GT3"]);
    assert!(v.setups.iter().find(|s| s.name == "night").unwrap().selected);

    // Names are the file's name: one in another case is the same setup.
    assert!(matches!(app.create_server_setup(new_setup("SUNDAY gt3")), Err(AppError::Conflict(_))));
    assert!(matches!(app.create_server_setup(new_setup("a/b")), Err(AppError::BadRequest(_))));
    assert!(matches!(app.select_server_setup("Monday"), Err(AppError::NotFound(_))));

    let v = app.select_server_setup("sunday gt3").unwrap();
    assert_eq!(v.selected.as_deref(), Some("Sunday GT3"));
    assert_eq!(v.setup.server_name, "AMS2 Career server");

    // Renaming the loaded setup keeps it loaded; a clash is refused, a change of case is not.
    assert!(matches!(
        app.rename_server_setup("Sunday GT3", "Night"),
        Err(AppError::Conflict(_))
    ));
    let v = app.rename_server_setup("Sunday GT3", "sunday gt3").unwrap();
    assert_eq!(v.selected.as_deref(), Some("sunday gt3"));
    let v = app.rename_server_setup("sunday gt3", "Sunday GT4").unwrap();
    assert_eq!(v.selected.as_deref(), Some("Sunday GT4"));

    // Deleting the loaded setup loads the one left; deleting that leaves none loaded.
    let v = app.delete_server_setup("Sunday GT4").unwrap();
    assert_eq!(v.selected.as_deref(), Some("night"));
    let v = app.delete_server_setup("night").unwrap();
    assert_eq!(v.selected, None);
    assert!(v.setups.is_empty());
    assert!(matches!(app.delete_server_setup("night"), Err(AppError::NotFound(_))));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_setup_is_checked_before_it_is_saved() {
    let (app, root) = test_app("srv_save", CareerMode::Multiplayer);
    app.create_server_setup(new_setup("Race")).unwrap();
    let mut s = crate::game::server_setups::ServerSetup {
        max_players: 0,
        ..Default::default()
    };
    assert!(matches!(app.save_server_setup("Race", s.clone()), Err(AppError::BadRequest(_))));
    s.max_players = 12;
    s.password = "say \"hi\"".into();
    assert!(matches!(app.save_server_setup("Race", s.clone()), Err(AppError::BadRequest(_))));
    s.password = "hunter2".into();
    let v = app.save_server_setup("race", s.clone()).unwrap();
    assert_eq!(v.setup, s);
    assert!(matches!(app.save_server_setup("Other", s), Err(AppError::NotFound(_))));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_this_computers_settings_are_checked_and_tidied() {
    let (app, root) = test_app("srv_machine", CareerMode::Multiplayer);
    let mut p = machine_patch();
    p.host_port = 8766;
    assert!(matches!(app.set_server_machine(p), Err(AppError::BadRequest(_))));
    let mut p = machine_patch();
    p.http_api_port = app.config().port;
    assert!(matches!(app.set_server_machine(p), Err(AppError::BadRequest(_))));
    let mut p = machine_patch();
    p.install_dir = Some(root.join("nowhere").display().to_string());
    assert!(matches!(app.set_server_machine(p), Err(AppError::BadRequest(_))));

    let install = fake_install(&root);
    let mut p = machine_patch();
    p.install_dir = Some(format!("\"{install}\\{}\"", crate::game::server_setups::EXE));
    p.bind_ip = " 127.0.0.1 ".into();
    let v = app.set_server_machine(p).unwrap();
    assert_eq!(v.machine.install_dir.as_deref(), Some(install.as_str()));
    assert_eq!(v.machine.bind_ip, "127.0.0.1");
    assert_eq!(v.install_problem, None);
    assert_eq!(v.detected_install, None, "nothing to suggest once the setting works");

    // Saving this computer's settings never unloads the setup.
    app.create_server_setup(new_setup("Race")).unwrap();
    let v = app.set_server_machine(machine_patch()).unwrap();
    assert_eq!(v.selected.as_deref(), Some("Race"));
    assert!(v.install_problem.is_some());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_an_unreadable_server_json_is_shown_and_never_written_over() {
    let (app, root) = test_app("srv_broken", CareerMode::Multiplayer);
    let folder = server_folder(&root);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("server.json");
    std::fs::write(&path, "{ broken").unwrap();
    let v = app.server_view();
    assert!(v.machine_error.as_deref().is_some_and(|e| e.contains("server.json")));
    assert!(matches!(app.set_server_machine(machine_patch()), Err(AppError::Conflict(_))));
    assert!(matches!(app.create_server_setup(new_setup("Race")), Err(AppError::Conflict(_))));
    assert!(matches!(app.start_server(), Err(AppError::Conflict(_))));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
    // The refused create left no setup behind either.
    assert!(app.server_view().setups.is_empty());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_start_says_what_is_missing_and_runs_nothing() {
    let (app, root) = test_app("srv_start", CareerMode::Multiplayer);
    let refusal = |app: &App| match app.start_server() {
        Err(AppError::Conflict(e)) => e,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert!(refusal(&app).contains("installed"));

    let mut p = machine_patch();
    p.install_dir = Some(fake_install(&root));
    app.set_server_machine(p).unwrap();
    assert!(refusal(&app).contains("Save a setup first"));

    // A setup that decides the session cannot be written without the server's lists.
    let s = crate::game::server_setups::ServerSetup {
        server_controls_setup: true,
        ..Default::default()
    };
    app.create_server_setup(NewServerSetup { name: "Race".into(), setup: Some(s) }).unwrap();
    assert_eq!(refusal(&app), crate::game::server_setups::NO_LISTS);
    assert!(!server_folder(&root).join("server.cfg").exists(), "nothing was prepared to run");

    // Nothing runs, so Stop and Restart have nothing to do.
    assert_eq!(app.stop_server().state, "stopped");
    assert!(matches!(app.restart_server(), Err(AppError::Conflict(_))));
    assert_eq!(app.server_status(0).state, "stopped");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_server_names_read_as_words() {
    use crate::service::server_label as label;
    assert_eq!(label("VISUAL_ONLY"), "Visual only");
    assert_eq!(label("LightCloud"), "Light cloud");
    assert_eq!(label("HeavyFogWithRain"), "Heavy fog with rain");
    assert_eq!(label("FULL"), "Full");
    assert_eq!(label("Any"), "Any");
    assert_eq!(label("ABS_ALLOWED"), "ABS allowed");
    assert_eq!(label("PERFORMANCEIMPACTING"), "Affects performance");
    assert_eq!(label("SOME_NEW_FLAG"), "Some new flag");
    // Tyre wear and fuel use, as the real server lists them.
    assert_eq!(label("X5"), "5\u{d7} the normal rate");
    assert_eq!(label("STANDARD"), "Standard");
    assert_eq!(label("Xenon"), "Xenon");
}

#[test]
fn test_setup_options_hide_the_flags_the_app_sets_and_group_the_cars() {
    use crate::game::server_api::{EnumValue, ServerLists, Track, Vehicle, VehicleClass};
    let ev = |name: &str, value: i64| EnumValue { value, name: name.into() };
    let mut lists = ServerLists {
        tracks: vec![
            Track { id: 2, name: "Spa".into(), grid_size: 30 },
            Track { id: 1, name: "Brands_Hatch".into(), grid_size: 0 },
        ],
        classes: vec![VehicleClass { id: 7, name: "GT3".into(), label: "GT3 2020".into() }],
        vehicles: vec![
            Vehicle { id: 11, name: "Zebra GT".into(), class: "GT3".into() },
            Vehicle { id: 10, name: "Alpha GT".into(), class: "GT3".into() },
            Vehicle { id: 12, name: "Kart".into(), class: String::new() },
        ],
        flags: vec![ev("ABS_ALLOWED", 8), ev("TIMED_RACE", 1024), ev("PASSWORD_PROTECTED", 4096)],
        ..Default::default()
    };
    lists.enums.insert("weather".into(), vec![ev("Clear", 1), ev("LightRain", 2)]);
    let o = crate::service::setup_options(&lists);
    let tracks: Vec<&str> = o.tracks.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(tracks, ["Brands Hatch", "Spa (30 grid slots)"]);
    let flags: Vec<&str> = o.flags.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(flags, ["ABS_ALLOWED"]);
    let groups: Vec<(&str, Vec<&str>)> = o
        .car_groups
        .iter()
        .map(|g| (g.class.as_str(), g.cars.iter().map(|c| c.name.as_str()).collect()))
        .collect();
    assert_eq!(groups, [("GT3 2020", vec!["Alpha GT", "Zebra GT"]), ("Other", vec!["Kart"])]);
    // The name the server matches stays as it is; only the label reads as words.
    assert_eq!(o.tracks[0].name, "Brands_Hatch");
    assert_eq!(o.weather[1].label, "Light rain");
    assert!(o.damage.is_empty());
    assert!(o.live_track.is_empty(), "a list the cache lacks is offered as none");

    // The number steps the form offers, written as the values they store.
    let steps = |c: &[crate::service::Choice]| -> Vec<(String, String)> {
        c.iter().map(|c| (c.name.clone(), c.label.clone())).collect()
    };
    assert_eq!(o.hours.len(), 24);
    assert_eq!(steps(&o.hours)[9], ("9".into(), "09:00".into()));
    let progressions = steps(&o.progressions);
    assert_eq!(progressions[0], ("0".into(), "Off".into()));
    assert_eq!(progressions[1], ("1".into(), "Real time".into()));
    assert_eq!(progressions.last().unwrap(), &("60".into(), "60\u{d7} real time".into()));
    let slots = steps(&o.weather_slots);
    assert_eq!(slots.len(), 5);
    assert_eq!(slots[0].1, "Real weather at the track");
}

/// Every value the form shows in a select reads as a phrase, per list where a bare name would
/// mislead (`Off` in one list is not `Off` in another).
#[test]
fn test_server_choices_read_as_phrases_per_list() {
    use dedicated_server::choice_label as label;
    assert_eq!(label("grid_positions", "PlayerFirst"), "Host on pole");
    assert_eq!(label("grid_positions", "Default"), "By qualifying");
    assert_eq!(label("scheduledfcy", "25%"), "At 25% of the race");
    assert_eq!(label("scheduledfcy", "Off"), "None");
    assert_eq!(label("privatesession", "Off"), "Everyone on track together");
    assert_eq!(label("online_rep", "U"), "U \u{2014} anyone");
    assert_eq!(label("online_rep", "B"), "B or better");
    assert_eq!(label("pit_control", "Manual"), "Drivers drive the pit lane themselves");
    assert_eq!(label("livetrack_preset", "Heavy Rubber"), "Heavy rubber");
    assert_eq!(label("random_failures", "X10"), "10\u{d7} the normal rate");
    assert_eq!(label("damage_scale", "MEDIUM"), "Medium");
    assert_eq!(label("weather", "HeavyFogWithRain"), "Heavy fog with rain");
}

#[test]
fn test_the_status_line_says_what_the_session_is_doing_and_where() {
    use crate::game::dedicated_server::{Marks, Run, Snapshot};
    use crate::game::server_api::SessionStatus;
    use dedicated_server::session_phrase as phrase;
    assert_eq!(phrase(Some("Lobby"), Some("Practice1")).as_deref(), Some("in the lobby"));
    assert_eq!(phrase(Some("Race"), Some("Practice1")).as_deref(), Some("practice"));
    assert_eq!(phrase(Some("Race"), Some("Qualifying")).as_deref(), Some("qualifying"));
    assert_eq!(phrase(Some("Race"), Some("Warmup")).as_deref(), Some("warm-up"));
    assert_eq!(phrase(Some("Race"), Some("Race1")).as_deref(), Some("race"));
    assert_eq!(phrase(Some("Race"), Some("PostRace")).as_deref(), Some("post race"));
    assert_eq!(phrase(None, Some("SomethingNew")).as_deref(), Some("something new"));
    assert_eq!(phrase(None, None), None);

    let snap = Snapshot {
        run: Some(Run {
            id: 1,
            pid: 4242,
            setup: "Race".into(),
            cfg: String::new(),
            started_at: 0,
            http_api_port: 9000,
        }),
        stopping: false,
        marks: Marks { started: true, ..Marks::default() },
        last_exit: None,
    };
    let live = SessionStatus {
        server_state: "Running".into(),
        session_state: Some("Race".into()),
        session_stage: Some("Practice1".into()),
        players: vec!["Ana".into()],
        track: Some("Adelaide_Historic".into()),
        ..SessionStatus::default()
    };
    let (_, sentence) = dedicated_server::describe(&snap, Some(&live), None);
    assert_eq!(
        sentence,
        "Running \u{201c}Race\u{201d} \u{2014} 1 player connected (practice at Adelaide Historic)."
    );
}

/// A server that says it is up but will not answer the app must not look healthy: that is how
/// the missing `httpApiAccessFilters` went unseen — "Running", with no players, no lists and a
/// refused web page.
#[test]
fn test_a_running_server_that_refuses_the_app_says_so() {
    use crate::game::dedicated_server::{Marks, Run, Snapshot};
    let snap = Snapshot {
        run: Some(Run {
            id: 1,
            pid: 4242,
            setup: "Race".into(),
            cfg: String::new(),
            started_at: 0,
            http_api_port: 9000,
        }),
        stopping: false,
        marks: Marks { started: true, ..Marks::default() },
        last_exit: None,
    };
    let refused = "the server's HTTP API answered \u{201c}HTTP/1.1 403 Forbidden\u{201d}";
    let (state, sentence) = dedicated_server::describe(&snap, None, Some(refused));
    assert_eq!(state, "running");
    assert!(sentence.starts_with("Running \u{201c}Race\u{201d}."), "{sentence}");
    assert!(sentence.contains("cannot read its status") && sentence.contains("403"), "{sentence}");

    // Still starting: the API is not up yet, and that is no news.
    let starting = Snapshot { marks: Marks::default(), ..snap };
    let (state, sentence) = dedicated_server::describe(&starting, None, Some(refused));
    assert_eq!(state, "starting");
    assert!(!sentence.contains("cannot read"), "{sentence}");
}


fn at(id: &str, session_type: u32, track: &str, layout: &str) -> crate::career::data_store::RecordedSession {
    crate::career::data_store::RecordedSession {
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

#[test]
fn test_a_prepared_seasons_rounds_are_raced_at_its_calendars_circuits() {
    let (app, root, _) = prefab_app("calendar", CareerMode::Singleplayer);
    let champ = app
        .create_championship(NewChampionship { prefab: Some("F1_1985".into()), ..season("1985") })
        .unwrap();
    let id = champ.id.as_str();
    app.store.write().unwrap().sessions.extend([
        at("rio", 5, "Jacarepagua", "Jacarepagua_Historic"),
        at("estoril", 5, "Cascais", "Cascais_1988"),
        at("short", 3, "Jacarepagua", "Jacarepagua_SHORT"),
    ]);
    let view = app.calendar(id).unwrap();
    assert_eq!(view.rounds.len(), 16);
    assert_eq!(view.next, Some(1));
    assert_eq!(view.next_label.as_deref(), Some("Next: round 1, the Brazilian GP at Jacarepaguá"));

    app.add_round(id).unwrap();
    // The picker offers round 1 only what was raced at its circuit, and says what it left out.
    let offered = app.available_sessions_for_round(id, 0).unwrap();
    let ids: Vec<&str> = offered.sessions.iter().map(|s| s.session.id.as_str()).collect();
    assert_eq!(ids, ["rio"]);
    assert_eq!(offered.hidden, 2);
    assert!(offered.note.as_deref().unwrap().contains("2 sessions hidden — recorded at another circuit than round 1, the Brazilian GP at Jacarepaguá"));
    // The unfiltered list still has them all.
    assert_eq!(app.available_sessions(id).unwrap().sessions.len(), 3);

    let wrong = app.add_session_to_round(id, 0, "estoril");
    assert!(matches!(&wrong, Err(AppError::Conflict(m)) if m.contains("recorded at Cascais (Cascais_1988)")), "{wrong:?}");
    assert!(matches!(app.add_session_to_round(id, 0, "short"), Err(AppError::Conflict(_))), "another layout");
    app.add_session_to_round(id, 0, "rio").unwrap();
    app.add_round(id).unwrap();
    app.add_session_to_round(id, 1, "estoril").unwrap();
    assert_eq!(app.calendar(id).unwrap().next, Some(3));

    // Rounds stay in calendar order: none removed from the middle while later ones hold sessions.
    assert!(matches!(app.remove_round(id, 0), Err(AppError::Conflict(m)) if m.contains("follow its calendar")));
    app.add_round(id).unwrap();
    app.remove_round(id, 2).unwrap();

    // None past the calendar's end.
    for _ in 2..16 {
        app.add_round(id).unwrap();
    }
    assert!(!app.calendar(id).unwrap().can_add_round);
    assert!(matches!(app.add_round(id), Err(AppError::Conflict(m)) if m.contains("has 16 rounds")));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_season_without_a_calendar_takes_any_circuit_in_any_round() {
    let (app, root, ai_dir) = prefab_app("no_calendar", CareerMode::Singleplayer);
    std::fs::write(ai_dir.join("Mine.xml"), "<custom_ai_drivers/>").unwrap();
    let champ = app
        .create_championship(NewChampionship {
            custom_ai_file: Some("Mine.xml".into()),
            planned_rounds: Some(2),
            ..season("Mine")
        })
        .unwrap();
    app.store.write().unwrap().sessions.push(at("s", 5, "Cascais", "Cascais_1988"));
    app.add_round(&champ.id).unwrap();
    assert_eq!(app.available_sessions_for_round(&champ.id, 0).unwrap().note, None);
    app.add_session_to_round(&champ.id, 0, "s").unwrap();
    let view = app.calendar(&champ.id).unwrap();
    assert!(view.rounds.is_empty() && view.can_add_round && view.next.is_none());
    for _ in 0..3 {
        app.add_round(&champ.id).unwrap();
    }
    app.remove_round(&champ.id, 0).unwrap();
    assert!(matches!(app.available_sessions_for_round(&champ.id, 9), Err(AppError::NotFound(_))));
    std::fs::remove_dir_all(&root).ok();
}
#[test]
fn test_a_corrected_calendar_rules_the_seasons_raced_to_it_and_cannot_rewrite_the_past() {
    use crate::career::calendar::CalendarRound;
    let (app, root, _) = prefab_app("calendar_edit", CareerMode::Singleplayer);
    let champ = app
        .create_championship(NewChampionship { prefab: Some("F1_1985".into()), ..season("1985") })
        .unwrap();
    let id = champ.id.as_str();
    app.store.write().unwrap().sessions.extend([
        at("rio", 5, "Jacarepagua", "Jacarepagua_Historic"),
        at("taruma", 5, "Taruma", "Taruma_Internacional"),
    ]);
    app.add_round(id).unwrap();
    app.add_session_to_round(id, 0, "rio").unwrap();

    let view = app.calendars();
    assert_eq!(view.seasons.len(), crate::roster::prefab::PREFABS.len());
    let s85 = view.seasons.iter().find(|s| s.id == "F1_1985").unwrap();
    assert!(s85.ships_one && !s85.edited && s85.rounds.len() == 16);
    assert!(view.known.iter().any(|t| t.label == "Jacarepagua (Jacarepagua_Historic)"));

    // Round 2 moved to Tarumã: from then on it takes Tarumã, and not Estoril.
    let mut rounds = s85.rounds.clone();
    rounds[1] = CalendarRound {
        name: "Portuguese GP".into(),
        circuit: "Tarumã".into(),
        location: "Taruma".into(),
        layouts: vec!["Taruma_Internacional".into()],
    };
    let saved = app.set_calendar("F1_1985", CalendarEdit { rounds: rounds.clone() }).unwrap();
    assert!(saved.edited && saved.note.contains("Your corrected calendar"), "{}", saved.note);
    // Estoril → Tarumã keeps no stand-in off the track; the season's own roster is what is checked.
    assert!(saved.stand_in_warnings.is_empty(), "{:?}", saved.stand_in_warnings);
    let mut brands = rounds.clone();
    brands[13].location = "Silverstone".into();
    brands[13].layouts = vec!["Silverstone_1975".into()];
    let warned = app.set_calendar("F1_1985", CalendarEdit { rounds: brands }).unwrap();
    assert_eq!(warned.stand_in_warnings.len(), 4, "{:?}", warned.stand_in_warnings);
    assert!(warned.stand_ins_note.as_deref().unwrap().starts_with("Checked against the roster of “1985”"));
    assert!(app.calendars_folder().join("F1_1985.json").is_file());
    app.add_round(id).unwrap();
    assert_eq!(app.calendar(id).unwrap().rounds[1].label, "Portuguese GP at Tarumã");
    app.add_session_to_round(id, 1, "taruma").unwrap();

    // Round 1 already raced at Jacarepaguá cannot be moved, nor round 2 now at Tarumã.
    let mut past = rounds.clone();
    past[0].location = "Monza".into();
    let refused = app.set_calendar("F1_1985", CalendarEdit { rounds: past });
    assert!(matches!(&refused, Err(AppError::Conflict(m)) if m.contains("round 1 of “1985”")), "{refused:?}");
    assert!(matches!(app.reset_calendar("F1_1985"), Err(AppError::Conflict(m)) if m.contains("round 2")));
    assert!(matches!(app.set_calendar("F1_1985", CalendarEdit { rounds: vec![] }), Err(AppError::BadRequest(_))));
    assert!(matches!(app.set_calendar("F1_2099", CalendarEdit { rounds }), Err(AppError::NotFound(_))));

    // Once round 2 is emptied, the shipped calendar can come back.
    app.remove_session_from_round(id, 1, "taruma").unwrap();
    let back = app.reset_calendar("F1_1985").unwrap();
    assert!(!back.edited);
    assert_eq!(back.rounds[1].circuit, "Estoril (Cascais)");
    assert!(!app.calendars_folder().join("F1_1985.json").exists());
    std::fs::remove_dir_all(&root).ok();
}

// ── The story in a model's words ──────────────────────────────────────────────

/// A career with one round raced and won by the player, and story writing switched on against
/// `endpoint`. The writer is worked by hand ([`StoryWriter::write_queued`]), never by a thread.
fn written_story_career(tag: &str, endpoint: &str) -> (App, PathBuf, String) {
    use crate::career::data_store::{RecordedSession, SessionResult};
    let (app, root) = test_app(tag, CareerMode::Multiplayer);
    app.story_writer.manual.store(true, std::sync::atomic::Ordering::SeqCst);
    let champ = app.create_championship(season("Club Cup")).unwrap();
    app.add_round(&champ.id).unwrap();
    let result = |name: &str, pos: u32, player: bool| SessionResult {
        name: name.into(),
        car_name: "F3".into(),
        car_class: String::new(),
        race_position: pos,
        laps_completed: 10,
        fastest_lap: 90.0 + pos as f32,
        last_lap: 0.0,
        dnf: false,
        is_player: player,
    };
    app.store.write().unwrap().sessions.push(RecordedSession {
        id: "s1".into(),
        recorded_at: 1_709_210_096,
        track: "Spa".into(),
        track_variation: "GP".into(),
        car_name: "F3".into(),
        car_class: String::new(),
        session_type: crate::career::data_store::SESSION_RACE,
        results: vec![result("Me", 1, true), result("Bob", 2, false), result("Alice", 3, false)],
        lap_chart: Vec::new(),
    });
    app.add_session_to_round(&champ.id, 0, "s1").unwrap();
    let mut cfg = app.config();
    cfg.ai.endpoint = endpoint.into();
    cfg.ai.story_enabled = true;
    cfg.ai.story_model = Some("vendor/writer".into());
    crate::config::save(&app.config_path, &cfg).unwrap();
    (app, root, champ.id)
}

const WRITTEN: &str = r#"{"choices":[{"message":{"content":"Me won at Spa.\n\nBob & Alice followed."}}]}"#;

/// Points story writing at a stand-in answering `count` requests with `body`, has `ask` queue
/// the pieces afresh (a job keeps the endpoint it was queued with), then works the queue.
fn write_with(app: &App, status: &str, body: &str, count: usize, ask: impl FnOnce(&App)) -> Vec<String> {
    let (url, seen) = crate::llm::tests::stand_in_for(status, body, count);
    let mut cfg = app.config();
    cfg.ai.endpoint = url;
    crate::config::save(&app.config_path, &cfg).unwrap();
    app.story_writer.forget_queue();
    ask(app);
    app.story_writer.write_queued(&app.data_path);
    seen.join().unwrap()
}

#[test]
fn test_the_story_is_written_once_kept_and_shown_beside_the_headlines() {
    let (app, root, id) = written_story_career("written", "http://127.0.0.1:9/v1");
    let story = app.season_story(&id).unwrap();
    assert!(!story.news.rounds.is_empty(), "a won round makes news");
    assert!(story.news.rounds[0].report.is_none());
    let writing = story.writing.expect("story writing is on");
    assert_eq!(writing.pending, 1);
    assert!(writing.says.is_some());
    // Asked again before it is written, nothing is queued twice.
    assert_eq!(app.season_story(&id).unwrap().writing.unwrap().pending, 1);

    let requests = write_with(&app, "200 OK", WRITTEN, 1, |a| {
        a.season_story(&id).unwrap();
    });
    assert!(requests[0].contains("vendor/writer"), "{}", requests[0]);
    assert!(requests[0].contains("race report"), "{}", requests[0]);
    let story = app.season_story(&id).unwrap();
    assert_eq!(story.news.rounds[0].report.as_deref(), Some("Me won at Spa.\n\nBob & Alice followed."));
    let writing = story.writing.unwrap();
    assert_eq!((writing.pending, writing.says, writing.note), (0, None, None));
    assert!(root.join("career").join(crate::career::written_story::FILE).exists());

    // Another model keeps what is written; the text goes into the export, escaped, as paragraphs.
    let mut cfg = app.config();
    cfg.ai.story_model = Some("vendor/other".into());
    crate::config::save(&app.config_path, &cfg).unwrap();
    assert!(app.season_story(&id).unwrap().news.rounds[0].report.is_some());
    let html = app.career_export_html();
    assert!(html.contains("<p>Me won at Spa.</p><p>Bob &amp; Alice followed.</p>"), "{html}");

    // Off, the story is the template story alone.
    cfg.ai.story_enabled = false;
    crate::config::save(&app.config_path, &cfg).unwrap();
    let story = app.season_story(&id).unwrap();
    assert!(story.writing.is_none());
    assert!(story.news.rounds[0].report.is_none());
    assert!(app.career_story().writing.is_none());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_export_never_sets_the_model_writing() {
    let (app, root, id) = written_story_career("written_export", "http://127.0.0.1:9/v1");
    let _ = app.career_export_html();
    // Nothing was queued: the page's first visit finds its one piece still to be asked for.
    assert_eq!(app.season_story(&id).unwrap().writing.unwrap().pending, 1);
    let _ = app.career_export_html();
    assert_eq!(app.season_story(&id).unwrap().writing.unwrap().pending, 1);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_rewriting_the_story_forgets_every_written_piece() {
    let (app, root, id) = written_story_career("written_rewrite", "http://127.0.0.1:9/v1");
    write_with(&app, "200 OK", WRITTEN, 1, |a| {
        a.season_story(&id).unwrap();
    });
    assert!(app.season_story(&id).unwrap().news.rounds[0].report.is_some());

    assert_eq!(app.rewrite_story().unwrap(), 1);
    assert!(!root.join("career").join(crate::career::written_story::FILE).exists());
    let story = app.season_story(&id).unwrap();
    assert!(story.news.rounds[0].report.is_none());
    assert_eq!(story.writing.unwrap().pending, 1, "asked for again at once");
    // Nothing written: nothing to forget.
    let (fresh, fresh_root) = test_app("written_rewrite_none", CareerMode::Multiplayer);
    assert_eq!(fresh.rewrite_story().unwrap(), 0);
    std::fs::remove_dir_all(&root).ok();
    std::fs::remove_dir_all(&fresh_root).ok();
}

#[test]
fn test_a_failed_write_says_why_and_waits_before_asking_again() {
    let (app, root, id) = written_story_career("written_fail", "http://127.0.0.1:9/v1");
    write_with(&app, "500 Internal Server Error", r#"{"error":"down"}"#, 1, |a| {
        a.season_story(&id).unwrap();
    });
    let writing = app.season_story(&id).unwrap().writing.unwrap();
    assert_eq!(writing.pending, 0, "paused: nothing queued");
    let note = writing.note.expect("the failure is told");
    assert!(note.starts_with("The story could not be written:"), "{note}");
    // Saving Config → AI ends the pause.
    app.story_writer.settings_changed();
    let writing = app.season_story(&id).unwrap().writing.unwrap();
    assert_eq!((writing.pending, writing.note), (1, None));
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_a_piece_written_after_a_career_switch_is_dropped() {
    let (app, root, id) = written_story_career("written_switch", "http://127.0.0.1:9/v1");
    let other = root.join("other").join("career.json");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    write_with(&app, "200 OK", WRITTEN, 1, |a| {
        a.season_story(&id).unwrap();
        // Switched after the piece was asked for, before it is written.
        *a.data_path.write().unwrap() = other.clone();
    });
    assert!(!root.join("career").join(crate::career::written_story::FILE).exists());
    assert!(!other.parent().unwrap().join(crate::career::written_story::FILE).exists());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_biography_is_written_from_finished_seasons_only() {
    let (app, root, id) = written_story_career("written_career", "http://127.0.0.1:9/v1");
    // An open season: no biography asked for.
    let career = app.career_story();
    assert!(career.written.is_none());
    assert!(career.writing.is_none());
    app.store
        .write()
        .unwrap()
        .championships
        .iter_mut()
        .find(|c| c.id == id)
        .unwrap()
        .status = ChampionshipStatus::Final;
    let career = app.career_story();
    assert_eq!(career.writing.unwrap().pending, 1);
    let requests = write_with(&app, "200 OK", WRITTEN, 1, |a| {
        a.career_story();
    });
    assert!(requests[0].contains("career biography"), "{}", requests[0]);
    // The player is told by name, never as "you".
    assert!(requests[0].contains(r#"\"player\":{\"name\":\"Me\"}"#), "{}", requests[0]);
    assert!(requests[0].contains("Never address the reader"), "{}", requests[0]);
    assert!(app.career_story().written.is_some());
    std::fs::remove_dir_all(&root).ok();
}

// ── The race engineer ─────────────────────────────────────────────────────────

fn engineer_ask() -> crate::game::engineer::EngineerAsk {
    crate::game::engineer::EngineerAsk {
        moment: crate::game::engineer::Moment::Briefing,
        at: std::time::Instant::now(),
        prompt: r#"{"event":{"trigger":"grid_briefing"},"facts":{"grid_position":9}}"#.into(),
        fallback: Some("Target: finish 8th or better.".into()),
    }
}

/// The engineer on, against `endpoint`.
fn engineer_on(app: &App, endpoint: &str) {
    let mut cfg = app.config();
    cfg.ai.endpoint = endpoint.into();
    cfg.ai.engineer_enabled = true;
    cfg.ai.engineer_model = Some("vendor/fast".into());
    crate::config::save(&app.config_path, &cfg).unwrap();
}

#[test]
fn test_the_engineer_speaks_the_models_line_as_one_clean_line() {
    let (app, root) = test_app("engineer_line", CareerMode::Unset);
    let (url, seen) = crate::llm::tests::stand_in(
        "200 OK",
        r#"{"choices":[{"message":{"content":"\"Ninth on the grid, target is eighth.\n Capelli starts seventh.\""}}]}"#,
    );
    engineer_on(&app, &url);
    assert_eq!(
        app.engineer_line(&engineer_ask()).unwrap().as_deref(),
        Some("Ninth on the grid, target is eighth. Capelli starts seventh.")
    );
    let request = seen.join().unwrap();
    assert!(request.contains("vendor/fast"), "{request}");
    assert!(request.contains("race engineer on the team radio"), "{request}");
    assert!(request.contains("grid_briefing"), "{request}");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_setup_advice_is_kept_for_the_telemetry_tab_at_its_track() {
    let (app, root) = test_app("engineer_setup_note", CareerMode::Unset);
    let (url, seen) = crate::llm::tests::stand_in(
        "200 OK",
        r#"{"choices":[{"message":{"content":"Front left runs hot inside: take a click of camber out."}}]}"#,
    );
    engineer_on(&app, &url);
    let ask = crate::game::engineer::EngineerAsk {
        moment: crate::game::engineer::Moment::SetupAdvice,
        at: std::time::Instant::now(),
        prompt: r#"{"session":{"type":"qualifying","track":"Spa \u2013 GP"},"event":{"trigger":"setup_advice"},"facts":{"flying_laps":3,"best_lap":"1:12.345"}}"#.into(),
        fallback: None,
    };
    assert!(app.frame_of(live([0.0; 4])).setup_advice.is_none(), "nothing before the first advice");
    app.engineer_line(&ask).unwrap();
    seen.join().unwrap();
    let note = app.frame_of(live([0.0; 4])).setup_advice.expect("kept, at this track");
    assert_eq!(note.about, "After the qualifying run: 3 flying laps, best 1:12.345");
    assert_eq!(note.said, "Front left runs hot inside: take a click of camber out.");
    assert!(app.setup_note("Interlagos").is_none(), "another track");
    assert!(app.setup_note("").is_none(), "no game");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_other_engineer_lines_are_not_setup_advice() {
    let (app, root) = test_app("engineer_no_note", CareerMode::Unset);
    let (url, seen) = crate::llm::tests::stand_in("200 OK", r#"{"choices":[{"message":{"content":"P9, target P8."}}]}"#);
    engineer_on(&app, &url);
    app.engineer_line(&engineer_ask()).unwrap();
    seen.join().unwrap();
    assert!(app.frame_of(live([0.0; 4])).setup_advice.is_none());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_the_engineer_may_stay_silent() {
    let (app, root) = test_app("engineer_silent", CareerMode::Unset);
    let (url, seen) = crate::llm::tests::stand_in("200 OK", r#"{"choices":[{"message":{"content":" <silent> "}}]}"#);
    engineer_on(&app, &url);
    assert_eq!(app.engineer_line(&engineer_ask()), Ok(None));
    seen.join().unwrap();
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_an_engineer_that_is_off_or_cannot_answer_is_an_error_the_radio_falls_back_on() {
    let (app, root) = test_app("engineer_off", CareerMode::Unset);
    // Off: nothing is asked of any endpoint.
    assert!(app.engineer_line(&engineer_ask()).is_err());
    // On, but the endpoint fails.
    let (url, seen) = crate::llm::tests::stand_in("503 Service Unavailable", "{}");
    engineer_on(&app, &url);
    assert!(app.engineer_line(&engineer_ask()).is_err());
    seen.join().unwrap();
    // On OpenRouter with no key.
    let mut cfg = app.config();
    cfg.ai.endpoint = crate::config::DEFAULT_AI_ENDPOINT.into();
    crate::config::save(&app.config_path, &cfg).unwrap();
    assert!(app.engineer_line(&engineer_ask()).is_err());
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_saving_the_ai_tab_switches_the_engineer_on_the_radio() {
    let (app, root) = test_app("engineer_radio", CareerMode::Unset);
    app.patch_ai(AiPatch {
        endpoint: Some("http://127.0.0.1:1234/v1".into()),
        engineer_enabled: Some(true),
        engineer_model: Some("local/model".into()),
        engineer_voice: Some("Microsoft Sonia".into()),
        ..Default::default()
    })
    .unwrap();
    {
        let radio = app.spotter_focus.lock().unwrap();
        assert!(radio.engineer);
        assert_eq!(radio.engineer_voice.as_deref(), Some("Microsoft Sonia"));
    }
    app.patch_ai(AiPatch { engineer_enabled: Some(false), ..Default::default() }).unwrap();
    assert!(!app.spotter_focus.lock().unwrap().engineer);
    std::fs::remove_dir_all(&root).ok();
}

// ── Config → Livery packs ───────────────────────────────────────────────────────────────────

/// A fake AMS2 install under `root`: `Vehicles/` and `UserData/CustomAIDrivers`, with the app's
/// config pointed at it. Answers the install's `Overrides` folder (not created).
fn livery_install(app: &App, root: &Path) -> PathBuf {
    let ai_dir = root.join("UserData").join("CustomAIDrivers");
    std::fs::create_dir_all(&ai_dir).unwrap();
    std::fs::create_dir_all(root.join("Vehicles")).unwrap();
    std::fs::write(
        &app.config_path,
        format!("{{\"custom_ai_dir\":{}}}", serde_json::to_string(&ai_dir.display().to_string()).unwrap()),
    )
    .unwrap();
    root.join("Vehicles").join("Textures").join("CustomLiveries").join("Overrides")
}

fn wait_for_livery_job(app: &App) -> LiveryJobView {
    for _ in 0..500 {
        let job = app.livery_job().unwrap();
        if !job.running {
            return job;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the livery job did not finish");
}

#[test]
fn test_livery_packs_export_from_one_install_and_import_into_another() {
    let (app, root) = test_app("livery_packs", CareerMode::Singleplayer);
    let old = livery_install(&app, &root.join("old_game"));
    let l1983 = crate::roster::custom_ai::parse_seats_str(crate::roster::prefab::find("F1_1983").unwrap().roster_text())[0]
        .livery
        .clone();
    let model = old.join("formula_retro_g3m1");
    std::fs::create_dir_all(model.join("F1_1983")).unwrap();
    std::fs::write(
        model.join("formula_retro_g3m1.xml"),
        format!("<USER_OVERRIDES><LIVERY_OVERRIDE LIVERY=\"51\" NAME=\"{l1983}\"></LIVERY_OVERRIDE></USER_OVERRIDES>"),
    )
    .unwrap();
    std::fs::write(model.join("F1_1983").join("body1.dds"), b"paint").unwrap();
    std::fs::write(model.join("formula_retro_g3m1_dist.xml"), "reiza").unwrap();
    std::fs::create_dir_all(old.join("unrelated_car")).unwrap();
    std::fs::write(old.join("unrelated_car").join("unrelated_car.xml"), "<LIVERY_OVERRIDE NAME=\"x\">").unwrap();

    let view = app.livery_packs();
    assert!(view.can_export, "{}", view.note);
    let models: Vec<&str> = view.packs.iter().map(|p| p.model.as_str()).collect();
    assert_eq!(models, ["formula_retro_g3m1"]);
    assert!(view.packs[0].seasons.contains("1983"));
    assert!(view.missing.iter().any(|m| m.starts_with("F1 1995")), "{:?}", view.missing);

    let file = |p: &Path| LiveryPackFile { file: p.display().to_string() };
    // Never into the game, never over a file of the user's, always a .zip or a folder for one.
    let inside = root.join("old_game").join("liveries.zip");
    assert!(matches!(app.export_livery_packs(&file(&inside)), Err(AppError::BadRequest(_))));
    let theirs = root.join("theirs.zip");
    std::fs::write(&theirs, "mine").unwrap();
    assert!(matches!(app.export_livery_packs(&file(&theirs)), Err(AppError::Conflict(_))));
    assert!(matches!(app.export_livery_packs(&file(&root.join("liveries.7z"))), Err(AppError::BadRequest(_))));
    assert!(matches!(
        app.export_livery_packs(&LiveryPackFile { file: "relative\\liveries.zip".into() }),
        Err(AppError::BadRequest(_))
    ));

    // A folder takes the zip's usual name; quotes from "Copy as path" are dropped.
    let zip = root.join("ams2_liveries.zip");
    let req = LiveryPackFile { file: format!("\"{}\"", root.display()) };
    app.export_livery_packs(&req).unwrap();
    let job = wait_for_livery_job(&app);
    assert!(!job.failed, "{}", job.says);
    assert_eq!(job.percent, 100);
    let names: Vec<String> = crate::zip::Archive::open(&zip).unwrap().entries.into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["livery_packs.json", "Overrides/formula_retro_g3m1/F1_1983/body1.dds", "Overrides/formula_retro_g3m1/formula_retro_g3m1.xml"]);
    // An earlier export can be written over.
    app.export_livery_packs(&file(&zip)).unwrap();
    assert!(!wait_for_livery_job(&app).failed);

    // A new install, with one file of its own where the export has one.
    let new = livery_install(&app, &root.join("new_game"));
    assert!(app.livery_packs().can_import);
    std::fs::create_dir_all(new.join("formula_retro_g3m1")).unwrap();
    std::fs::write(new.join("formula_retro_g3m1").join("formula_retro_g3m1.xml"), "its own").unwrap();
    assert!(matches!(app.import_livery_packs(&file(&theirs)), Err(AppError::Conflict(_))));
    assert!(matches!(app.import_livery_packs(&file(&root.join("none.zip"))), Err(AppError::BadRequest(_))));
    app.import_livery_packs(&file(&zip)).unwrap();
    let job = wait_for_livery_job(&app);
    assert!(!job.failed, "{}", job.says);
    assert!(job.says.contains("formula_retro_g3m1/formula_retro_g3m1.xml"), "{}", job.says);
    assert_eq!(
        std::fs::read(new.join("formula_retro_g3m1").join("F1_1983").join("body1.dds")).unwrap(),
        b"paint"
    );
    assert_eq!(std::fs::read_to_string(new.join("formula_retro_g3m1").join("formula_retro_g3m1.xml")).unwrap(), "its own");
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn test_livery_packs_need_the_custom_ai_folder() {
    let (app, root) = test_app("livery_packs_unset", CareerMode::Singleplayer);
    let view = app.livery_packs();
    assert!(!view.can_export && !view.can_import);
    assert!(view.note.contains("Custom AI Drivers"));
    let req = LiveryPackFile { file: root.join("x.zip").display().to_string() };
    assert!(matches!(app.export_livery_packs(&req), Err(AppError::BadRequest(_))));
    assert!(matches!(app.import_livery_packs(&req), Err(AppError::BadRequest(_))));
    std::fs::remove_dir_all(&root).ok();
}

// ── A roster written while AMS2 runs (explain_stale_roster) ─────────────────

/// Six cars; the season's is Team F #6.
fn stale_seats(drivers: [&str; 6]) -> Vec<crate::roster::custom_ai::SeatEntry> {
    let rows: String = drivers
        .iter()
        .zip(["A #1", "B #2", "C #3", "D #4", "E #5", "F #6"])
        .map(|(d, s)| format!(r#"<driver livery_name="Team {s}"><name>{d}</name></driver>"#))
        .collect();
    crate::roster::custom_ai::parse_seats_str(&format!("<custom_ai_drivers>{rows}</custom_ai_drivers>"))
}

/// The live verdict on `ai` as the grid warning leaves it, before the dates are looked at.
fn stale_live(ai: &[&str]) -> LiveTeams {
    let seats = stale_seats(["Prost", "Rosberg", "Streiff", "Arnoux", "Senna", "Dumfries"]);
    let mut grid = vec![crate::roster::custom_ai::GridEntry { name: "Me", car_name: "Car", is_player: true }];
    grid.extend(ai.iter().map(|&name| crate::roster::custom_ai::GridEntry {
        name,
        car_name: "Car",
        is_player: false,
    }));
    let fit = crate::roster::custom_ai::GridFit::measure(&seats, &grid);
    LiveTeams {
        grid: Some(GridStatus { ok: fit.is_full(), text: "as before".into() }),
        fit: Some(fit),
        seat: Some(GridStatus { ok: false, text: "WRONG CAR.".into() }),
        ..Default::default()
    }
}

#[test]
fn test_a_roster_newer_than_the_running_game_asks_for_a_restart() {
    let champ: Championship = serde_json::from_value(serde_json::json!({
        "id": "c1", "name": "1986", "points_system": [9], "custom_ai_file": "F-Classic_Gen1.xml",
    }))
    .unwrap();
    let started = std::time::SystemTime::now();
    let later = Some(started + std::time::Duration::from_secs(60));
    let started = Some(started);
    let text = |l: &LiveTeams| l.grid.as_ref().unwrap().text.clone();
    // Last season's Lauda and Bellof where Streiff and Arnoux should be.
    let old_grid = ["Prost", "Rosberg", "Senna", "Lauda", "Bellof"];

    let mut live = stale_live(&old_grid);
    explain_stale_roster(&mut live, &champ, later, started);
    let said = text(&live);
    assert!(said.starts_with("RESTART AMS2"), "{said}");
    assert!(said.contains("2 of the 5 AI on track are not in the roster of “1986”"), "{said}");
    assert!(said.contains("F-Classic_Gen1.xml"), "{said}");
    assert!(live.seat.unwrap().text.contains("see the grid banner"));

    // Read at launch, or either time unknown: the grid's own warning stands.
    for (written, at) in [(started, later), (None, started), (later, None)] {
        let mut live = stale_live(&old_grid);
        explain_stale_roster(&mut live, &champ, written, at);
        assert_eq!(text(&live), "as before");
    }

    // Newer, but the grid is this roster's: complete, short, or padded with stock AI.
    for ai in [
        &["Prost", "Rosberg", "Streiff", "Arnoux", "Senna"][..],
        &["Prost", "Rosberg", "Streiff"],
        &["Prost", "Rosberg", "Streiff", "Arnoux", "Senna", "Pereira"],
    ] {
        let mut live = stale_live(ai);
        explain_stale_roster(&mut live, &champ, later, started);
        assert_eq!(text(&live), "as before", "{ai:?}");
    }

    // The game's file is not the season's: restarting would only load the wrong one.
    let mut live = stale_live(&old_grid);
    live.roster = Some(RosterMismatch::default());
    explain_stale_roster(&mut live, &champ, later, started);
    assert_eq!(text(&live), "as before");
}

#[test]
fn test_putting_a_roster_back_leaves_it_dated_now() {
    let root = std::env::temp_dir().join(format!("ams2_stale_{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("F.xml");
    std::fs::write(&file, "old").unwrap();
    crate::roster::custom_ai::ensure_baseline(&file).unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
    let backup = crate::roster::custom_ai::baseline_path(&file);
    std::fs::File::options().write(true).open(backup).unwrap().set_modified(long_ago).unwrap();
    std::fs::write(&file, "tuned").unwrap();

    crate::roster::custom_ai::reset_from_baseline(&file).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");
    let age = std::fs::metadata(&file).unwrap().modified().unwrap().duration_since(long_ago).unwrap();
    assert!(age.as_secs() > 80_000, "{age:?}");
    std::fs::remove_dir_all(&root).ok();
}
