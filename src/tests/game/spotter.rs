use super::*;
use crate::game::recorder::ams2::{
    GAME_STATE_IN_GAME, GAME_STATE_PAUSED, GAME_STATE_REPLAY, RACE_STATE_FINISHED, RACE_STATE_NOT_STARTED,
    RACE_STATE_RACING,
    SESSION_RACE,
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

/// Four cars on the grid, the player third behind the rival Prost.
fn grid(race_state: u32) -> LiveSessionData {
    let mut d = race(vec![
        car("Nelson Piquet", 1, 0.0, 0, 0),
        car("Alain Prost", 2, 0.0, 0, 0),
        car("Me", 3, 0.0, 0, 0),
        car("Allen Berg", 4, 0.0, 0, 0),
    ]);
    d.race_state = race_state;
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
fn test_a_brief_is_only_wanted_in_a_race() {
    let t0 = Instant::now();
    let mut practice = middle(5.0, 5.0);
    practice.session_state = 1;
    let s = warmed(&practice, t0);
    assert!(!s.wants_brief());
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
