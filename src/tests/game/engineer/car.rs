use super::*;
use crate::game::recorder::ams2::{GAME_STATE_MENU_TIME_TICKING, SESSION_PRACTICE};
use crate::game::shared_memory::disconnected;

// ── helpers ───────────────────────────────────────────────────────────────────

fn me(laps_completed: u32, in_pits: bool, last_lap: f32) -> ParticipantData {
    ParticipantData {
        name: "Me".into(),
        car_name: String::new(),
        car_class: String::new(),
        is_active: true,
        is_player: true,
        race_position: 1,
        laps_completed,
        current_lap: laps_completed + 1,
        current_lap_distance: 0.0,
        cur_s1: -1.0,
        cur_s2: -1.0,
        cur_s3: -1.0,
        best_s1: -1.0,
        best_s2: -1.0,
        best_s3: -1.0,
        fastest_lap_time: 0.0,
        last_lap_time: last_lap,
        world_pos_x: 0.0,
        world_pos_z: 0.0,
        interval_gap_secs: -1.0,
        interval_gap_laps: 0,
        in_pits,
        race_state: 2,
    }
}

/// A practice frame: the car at speed, tyres a little hotter inside than out, wear `wear`.
fn frame(game_state: u32, wear: f32, ride: f32) -> LiveSessionData {
    let mut d = disconnected();
    d.connected = true;
    d.game_state = game_state;
    d.session_state = SESSION_PRACTICE;
    d.track_location = "Track".into();
    let t = &mut d.player_telemetry;
    t.speed = 50.0;
    // Left wheels: the inner edge is the right edge; right wheels: the left edge.
    t.tyre_temp_left = [80.0, 90.0, 80.0, 90.0];
    t.tyre_temp_center = [88.0, 88.0, 88.0, 88.0];
    t.tyre_temp_right = [90.0, 80.0, 90.0, 80.0];
    t.tyre_pressure = [27.0, 27.0, 26.0, 26.0];
    t.brake_temp = [500.0, 500.0, 300.0, 300.0];
    t.ride_height = [ride, ride, 0.0, 5.0];
    t.tyre_wear = [wear; 4];
    t.tyre_compound = ["Soft".into(), "Soft".into(), "Soft".into(), "Soft".into()];
    d
}

/// Drives `log` through an out-lap and `flying` flying laps of 90.5 s: two frames a lap, at its
/// start and its end, the wear rising 1 % over each lap.
fn drive(log: &mut CarLog, flying: u32) {
    let on = |wear: f32, laps: u32| frame(GAME_STATE_IN_GAME, wear, 4.0 - 0.1 * laps as f32);
    assert!(log.frame(&on(0.0, 0), &me(0, false, 0.0)).is_none(), "out of the pits");
    for laps in 1..=flying + 1 {
        let last = if laps > 1 { 90.5 } else { 120.0 };
        assert!(log.frame(&on(0.01 * laps as f32, laps), &me(laps, false, last)).is_none());
        assert!(log.frame(&on(0.01 * (laps + 1) as f32, laps), &me(laps, false, last)).is_none());
    }
}

// ── runs ──────────────────────────────────────────────────────────────────────

#[test]
fn test_a_run_ends_in_the_pits_with_its_flying_laps_and_without_the_out_lap() {
    let mut log = CarLog::default();
    drive(&mut log, 3);
    let run = log.frame(&frame(GAME_STATE_IN_GAME, 0.04, 4.0), &me(4, true, 90.5)).expect("a run");
    // The out-lap (120 s) is not one of them.
    assert_eq!(run.lap_times, [90.5, 90.5, 90.5]);
    assert_eq!(run.compound, "Soft");
    let s = run.readings.summary(&run.compound).unwrap();
    assert_eq!(s["laps"], 3);
    // Left wheel: inner 90, outer 80; right wheel: inner 90 (its left edge), outer 80.
    assert_eq!(s["tyres"]["front_left"]["inner_minus_outer_c"], "+10");
    assert_eq!(s["tyres"]["front_right"]["inner_minus_outer_c"], "+10");
    assert_eq!(s["tyres"]["rear_left"]["middle_minus_edges_c"], "+3");
    assert_eq!(s["tyres"]["front_left"]["pressure_psi"], "27.0");
    assert_eq!(s["tyres"]["front_left"]["wear_per_lap_percent"], "1.00");
    assert_eq!(s["brakes"]["front_left"]["peak_c"], "500");
    // The lowest reading per corner over the flying laps (the in-lap went lower: not counted);
    // a corner reading zero has none.
    assert_eq!(s["ride_height_lowest_cm"]["front_left"], "3.7");
    assert!(s["ride_height_lowest_cm"]["rear_left"].is_null());
    assert_eq!(s["compound"], "Soft");
}

#[test]
fn test_a_run_too_short_to_judge_is_nothing() {
    let mut log = CarLog::default();
    drive(&mut log, 1);
    assert!(log.frame(&frame(GAME_STATE_MENU_TIME_TICKING, 0.0, 4.0), &me(2, false, 90.5)).is_none());
}

/// Drives `log` as AMS2 counts practice and qualifying: a 4 km lap, the out-lap not counted, then
/// `flying` flying laps. `counted` counts the out-lap too, one frame after the line.
fn drive_from_the_garage(log: &mut CarLog, session: u32, flying: u32, counted: bool) -> Option<Run> {
    let mut step = |laps: u32, distance: f32, in_pits: bool| {
        let mut d = frame(GAME_STATE_IN_GAME, 0.0, 4.0);
        d.session_state = session;
        d.track_length = 4000.0;
        let mut p = me(laps, in_pits, if laps > 0 { 90.5 } else { 0.0 });
        p.current_lap_distance = distance;
        log.frame(&d, &p)
    };
    for distance in [200.0, 2000.0, 3900.0] {
        assert!(step(0, distance, false).is_none());
    }
    let first = u32::from(counted);
    assert!(step(0, 20.0, false).is_none());
    for lap in 0..flying {
        for distance in [50.0, 2000.0, 3900.0] {
            assert!(step(first + lap, distance, false).is_none());
        }
    }
    assert!(step(first + flying, 30.0, false).is_none());
    step(first + flying, 100.0, true)
}

#[test]
fn test_one_flying_lap_is_a_qualifying_run_though_the_out_lap_is_not_counted() {
    let run = drive_from_the_garage(&mut CarLog::default(), SESSION_QUALIFY, 1, false).expect("a run");
    assert_eq!(run.lap_times, [90.5]);
    assert_eq!(run.readings.laps, 1);
    // Practice wants two for the setup.
    assert!(drive_from_the_garage(&mut CarLog::default(), SESSION_PRACTICE, 1, false).is_none());
    let run = drive_from_the_garage(&mut CarLog::default(), SESSION_PRACTICE, 2, false).expect("a run");
    assert_eq!(run.lap_times.len(), 2);
}

#[test]
fn test_an_out_lap_is_no_flying_lap_even_when_it_is_counted() {
    assert!(drive_from_the_garage(&mut CarLog::default(), SESSION_QUALIFY, 0, false).is_none());
    assert!(drive_from_the_garage(&mut CarLog::default(), SESSION_QUALIFY, 0, true).is_none());
    let run = drive_from_the_garage(&mut CarLog::default(), SESSION_QUALIFY, 1, true).expect("a run");
    assert_eq!(run.readings.laps, 1);
}

#[test]
fn test_the_races_first_lap_stays_out_of_the_readings() {
    let mut log = CarLog::default();
    drive_from_the_garage(&mut log, SESSION_RACE, 1, false);
    assert!(log.recent().is_none());
}

#[test]
fn test_a_pause_does_not_end_the_run_and_the_garage_does() {
    let mut log = CarLog::default();
    drive(&mut log, 2);
    let mut paused = frame(GAME_STATE_PAUSED, 0.03, 4.0);
    paused.player_telemetry.speed = 0.0;
    assert!(log.frame(&paused, &me(3, false, 90.5)).is_none());
    // Back to the garage: the game in its menu.
    let run = log.frame(&frame(GAME_STATE_MENU_TIME_TICKING, 0.03, 4.0), &me(3, false, 90.5));
    assert_eq!(run.expect("a run").lap_times.len(), 2);
    // Once.
    assert!(log.frame(&frame(GAME_STATE_MENU_TIME_TICKING, 0.03, 4.0), &me(3, false, 90.5)).is_none());
}

#[test]
fn test_the_race_reads_the_last_two_laps_only() {
    let mut log = CarLog::default();
    assert!(log.recent().is_none());
    drive(&mut log, 4);
    let s = log.recent().expect("readings");
    assert_eq!(s["laps"], 2);
}

#[test]
fn test_setup_advice_gives_the_run_and_the_car() {
    let mut log = CarLog::default();
    drive(&mut log, 2);
    let d = frame(GAME_STATE_IN_GAME, 0.03, 4.0);
    let player = me(3, true, 90.5);
    let run = log.frame(&d, &player).unwrap();
    let ask = setup_advice("practice", None, &d, &player, &run, None, Instant::now());
    assert_eq!(ask.moment, Moment::SetupAdvice);
    let p: Value = serde_json::from_str(&ask.prompt).unwrap();
    assert_eq!(p["event"]["trigger"], "setup_advice");
    assert_eq!(p["session"]["type"], "practice");
    assert_eq!(p["facts"]["lap_times"], json!(["1:30.500", "1:30.500"]));
    assert_eq!(p["facts"]["best_lap"], "1:30.500");
    assert!(p["facts"]["car"]["tyres"]["rear_right"].is_object());
}
