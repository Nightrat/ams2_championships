use super::*;
use crate::game::recorder::ams2::{
    GAME_STATE_IN_GAME, GAME_STATE_MENU_TIME_TICKING, GAME_STATE_PAUSED, GAME_STATE_REPLAY, RACE_STATE_FINISHED, RACE_STATE_NOT_STARTED,
    RACE_STATE_RACING,
    SESSION_QUALIFY, SESSION_RACE,
};
use crate::game::shared_memory::{disconnected, LiveSessionData, ParticipantData};

// ── helpers ───────────────────────────────────────────────────────────────────

/// A car on the grid. `gap` is its interval to the car ahead in seconds, `laps` the whole laps
/// it is behind that car. The player is the car named "Me".
fn car(name: &str, pos: u32, gap: f32, laps: u32, laps_completed: u32) -> ParticipantData {
    ParticipantData {
        name: name.to_string(),
        car_name: String::new(),
        car_class: String::new(),
        is_active: true,
        is_player: name == "Me",
        race_position: pos,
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
        last_lap_time: 0.0,
        world_pos_x: 0.0,
        world_pos_z: 0.0,
        interval_gap_secs: if pos == 1 { -1.0 } else { gap },
        interval_gap_laps: laps,
        in_pits: false,
        race_state: 0,
    }
}

/// A race frame being driven, with these cars.
fn race(cars: Vec<ParticipantData>) -> LiveSessionData {
    let mut d = disconnected();
    d.connected = true;
    d.game_state = GAME_STATE_IN_GAME;
    d.session_state = SESSION_RACE;
    d.track_location = "Track".to_string();
    d.num_participants = cars.len() as i32;
    d.participants = cars;
    d
}

/// Three cars, the player in the middle: `ahead` is the player's gap to A, `behind` B's gap to
/// the player.
fn middle(ahead: f32, behind: f32) -> LiveSessionData {
    race(vec![
        car("A", 1, 0.0, 0, 3),
        car("Me", 2, ahead, 0, 3),
        car("B", 3, behind, 0, 3),
    ])
}

/// A spotter that has seen one frame of `first` at `t0`, so later frames are measured against
/// it. (The first frame of a session only sets the session up and says nothing.)
fn warmed(first: &LiveSessionData, t0: Instant) -> SpotterState {
    let mut s = SpotterState::new();
    assert!(say(&mut s, first, t0).is_empty());
    assert!(say(&mut s, first, t0).is_empty());
    s
}

fn secs(t0: Instant, s: f32) -> Instant {
    t0 + Duration::from_secs_f32(s)
}

/// What the spotter says for frame `d` at `t`.
fn say(s: &mut SpotterState, d: &LiveSessionData, t: Instant) -> Vec<String> {
    s.update_at(d, &None, t).into_iter().map(|c| c.text).collect()
}

/// The player alone in a race, `laps_done` laps in, with `fuel` litres of a 100 litre tank.
/// `laps_in_event` 0 is a timed race.
fn fuel_frame(laps_done: u32, fuel: f32, laps_in_event: u32) -> LiveSessionData {
    let mut d = race(vec![car("Me", 1, 0.0, 0, laps_done)]);
    d.laps_in_event = laps_in_event;
    d.player_telemetry.fuel_capacity = 100.0;
    d.player_telemetry.fuel_level = fuel;
    d
}

/// The calls made over laps 1..=last of a race burning 2 litres a lap from 22 at the start.
fn run_laps(laps_in_event: u32, last: u32) -> Vec<String> {
    let t0 = Instant::now();
    let mut s = warmed(&fuel_frame(0, 22.0, laps_in_event), t0);
    (1..=last)
        .flat_map(|n| say(&mut s, &fuel_frame(n, 22.0 - 2.0 * n as f32, laps_in_event), t0))
        .collect()
}

fn with_flag(colour: u32, reason: u32) -> LiveSessionData {
    let mut d = middle(5.0, 5.0);
    d.race_flag_colour = colour;
    d.race_flag_reason = reason;
    d
}

// ── gaps ──────────────────────────────────────────────────────────────────────

#[test]
fn test_no_gap_calls_while_every_interval_reads_zero_on_lap_one() {
    // Until the leader has a lap time every interval is 0.0 — that is "unknown", not a car
    // glued to the gearbox. It used to call "0.0 seconds to A" and "0.0 seconds to B behind".
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    assert!(say(&mut s, &middle(0.0, 0.0), t0).is_empty());
}

#[test]
fn test_a_lapped_gap_is_not_close() {
    // A lap and 0.4 s ahead reads 0.4 in the seconds field.
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let mut d = middle(0.4, 5.0);
    d.participants[1].interval_gap_laps = 1;
    assert!(say(&mut s, &d, t0).is_empty());
}

#[test]
fn test_the_leader_hears_the_car_behind() {
    let t0 = Instant::now();
    let far = race(vec![car("Me", 1, 0.0, 0, 3), car("B", 2, 5.0, 0, 3)]);
    let mut s = warmed(&far, t0);
    let near = race(vec![car("Me", 1, 0.0, 0, 3), car("B", 2, 0.8, 0, 3)]);
    assert_eq!(say(&mut s, &near, t0), vec!["0.8 seconds to B behind"]);
}

#[test]
fn test_a_gap_hovering_at_a_threshold_is_called_once() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    assert_eq!(say(&mut s, &middle(0.9, 5.0), t0), vec!["0.9 seconds to A"]);
    // Inside the band: neither repeated nor cleared.
    assert!(say(&mut s, &middle(1.2, 5.0), t0).is_empty());
    assert!(say(&mut s, &middle(0.9, 5.0), t0).is_empty());
    assert!(say(&mut s, &middle(1.4, 5.0), t0).is_empty());
    // Out of range: cleared once.
    assert_eq!(say(&mut s, &middle(1.6, 5.0), t0), vec!["Clear ahead"]);
    assert!(say(&mut s, &middle(1.8, 5.0), t0).is_empty());
    // Back into the band from outside is not close yet.
    assert!(say(&mut s, &middle(1.2, 5.0), t0).is_empty());
}

#[test]
fn test_clear_behind_only_follows_a_close_call() {
    // Drifting from 1.8 s to 3 s behind was never close, so there is nothing to clear.
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 1.8), t0);
    assert!(say(&mut s, &middle(5.0, 3.0), t0).is_empty());
}

#[test]
fn test_a_new_car_ahead_is_called_when_the_old_one_was_close() {
    // Passed A while close behind both A and C: the car ahead is now C, still close. The gap
    // band never changed, which is why this used to go unsaid.
    let t0 = Instant::now();
    let before = race(vec![
        car("C", 1, 0.0, 0, 3),
        car("A", 2, 1.2, 0, 3),
        car("Me", 3, 0.6, 0, 3),
    ]);
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let _ = say(&mut s, &before, t0);
    let after = race(vec![
        car("C", 1, 0.0, 0, 3),
        car("Me", 2, 1.3, 0, 3),
        car("A", 3, 0.3, 0, 3),
    ]);
    let calls = say(&mut s, &after, t0);
    assert!(calls.contains(&"1.3 seconds to C".to_string()), "{calls:?}");
    assert!(calls.contains(&"0.3 seconds to A behind".to_string()), "{calls:?}");
}

#[test]
fn test_a_new_car_ahead_out_of_range_clears_the_old_call() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    assert_eq!(say(&mut s, &middle(0.5, 5.0), t0), vec!["0.5 seconds to A"]);
    // A pits and drops behind; the car ahead is now C, far away.
    let after = race(vec![
        car("C", 1, 0.0, 0, 3),
        car("Me", 2, 4.0, 0, 3),
        car("A", 3, 9.0, 0, 3),
    ]);
    assert_eq!(say(&mut s, &after, t0), vec!["Clear ahead"]);
}

#[test]
fn test_a_player_without_a_position_is_left_alone() {
    // Position 0 used to be looked up as `0 - 1`, which panics in a debug build and took the
    // spotter thread down with it.
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let d = race(vec![car("A", 1, 0.0, 0, 3), car("Me", 0, 0.5, 0, 3)]);
    assert!(say(&mut s, &d, t0).is_empty());
}

// ── position ──────────────────────────────────────────────────────────────────

#[test]
fn test_a_position_is_announced_after_two_seconds_of_wall_clock() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let p3 = race(vec![
        car("A", 1, 0.0, 0, 3),
        car("B", 2, 5.0, 0, 3),
        car("Me", 3, 5.0, 0, 3),
    ]);
    assert!(say(&mut s, &p3, secs(t0, 1.0)).is_empty());
    assert!(say(&mut s, &p3, secs(t0, 2.9)).is_empty());
    assert_eq!(say(&mut s, &p3, secs(t0, 3.0)), vec!["Position 3"]);
    assert!(say(&mut s, &p3, secs(t0, 6.0)).is_empty());
}

#[test]
fn test_a_position_lost_and_won_back_is_not_announced() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let p3 = race(vec![
        car("A", 1, 0.0, 0, 3),
        car("B", 2, 5.0, 0, 3),
        car("Me", 3, 5.0, 0, 3),
    ]);
    assert!(say(&mut s, &p3, secs(t0, 1.0)).is_empty());
    assert!(say(&mut s, &middle(5.0, 5.0), secs(t0, 2.0)).is_empty());
    assert!(say(&mut s, &middle(5.0, 5.0), secs(t0, 10.0)).is_empty());
}

// ── game state ────────────────────────────────────────────────────────────────

#[test]
fn test_a_replay_is_not_spoken_about_and_is_forgotten_afterwards() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    // The replay plays the race back from where the player was fifth, close to the car ahead.
    let mut replay = race(vec![
        car("A", 1, 0.0, 0, 1),
        car("B", 2, 0.5, 0, 1),
        car("C", 3, 0.5, 0, 1),
        car("D", 4, 0.5, 0, 1),
        car("Me", 5, 0.4, 0, 1),
    ]);
    replay.game_state = GAME_STATE_REPLAY;
    for i in 0..20 {
        assert!(say(&mut s, &replay, secs(t0, i as f32)).is_empty());
    }
    // Back to driving: re-read silently, so neither the replay nor the change it hid is news.
    let p4 = race(vec![
        car("A", 1, 0.0, 0, 3),
        car("B", 2, 5.0, 0, 3),
        car("C", 3, 5.0, 0, 3),
        car("Me", 4, 5.0, 0, 3),
    ]);
    for i in 20..30 {
        assert!(say(&mut s, &p4, secs(t0, i as f32)).is_empty());
    }
}

#[test]
fn test_nothing_is_said_while_paused_and_the_change_is_called_on_return() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let mut paused = middle(0.5, 5.0);
    paused.game_state = GAME_STATE_PAUSED;
    assert!(say(&mut s, &paused, t0).is_empty());
    assert_eq!(say(&mut s, &middle(0.5, 5.0), t0), vec!["0.5 seconds to A"]);
}

#[test]
fn test_a_restarted_race_starts_the_spotter_over() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    assert_eq!(say(&mut s, &middle(0.5, 5.0), t0), vec!["0.5 seconds to A"]);
    // Restarted from the grid in a different slot: the lap count falls back to 0.
    let grid = race(vec![
        car("A", 1, 0.0, 0, 0),
        car("B", 2, 0.0, 0, 0),
        car("Me", 3, 0.0, 0, 0),
    ]);
    assert!(say(&mut s, &grid, t0).is_empty());
    // P3 on the new grid is where the player starts, not a position lost.
    for i in 1..10 {
        assert!(say(&mut s, &grid, secs(t0, i as f32)).is_empty());
    }
}

// ── laps and the finish ───────────────────────────────────────────────────────

#[test]
fn test_only_the_run_in_laps_are_called() {
    // Not "Lap N" every lap: 5 to go, 2 to go, last lap. The tank lasts, so nothing on fuel.
    assert_eq!(run_laps(10, 9), vec!["5 laps to go", "2 laps to go", "Last lap"]);
}

#[test]
fn test_a_timed_race_calls_its_last_lap_from_the_white_flag_once() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let mut white = middle(5.0, 5.0);
    white.race_flag_colour = 4;
    assert_eq!(say(&mut s, &white, t0), vec!["Last lap"]);
    assert!(say(&mut s, &middle(5.0, 5.0), t0).is_empty());
    assert!(say(&mut s, &white, t0).is_empty());
}

#[test]
fn test_the_chequered_flag_is_called_with_the_finishing_position() {
    let t0 = Instant::now();
    let mut racing = middle(5.0, 5.0);
    racing.race_state = RACE_STATE_RACING;
    let mut s = warmed(&racing, t0);
    let mut done = middle(5.0, 5.0);
    done.race_state = RACE_STATE_FINISHED;
    assert_eq!(say(&mut s, &done, t0), vec!["Chequered flag, position 2"]);
    assert!(say(&mut s, &done, t0).is_empty());
}

// ── fuel ──────────────────────────────────────────────────────────────────────

#[test]
fn test_a_tank_that_lasts_to_the_flag_is_not_a_warning() {
    // Four laps of fuel with three to go used to be called "Low fuel".
    let calls = run_laps(10, 9);
    assert!(calls.iter().all(|c| !c.contains("uel")), "{calls:?}");
}

#[test]
fn test_running_short_is_called_once_per_level_with_the_laps_to_go() {
    let fuel: Vec<String> =
        run_laps(12, 11).into_iter().filter(|c| c.contains("uel")).collect();
    assert_eq!(fuel, vec!["Fuel for 4 laps, 5 to go", "Fuel critical, 1 lap left"]);
}

#[test]
fn test_fuel_use_is_measured_on_clean_laps_only() {
    let mut f = FuelTracker::default();
    // Joined mid-lap: the first line crossing is only a starting point.
    f.frame(50.0, 100.0, false);
    f.frame(48.0, 100.0, false);
    f.crossed_line(48.0, false);
    assert_eq!(f.per_lap(), None);
    f.frame(46.0, 100.0, false);
    f.crossed_line(46.0, false);
    assert_eq!(f.per_lap(), Some(2.0));
    // An in-lap with a refuel: not a lap's use.
    f.frame(45.5, 100.0, true);
    assert!(f.frame(90.0, 100.0, true));
    f.crossed_line(89.0, false);
    assert_eq!(f.per_lap(), Some(2.0));
    // The next clean lap counts again; only the last three are averaged.
    for level in [86.0, 83.0, 80.0, 77.0] {
        f.frame(level, 100.0, false);
        f.crossed_line(level, false);
    }
    assert_eq!(f.per_lap(), Some(3.0));
}

#[test]
fn test_a_lap_behind_the_safety_car_is_not_measured() {
    let mut f = FuelTracker::default();
    f.crossed_line(50.0, false);
    f.frame(49.0, 100.0, true);
    f.crossed_line(49.0, false);
    assert_eq!(f.per_lap(), None);
}

// ── flags ─────────────────────────────────────────────────────────────────────

#[test]
fn test_the_end_of_a_local_yellow_is_not_called_green() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    assert_eq!(say(&mut s, &with_flag(6, 0), t0), vec!["Yellow flag"]);
    assert!(say(&mut s, &middle(5.0, 5.0), t0).is_empty());
    assert_eq!(say(&mut s, &with_flag(7, 0), t0), vec!["Double yellow"]);
}

#[test]
fn test_green_follows_the_safety_car() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    assert_eq!(say(&mut s, &with_flag(6, 6), t0), vec!["Safety Car deployed"]);
    assert_eq!(say(&mut s, &with_flag(6, 7), t0), Vec::<String>::new());
    assert_eq!(say(&mut s, &middle(5.0, 5.0), t0), vec!["Green flag"]);
}

#[test]
fn test_a_flickering_blue_flag_is_called_once_per_fifteen_seconds() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    assert_eq!(say(&mut s, &with_flag(2, 0), t0), vec!["Blue flag"]);
    assert!(say(&mut s, &middle(5.0, 5.0), secs(t0, 2.0)).is_empty());
    assert!(say(&mut s, &with_flag(2, 0), secs(t0, 5.0)).is_empty());
    assert!(say(&mut s, &middle(5.0, 5.0), secs(t0, 8.0)).is_empty());
    assert_eq!(say(&mut s, &with_flag(2, 0), secs(t0, 20.0)), vec!["Blue flag"]);
}

#[test]
fn test_flags_and_critical_fuel_are_urgent_and_the_rest_is_not() {
    let t0 = Instant::now();
    let mut s = warmed(&middle(5.0, 5.0), t0);
    let flag = s.update_at(&with_flag(6, 0), &None, t0);
    assert!(flag[0].urgent && flag[0].kind == CallKind::Flag);
    let gap = s.update_at(&middle(0.5, 5.0), &None, t0);
    assert!(!gap[0].urgent && gap[0].kind == CallKind::GapAhead);
}

// ── the career's brief ────────────────────────────────────────────────────────

/// A spotter that has seen `first` and been handed `brief`, as the spotter thread does.
fn briefed(first: &LiveSessionData, brief: RaceBrief, t0: Instant) -> SpotterState {
    let mut s = warmed(first, t0);
    assert!(s.wants_brief());
    s.set_brief(Some(brief));
    assert!(!s.wants_brief());
    s
}

fn title(player_points: i32, rivals: &[(&str, i32)], races_left_after: u32) -> TitleBrief {
    TitleBrief {
        player_points,
        rivals: rivals.iter().map(|(n, p)| (n.to_string(), *p)).collect(),
        races_left_after,
        points_system: vec![9, 6, 4],
    }
}

/// Four cars on the grid, the player third behind the rival Prost. Not started is the race's
/// lobby — the menu before the player starts the race, the clock running — as AMS2 reports it;
/// anything later is on track.
fn grid(race_state: u32) -> LiveSessionData {
    let mut d = race(vec![
        car("Nelson Piquet", 1, 0.0, 0, 0),
        car("Alain Prost", 2, 0.0, 0, 0),
        car("Me", 3, 0.0, 0, 0),
        car("Allen Berg", 4, 0.0, 0, 0),
    ]);
    d.race_state = race_state;
    if race_state == RACE_STATE_NOT_STARTED {
        d.game_state = GAME_STATE_MENU_TIME_TICKING;
    }
    d
}

/// On the grid with the lights on: on track, not started.
fn lights() -> LiveSessionData {
    let mut d = grid(RACE_STATE_NOT_STARTED);
    d.game_state = GAME_STATE_IN_GAME;
    d
}

fn full_brief() -> RaceBrief {
    RaceBrief {
        target: Some("finish 8th or better".into()),
        target_place: Some(8),
        beat_teammates: false,
        teammates: vec!["Allan Berg".into()],
        rival: Some("Alain Prost".into()),
        title: Some(title(20, &[("Nelson Piquet", 34)], 5)),
        ..Default::default()
    }
}

#[test]
fn test_the_grid_briefing_names_the_target_the_rival_and_the_championship() {
    let t0 = Instant::now();
    let mut s = briefed(&grid(RACE_STATE_NOT_STARTED), full_brief(), t0);
    assert_eq!(
        say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0),
        vec!["Target: finish 8th or better. Your rival Alain Prost starts 2nd. \
              Nelson Piquet leads the championship, 14 points ahead of you."]
    );
    assert!(say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0).is_empty());
}

#[test]
fn test_no_briefing_when_the_spotter_joins_after_the_start() {
    let t0 = Instant::now();
    let mut s = briefed(&grid(RACE_STATE_RACING), full_brief(), t0);
    assert!(say(&mut s, &grid(RACE_STATE_RACING), t0).is_empty());
}

#[test]
fn test_the_briefing_is_never_said_on_the_grid() {
    // Said during the start it only distracts: a lobby the spotter missed leaves it unsaid.
    let t0 = Instant::now();
    let mut s = briefed(&lights(), full_brief(), t0);
    assert!(say(&mut s, &lights(), t0).is_empty());
    // Nor after the lobby, where it was said.
    let mut s = briefed(&grid(RACE_STATE_NOT_STARTED), full_brief(), t0);
    assert_eq!(say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0).len(), 1);
    assert!(say(&mut s, &lights(), t0).is_empty());
}

#[test]
fn test_a_brief_is_wanted_in_practice_qualifying_and_the_race_only() {
    // The engineer's facts name the season and the weekend's target in every session of it.
    let t0 = Instant::now();
    let mut practice = middle(5.0, 5.0);
    practice.session_state = 1;
    assert!(warmed(&practice, t0).wants_brief());
    assert!(warmed(&qualifying(GAME_STATE_IN_GAME), t0).wants_brief());
    assert!(warmed(&middle(5.0, 5.0), t0).wants_brief());
    let mut other = middle(5.0, 5.0);
    other.session_state = 0;
    assert!(!warmed(&other, t0).wants_brief());
}

#[test]
fn test_gap_calls_name_the_rival_and_the_teammate_however_the_roster_spells_them() {
    let t0 = Instant::now();
    let field = |ahead: f32, behind: f32| {
        race(vec![
            car("Alain Prost", 1, 0.0, 0, 3),
            car("Me", 2, ahead, 0, 3),
            car("Allen Berg", 3, behind, 0, 3),
        ])
    };
    let mut s = briefed(&field(5.0, 5.0), full_brief(), t0);
    assert_eq!(
        say(&mut s, &field(0.8, 0.6), t0),
        vec![
            "0.8 seconds to your rival Alain Prost",
            "0.6 seconds to your teammate Allen Berg behind"
        ]
    );
}

#[test]
fn test_a_brief_says_nothing_about_another_drivers_car() {
    // A multiplayer focus on someone else: their gaps, but not the career's labels.
    let t0 = Instant::now();
    let field = |gap: f32| {
        race(vec![
            car("Alain Prost", 1, 0.0, 0, 3),
            car("Friend", 2, gap, 0, 3),
            car("Me", 3, 5.0, 0, 3),
        ])
    };
    let focus = Some("Friend".to_string());
    let mut s = SpotterState::new();
    let _ = s.update_at(&field(5.0), &focus, t0);
    let _ = s.update_at(&field(5.0), &focus, t0);
    s.set_brief(Some(full_brief()));
    let calls: Vec<String> =
        s.update_at(&field(0.8), &focus, t0).into_iter().map(|c| c.text).collect();
    assert_eq!(calls, vec!["0.8 seconds to Alain Prost"]);
}

#[test]
fn test_a_position_call_says_when_it_crosses_the_target() {
    let t0 = Instant::now();
    // The player at `me` among three others, gaps wide enough to make no gap calls.
    let at = |me: u32| {
        let mut cars = vec![car("A", 1, 5.0, 0, 3), car("B", 2, 5.0, 0, 3), car("C", 3, 5.0, 0, 3)];
        cars.insert((me - 1) as usize, car("Me", me, 5.0, 0, 3));
        for (i, c) in cars.iter_mut().enumerate() {
            c.race_position = i as u32 + 1;
            c.interval_gap_secs = if i == 0 { -1.0 } else { 5.0 };
        }
        race(cars)
    };
    let brief = RaceBrief { target_place: Some(2), ..Default::default() };
    let mut s = briefed(&at(3), brief, t0);
    assert!(say(&mut s, &at(2), t0).is_empty());
    assert_eq!(say(&mut s, &at(2), secs(t0, 2.0)), vec!["Position 2, inside the target"]);
    assert!(say(&mut s, &at(1), secs(t0, 3.0)).is_empty());
    // P2 → P1 stays inside: no note.
    assert_eq!(say(&mut s, &at(1), secs(t0, 5.0)), vec!["Position 1"]);
    assert!(say(&mut s, &at(4), secs(t0, 6.0)).is_empty());
    assert_eq!(say(&mut s, &at(4), secs(t0, 8.0)), vec!["Position 4, outside the target"]);
}

#[test]
fn test_a_position_call_says_when_the_teammate_is_passed() {
    let t0 = Instant::now();
    let behind = race(vec![
        car("A", 1, 0.0, 0, 3),
        car("Allen Berg", 2, 5.0, 0, 3),
        car("Me", 3, 5.0, 0, 3),
    ]);
    let ahead = race(vec![
        car("A", 1, 0.0, 0, 3),
        car("Me", 2, 5.0, 0, 3),
        car("Allen Berg", 3, 5.0, 0, 3),
    ]);
    let brief = RaceBrief {
        beat_teammates: true,
        teammates: vec!["Allan Berg".into()],
        ..Default::default()
    };
    let mut s = briefed(&behind, brief, t0);
    assert!(say(&mut s, &behind, t0).is_empty());
    assert!(say(&mut s, &ahead, t0).is_empty());
    assert_eq!(say(&mut s, &ahead, secs(t0, 2.0)), vec!["Position 2, ahead of your teammate"]);
}

/// The calls at 5 to go of a 10-lap race: Piquet leading, the player second, Prost third.
fn five_to_go(t: TitleBrief) -> Vec<String> {
    let t0 = Instant::now();
    let at = |laps: u32| {
        let mut d = race(vec![
            car("Nelson Piquet", 1, 0.0, 0, laps),
            car("Me", 2, 5.0, 0, laps),
            car("Alain Prost", 3, 5.0, 0, laps),
        ]);
        d.laps_in_event = 10;
        d
    };
    let brief = RaceBrief { title: Some(t), ..Default::default() };
    let mut s = briefed(&at(4), brief, t0);
    say(&mut s, &at(5), t0)
}

#[test]
fn test_the_championship_as_it_stands_comes_with_five_to_go() {
    // 20 + 6 against Piquet's 22 + 9.
    assert_eq!(
        five_to_go(title(20, &[("Nelson Piquet", 22), ("Alain Prost", 18)], 3)),
        vec!["5 laps to go", "As it stands, Nelson Piquet would lead you by 5 points"]
    );
    // 30 + 6 against Piquet's 22 + 9 and Prost's 25 + 4.
    assert_eq!(
        five_to_go(title(30, &[("Nelson Piquet", 22), ("Alain Prost", 25)], 3))[1],
        "As it stands, you would lead the championship by 5 points"
    );
    assert_eq!(
        five_to_go(title(25, &[("Nelson Piquet", 22)], 3))[1],
        "As it stands, you would be level on points with Nelson Piquet"
    );
}

#[test]
fn test_the_title_is_only_called_won_on_a_strict_lead() {
    // The last race: a lead takes the title, a deficit hands it over.
    assert_eq!(
        five_to_go(title(30, &[("Nelson Piquet", 22)], 0))[1],
        "As it stands, you are the champion"
    );
    assert_eq!(
        five_to_go(title(20, &[("Nelson Piquet", 22)], 0))[1],
        "As it stands, Nelson Piquet takes the title"
    );
    // One race after this one, worth 9: a 10-point lead clinches, a 9-point one does not.
    assert_eq!(
        five_to_go(title(35, &[("Nelson Piquet", 22)], 1))[1],
        "As it stands, you would clinch the title"
    );
    assert_eq!(
        five_to_go(title(34, &[("Nelson Piquet", 22)], 1))[1],
        "As it stands, you would lead the championship by 9 points"
    );
}

#[test]
fn test_no_title_call_without_a_title_fight() {
    let calls = five_to_go_without_title();
    assert_eq!(calls, vec!["5 laps to go"]);
}

fn five_to_go_without_title() -> Vec<String> {
    let t0 = Instant::now();
    let at = |laps: u32| {
        let mut d = race(vec![car("A", 1, 0.0, 0, laps), car("Me", 2, 5.0, 0, laps)]);
        d.laps_in_event = 10;
        d
    };
    let mut s = briefed(&at(4), RaceBrief::default(), t0);
    say(&mut s, &at(5), t0)
}

// ── whose telemetry ───────────────────────────────────────────────────────────

/// The player and a friend, the friend's car being followed. The telemetry — a near-empty tank
/// and worn tyres — is the player's, the car on screen.
fn friend_followed() -> (LiveSessionData, Option<String>) {
    let mut d = race(vec![car("Friend", 1, 0.0, 0, 3), car("Me", 2, 5.0, 0, 3)]);
    d.player_telemetry.fuel_capacity = 100.0;
    d.player_telemetry.fuel_level = 3.0;
    d.player_telemetry.tyre_wear = [0.95; 4];
    (d, Some("Friend".to_string()))
}

#[test]
fn test_fuel_and_tyres_are_not_called_for_a_car_the_telemetry_is_not_about() {
    let t0 = Instant::now();
    let (d, focus) = friend_followed();
    let mut s = SpotterState::new();
    for _ in 0..3 {
        let calls = s.update_at(&d, &focus, t0);
        assert!(
            calls.iter().all(|c| !matches!(c.kind, CallKind::Fuel | CallKind::Tyre(_))),
            "{calls:?}"
        );
    }
}

#[test]
fn test_fuel_and_tyres_are_called_for_the_viewed_car() {
    let t0 = Instant::now();
    let (d, _) = friend_followed();
    let mut s = SpotterState::new();
    let _ = s.update_at(&d, &None, t0);
    let calls = s.update_at(&d, &None, t0);
    assert!(calls.iter().any(|c| c.kind == CallKind::Fuel), "{calls:?}");
    assert!(calls.iter().any(|c| matches!(c.kind, CallKind::Tyre(_))), "{calls:?}");
}

// ── the race engineer's moments ───────────────────────────────────────────────

fn facts_of(ask: &EngineerAsk) -> serde_json::Value {
    serde_json::from_str(&ask.prompt).expect("the engineer's prompt is JSON")
}

/// The finish: Prost first, the player second, Piquet third, Berg fourth.
fn flag(race_state: u32) -> LiveSessionData {
    let mut d = race(vec![
        car("Alain Prost", 1, 0.0, 0, 10),
        car("Me", 2, 0.0, 0, 10),
        car("Nelson Piquet", 3, 0.0, 0, 10),
        car("Allen Berg", 4, 0.0, 0, 10),
    ]);
    d.participants[0].fastest_lap_time = 90.1;
    d.participants[1].fastest_lap_time = 90.4;
    d.participants[2].fastest_lap_time = 90.2;
    d.race_state = race_state;
    d
}

/// A spotter with the engineer on and the career's brief, as the radio thread sets it up.
fn with_engineer(brief: Option<RaceBrief>, t0: Instant) -> SpotterState {
    let mut s = warmed(&grid(RACE_STATE_NOT_STARTED), t0);
    s.set_brief(brief);
    s.engineer = true;
    s
}

#[test]
fn test_with_the_engineer_on_the_grid_briefing_is_asked_of_it() {
    let t0 = Instant::now();
    let brief = RaceBrief { season: Some("F1 1986".into()), round: Some("round 3 of 16".into()), ..full_brief() };
    let mut s = with_engineer(Some(brief), t0);
    // Not said by the spotter: the engineer gives it, with the spotter's words to fall back on.
    assert!(say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0).is_empty());
    let asks = s.take_asks();
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].moment, crate::game::engineer::Moment::Briefing);
    assert_eq!(
        asks[0].fallback.as_deref(),
        Some("Target: finish 8th or better. Your rival Alain Prost starts 2nd. \
              Nelson Piquet leads the championship, 14 points ahead of you.")
    );
    let p = facts_of(&asks[0]);
    assert_eq!(p["event"]["trigger"], "grid_briefing");
    assert_eq!(p["session"]["series"], "F1 1986");
    assert_eq!(p["session"]["round"], "round 3 of 16");
    assert_eq!(p["session"]["driver"]["name"], "Me");
    assert_eq!(p["facts"]["grid_position"], 3);
    assert_eq!(p["facts"]["target"]["place"], 8);
    assert_eq!(p["facts"]["rival"]["grid_position"], 2);
    // The roster's "Allan" is the field's "Allen".
    assert_eq!(p["facts"]["teammates"][0]["grid_position"], 4);
    assert_eq!(p["facts"]["title"]["your_points"], 20);
    // Once.
    assert!(say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0).is_empty());
    assert!(s.take_asks().is_empty());
}

#[test]
fn test_the_engineer_debriefs_at_the_flag_after_the_spotter_calls_it() {
    let t0 = Instant::now();
    let brief = RaceBrief { points_system: vec![9, 6, 4], ..full_brief() };
    let mut s = with_engineer(Some(brief), t0);
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    s.take_asks();
    say(&mut s, &flag(RACE_STATE_RACING), t0);
    assert!(say(&mut s, &flag(RACE_STATE_FINISHED), t0).contains(&"Chequered flag, position 2".to_string()));
    let asks = s.take_asks();
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].moment, crate::game::engineer::Moment::Debrief);
    assert_eq!(asks[0].fallback, None, "the spotter has already called the flag");
    let p = facts_of(&asks[0]);
    assert_eq!(p["event"]["trigger"], "debrief");
    assert_eq!(p["facts"]["finish_position"], 2);
    assert_eq!(p["facts"]["grid_position"], 3);
    assert_eq!(p["facts"]["places_gained"], 1);
    assert_eq!(p["facts"]["target"]["verdict"], "met");
    assert_eq!(p["facts"]["points_scored"], 6);
    assert_eq!(p["facts"]["rival"]["finish_position"], 1);
    assert_eq!(p["facts"]["teammates"][0]["finish_position"], 4);
    // Prost and Piquet were quicker.
    assert_eq!(p["facts"]["best_lap"]["rank_in_race"], 3);
    assert_eq!(p["recent_radio"][0]["said"], "Chequered flag, position 2");
    assert!(p["facts"]["title_verdict"].is_string());
}

#[test]
fn test_the_engineer_briefs_a_race_the_career_says_nothing_about() {
    let t0 = Instant::now();
    let mut s = with_engineer(None, t0);
    assert!(say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0).is_empty());
    let asks = s.take_asks();
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].fallback, None);
    let p = facts_of(&asks[0]);
    assert_eq!(p["facts"]["grid_position"], 3);
    assert!(p["facts"]["title"].is_null());
    assert!(p["facts"].get("target").is_none());
}

#[test]
fn test_with_the_engineer_off_nothing_is_asked_of_it() {
    let t0 = Instant::now();
    let mut s = briefed(&grid(RACE_STATE_NOT_STARTED), full_brief(), t0);
    assert_eq!(say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0).len(), 1);
    say(&mut s, &flag(RACE_STATE_RACING), t0);
    say(&mut s, &flag(RACE_STATE_FINISHED), t0);
    assert!(s.take_asks().is_empty());
}

#[test]
fn test_the_engineer_says_nothing_about_another_drivers_race() {
    let t0 = Instant::now();
    let focus = Some("Alain Prost".to_string());
    let mut s = SpotterState::new();
    s.engineer = true;
    let _ = s.update_at(&grid(RACE_STATE_NOT_STARTED), &focus, t0);
    let _ = s.update_at(&grid(RACE_STATE_NOT_STARTED), &focus, t0);
    s.set_brief(Some(full_brief()));
    let _ = s.update_at(&grid(RACE_STATE_NOT_STARTED), &focus, t0);
    let _ = s.update_at(&flag(RACE_STATE_RACING), &focus, t0);
    let _ = s.update_at(&flag(RACE_STATE_FINISHED), &focus, t0);
    assert!(s.take_asks().is_empty());
}

#[test]
fn test_a_beat_the_teammate_target_is_judged_at_the_flag() {
    let t0 = Instant::now();
    let brief = RaceBrief { target_place: None, beat_teammates: true, target: Some("beat Berg".into()), ..full_brief() };
    let mut s = with_engineer(Some(brief), t0);
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    say(&mut s, &flag(RACE_STATE_RACING), t0);
    say(&mut s, &flag(RACE_STATE_FINISHED), t0);
    let asks = s.take_asks();
    let p = facts_of(asks.last().unwrap());
    assert_eq!(p["facts"]["target"]["verdict"], "met");
    // No points system known: no points claimed.
    assert!(p["facts"].get("points_scored").is_none());
}

/// Qualifying: Piquet on pole on 1:30.000, Prost second on 1:30.200, the player third on 1:30.500,
/// Berg fourth. `game_state`: on track, or in the menu with the clock running.
fn qualifying(game_state: u32) -> LiveSessionData {
    let mut d = race(vec![
        car("Nelson Piquet", 1, 0.0, 0, 6),
        car("Alain Prost", 2, 0.0, 0, 6),
        car("Me", 3, 0.0, 0, 6),
        car("Allen Berg", 4, 0.0, 0, 6),
    ]);
    for (p, lap) in d.participants.iter_mut().zip([90.0, 90.2, 90.5, 91.0]) {
        p.fastest_lap_time = lap;
    }
    d.session_state = SESSION_QUALIFY;
    d.game_state = game_state;
    d.race_state = RACE_STATE_NOT_STARTED;
    d
}

/// A spotter that has driven in qualifying, holding the career's brief, the engineer on or off.
fn qualifying_with_engineer(engineer: bool, t0: Instant) -> SpotterState {
    let mut s = warmed(&qualifying(GAME_STATE_IN_GAME), t0);
    assert!(s.wants_brief());
    s.set_brief(Some(full_brief()));
    s.engineer = engineer;
    s
}

/// The qualifying debriefs asked so far.
fn qualifying_asks(s: &mut SpotterState) -> Vec<EngineerAsk> {
    s.take_asks()
        .into_iter()
        .filter(|a| a.moment == crate::game::engineer::Moment::QualifyingDebrief)
        .collect()
}

#[test]
fn test_the_engineer_debriefs_qualifying_when_the_session_moves_on_to_the_race() {
    let t0 = Instant::now();
    let mut s = qualifying_with_engineer(true, t0);
    say(&mut s, &qualifying(GAME_STATE_IN_GAME), t0);
    // Back in the garage, the clock still running: qualifying is not over.
    say(&mut s, &qualifying(GAME_STATE_MENU_TIME_TICKING), t0);
    assert!(s.take_asks().is_empty(), "not while it runs");
    // The race's lobby: qualifying is over.
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    let asks = qualifying_asks(&mut s);
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].fallback, None);
    let p = facts_of(&asks[0]);
    assert_eq!(p["event"]["trigger"], "qualifying_debrief");
    assert_eq!(p["session"]["type"], "qualifying");
    assert_eq!(p["facts"]["qualified"], 3);
    assert_eq!(p["facts"]["best_lap"], "1:30.500");
    assert_eq!(p["facts"]["gap_to_pole"], "0.500");
    assert_eq!(p["facts"]["car_ahead"]["name"], "Alain Prost");
    assert_eq!(p["facts"]["car_ahead"]["gap"], "0.300");
    // The target is the race's; the verdict is how the grid slot stands against it.
    assert_eq!(p["facts"]["race_target"]["text"], "finish 8th or better");
    assert_eq!(p["facts"]["race_target"]["starts_inside_it"], true);
    assert_eq!(p["facts"]["rival"]["qualified"], 2);
    assert_eq!(p["facts"]["teammates"][0]["qualified"], 4);
    // Once.
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    assert!(qualifying_asks(&mut s).is_empty());
}

#[test]
fn test_loading_the_race_keeps_the_qualifying_for_its_debrief_and_leaving_drops_it() {
    let t0 = Instant::now();
    let mut s = qualifying_with_engineer(true, t0);
    say(&mut s, &qualifying(GAME_STATE_MENU_TIME_TICKING), t0);
    let mut loading = qualifying(GAME_STATE_MENU_TIME_TICKING);
    loading.game_state = 5; // restarting: the race loading
    say(&mut s, &loading, t0);
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    assert_eq!(qualifying_asks(&mut s).len(), 1);

    // Left the game between qualifying and the race: nothing to debrief.
    let mut s = qualifying_with_engineer(true, t0);
    say(&mut s, &qualifying(GAME_STATE_MENU_TIME_TICKING), t0);
    say(&mut s, &disconnected(), t0);
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    assert!(qualifying_asks(&mut s).is_empty());
}

#[test]
fn test_no_qualifying_debrief_without_a_qualifying_or_with_the_engineer_off() {
    let t0 = Instant::now();
    // Straight into the race's lobby.
    let mut s = SpotterState::new();
    s.engineer = true;
    for _ in 0..3 {
        say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    }
    assert!(qualifying_asks(&mut s).is_empty());
    // The engineer off.
    let mut s = qualifying_with_engineer(false, t0);
    say(&mut s, &qualifying(GAME_STATE_MENU_TIME_TICKING), t0);
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    assert!(s.take_asks().is_empty());
}

#[test]
fn test_pole_has_no_gap_to_pole() {
    let t0 = Instant::now();
    let pole = |game_state: u32| {
        let mut d = qualifying(game_state);
        d.participants[0].name = "Me".into();
        d.participants[0].is_player = true;
        d.participants[2].name = "Ayrton Senna".into();
        d.participants[2].is_player = false;
        d
    };
    let mut s = warmed(&pole(GAME_STATE_IN_GAME), t0);
    s.set_brief(None);
    s.engineer = true;
    say(&mut s, &pole(GAME_STATE_MENU_TIME_TICKING), t0);
    say(&mut s, &grid(RACE_STATE_NOT_STARTED), t0);
    let p = facts_of(&qualifying_asks(&mut s)[0]);
    assert_eq!(p["facts"]["qualified"], 1);
    assert!(p["facts"].get("gap_to_pole").is_none());
    assert!(p["facts"].get("car_ahead").is_none());
    assert!(p["facts"].get("race_target").is_none());
}

// ── the race engineer during the race (phase 2) ───────────────────────────────

/// The moments asked of the engineer, by trigger.
fn triggers(asks: &[EngineerAsk]) -> Vec<&'static str> {
    asks.iter().map(|a| a.moment.trigger()).collect()
}

#[test]
fn test_with_five_to_go_in_a_title_fight_the_engineer_is_asked_beside_the_spotter() {
    let t0 = Instant::now();
    let at = |laps: u32| {
        let mut d = race(vec![
            car("Nelson Piquet", 1, 0.0, 0, laps),
            car("Me", 2, 5.0, 0, laps),
            car("Alain Prost", 3, 5.0, 0, laps),
        ]);
        d.laps_in_event = 10;
        d
    };
    let brief = RaceBrief { title: Some(title(20, &[("Nelson Piquet", 22)], 3)), points_system: vec![9, 6, 4], ..Default::default() };
    let mut s = briefed(&at(4), brief, t0);
    s.engineer = true;
    let said = say(&mut s, &at(5), t0);
    assert!(said.contains(&"5 laps to go".to_string()), "{said:?}");
    let asks = s.take_asks();
    assert!(triggers(&asks).contains(&"title_run_in"), "{:?}", triggers(&asks));
    // The engineer is told what the spotter just said.
    let run_in = asks.iter().find(|a| a.moment.trigger() == "title_run_in").unwrap();
    let radio = facts_of(run_in)["recent_radio"].clone();
    assert!(radio.as_array().unwrap().iter().any(|r| r["said"] == "5 laps to go"), "{radio}");
}

#[test]
fn test_running_short_of_fuel_asks_the_engineer_for_the_saving() {
    let t0 = Instant::now();
    let mut s = warmed(&fuel_frame(0, 22.0, 12), t0);
    s.set_brief(None);
    s.engineer = true;
    let mut asked = Vec::new();
    for n in 1..=8 {
        say(&mut s, &fuel_frame(n, 22.0 - 2.0 * n as f32, 12), t0);
        asked.extend(s.take_asks());
    }
    let fuel: Vec<_> = asked.iter().filter(|a| a.moment.trigger() == "fuel_short").collect();
    assert_eq!(fuel.len(), 1, "once per escalation: {:?}", triggers(&asked));
    let f = facts_of(fuel[0]);
    assert_eq!(f["facts"]["use_per_lap_litres"], "2.00");
}

#[test]
fn test_no_engineer_during_the_race_when_it_is_off() {
    let t0 = Instant::now();
    let mut s = warmed(&fuel_frame(0, 22.0, 12), t0);
    s.set_brief(Some(full_brief()));
    for n in 1..=11 {
        say(&mut s, &fuel_frame(n, 22.0 - 2.0 * n as f32, 12), t0);
    }
    assert!(s.take_asks().is_empty());
}

// ── the car, for the engineer ─────────────────────────────────────────────────

/// The player alone, `laps` laps done, at speed with warm tyres; `session` practice or race.
fn driven(session: u32, laps: u32, in_pits: bool) -> LiveSessionData {
    let mut me = car("Me", 1, 0.0, 0, laps);
    me.in_pits = in_pits;
    me.last_lap_time = 91.0;
    let mut d = race(vec![me]);
    d.session_state = session;
    d.laps_in_event = 20;
    let t = &mut d.player_telemetry;
    t.speed = 50.0;
    t.tyre_temp_left = [85.0; 4];
    t.tyre_temp_center = [88.0; 4];
    t.tyre_temp_right = [85.0; 4];
    d
}

#[test]
fn test_a_practice_run_ends_with_setup_advice_from_the_engineer() {
    let t0 = Instant::now();
    let mut s = warmed(&driven(1, 0, false), t0);
    s.set_brief(None);
    s.engineer = true;
    for laps in 0..=3 {
        say(&mut s, &driven(1, laps, false), t0);
    }
    assert!(s.take_asks().is_empty(), "nothing while the run goes on");
    say(&mut s, &driven(1, 3, true), t0);
    let asks = s.take_asks();
    assert_eq!(triggers(&asks), ["setup_advice"]);
    let p = facts_of(&asks[0]);
    assert_eq!(p["session"]["type"], "practice");
    assert_eq!(p["facts"]["flying_laps"], 2);
    assert_eq!(p["facts"]["car"]["tyres"]["front_left"]["middle_minus_edges_c"], "+3");
}

#[test]
fn test_each_qualifying_run_gets_setup_advice_against_the_run_before() {
    let t0 = Instant::now();
    let garage = |laps| {
        let mut d = driven(SESSION_QUALIFY, laps, false);
        d.game_state = GAME_STATE_MENU_TIME_TICKING;
        d
    };
    let mut s = warmed(&driven(SESSION_QUALIFY, 0, false), t0);
    s.set_brief(None);
    s.engineer = true;
    for laps in 0..=3 {
        say(&mut s, &driven(SESSION_QUALIFY, laps, false), t0);
    }
    say(&mut s, &garage(3), t0);
    let first = s.take_asks();
    assert_eq!(triggers(&first), ["setup_advice"]);
    let p = facts_of(&first[0]);
    assert_eq!(p["session"]["type"], "qualifying");
    assert!(p["facts"]["previous_run"].is_null(), "nothing to compare the first run with");

    for laps in 3..=6 {
        say(&mut s, &driven(SESSION_QUALIFY, laps, false), t0);
    }
    say(&mut s, &garage(6), t0);
    let second = s.take_asks();
    assert_eq!(triggers(&second), ["setup_advice"]);
    let p = facts_of(&second[0]);
    assert_eq!(p["facts"]["flying_laps"], 2);
    assert_eq!(p["facts"]["previous_run"]["flying_laps"], 2);
    assert!(p["facts"]["previous_run"]["car"]["tyres"]["front_left"].is_object());
}

#[test]
fn test_a_qualifying_run_is_told_where_it_stands_and_where_the_time_is() {
    let t0 = Instant::now();
    let field = |laps: u32, in_pits: bool| {
        let mut d = qualifying(GAME_STATE_IN_GAME);
        d.player_telemetry = driven(SESSION_QUALIFY, laps, false).player_telemetry;
        for (p, s) in d.participants.iter_mut().zip([[30.0, 30.0, 30.0], [30.1, 29.9, 30.2], [30.1, 30.3, 29.9]]) {
            [p.best_s1, p.best_s2, p.best_s3] = s;
        }
        let me = &mut d.participants[2];
        me.laps_completed = laps;
        me.last_lap_time = 90.5;
        me.in_pits = in_pits;
        d
    };
    let mut s = warmed(&field(0, false), t0);
    s.set_brief(Some(full_brief()));
    s.engineer = true;
    for (laps, in_pits) in [(0, false), (1, false), (2, false), (2, true)] {
        say(&mut s, &field(laps, in_pits), t0);
    }
    let asks = s.take_asks();
    assert_eq!(triggers(&asks), ["setup_advice"]);
    let p = facts_of(&asks[0]);
    assert_eq!(p["facts"]["flying_laps"], 1);
    let standing = &p["facts"]["standing"];
    assert_eq!(standing["qualified"], 3);
    assert_eq!(standing["gap_to_pole"], "0.500");
    let sectors = &standing["sectors"];
    assert_eq!(sectors["sector_1"]["slower_than_best_by"], "0.100");
    assert_eq!(sectors["sector_2"]["slower_than_best_by"], "0.400");
    assert_eq!(sectors["sector_3"]["fastest_of_all"], true);
    assert_eq!(sectors["most_time_lost_in_sector"], 2);
    assert_eq!(sectors["own_best_sectors_in_one_lap_would_gain"], "0.200");
}

#[test]
fn test_places_lost_in_the_garage_are_asked_of_the_engineer_only_when_it_is_on() {
    let t0 = Instant::now();
    for on in [true, false] {
        let mut s = qualifying_with_engineer(on, t0);
        say(&mut s, &qualifying(GAME_STATE_IN_GAME), t0);
        let mut lost = qualifying(GAME_STATE_MENU_TIME_TICKING);
        lost.participants[2].race_position = 4;
        lost.participants[3].race_position = 3;
        lost.participants[3].fastest_lap_time = 90.4;
        for at in [10.0, 15.0] {
            say(&mut s, &lost, secs(t0, at));
        }
        let expected: &[&str] = if on { &["places_lost"] } else { &[] };
        assert_eq!(triggers(&s.take_asks()), expected);
    }
}

#[test]
fn test_no_setup_advice_with_the_engineer_off() {
    let t0 = Instant::now();
    let mut s = warmed(&driven(1, 0, false), t0);
    s.set_brief(None);
    for laps in 0..=3 {
        say(&mut s, &driven(1, laps, false), t0);
    }
    say(&mut s, &driven(1, 3, true), t0);
    assert!(s.take_asks().is_empty());
}

#[test]
fn test_the_engineers_race_moments_carry_the_car() {
    let t0 = Instant::now();
    let mut s = warmed(&driven(SESSION_RACE, 0, false), t0);
    s.set_brief(Some(RaceBrief { points_system: vec![9, 6, 4], ..Default::default() }));
    s.engineer = true;
    let mut asks = Vec::new();
    for laps in 1..=6 {
        say(&mut s, &driven(SESSION_RACE, laps, false), t0);
        asks.extend(s.take_asks());
    }
    // Leading alone and scoring: bring it home, once the laps allow a call.
    let strategy = asks.iter().find(|a| a.moment.trigger() == "strategy").expect("a strategy call");
    let p = facts_of(strategy);
    assert_eq!(p["facts"]["stance"], "bring_it_home");
    assert!(p["facts"]["car"]["tyres"]["front_left"].is_object(), "{p}");
}
