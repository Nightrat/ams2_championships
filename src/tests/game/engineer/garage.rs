use super::*;
use crate::game::recorder::ams2::{GAME_STATE_MENU_TIME_TICKING, SESSION_PRACTICE};
use crate::game::shared_memory::disconnected;
use serde_json::Value;

// ── helpers ───────────────────────────────────────────────────────────────────

/// Qualifying with the cars in this order, a tenth apart; `viewed` is the one the game shows.
fn field(game_state: u32, order: &[&str], viewed: &str) -> LiveSessionData {
    let mut d = disconnected();
    d.connected = true;
    d.game_state = game_state;
    d.session_state = SESSION_QUALIFY;
    d.participants = order
        .iter()
        .enumerate()
        .map(|(i, name)| ParticipantData {
            name: name.to_string(),
            car_name: String::new(),
            car_class: String::new(),
            is_active: true,
            is_player: *name == viewed,
            race_position: i as u32 + 1,
            laps_completed: 1,
            current_lap: 2,
            current_lap_distance: 0.0,
            cur_s1: -1.0,
            cur_s2: -1.0,
            cur_s3: -1.0,
            best_s1: -1.0,
            best_s2: -1.0,
            best_s3: -1.0,
            fastest_lap_time: 90.0 + 0.1 * i as f32,
            last_lap_time: 0.0,
            world_pos_x: 0.0,
            world_pos_z: 0.0,
            interval_gap_secs: 0.0,
            interval_gap_laps: 0,
            in_pits: false,
            race_state: 0,
        })
        .collect();
    d
}

fn step(w: &mut GarageWatch, d: &LiveSessionData, at: Instant) -> Option<EngineerAsk> {
    let player = d.participants.iter().find(|p| p.is_player).unwrap();
    w.frame(None, d, player, at)
}

fn garage(order: &[&str]) -> LiveSessionData {
    field(GAME_STATE_MENU_TIME_TICKING, order, "Me")
}

/// A watch that saw the player on track, first of the field.
fn parked(t0: Instant) -> GarageWatch {
    let mut w = GarageWatch::default();
    assert!(step(&mut w, &field(GAME_STATE_IN_GAME, &["Me", "A", "B"], "Me"), t0).is_none());
    assert!(step(&mut w, &garage(&["Me", "A", "B"]), t0).is_none());
    w
}

fn secs(t0: Instant, s: u64) -> Instant {
    t0 + Duration::from_secs(s)
}

// ── places lost ───────────────────────────────────────────────────────────────

#[test]
fn test_a_place_lost_in_the_garage_is_told_once_it_settles() {
    let t0 = Instant::now();
    let mut w = parked(t0);
    let lost = garage(&["A", "Me", "B"]);
    assert!(step(&mut w, &lost, secs(t0, 10)).is_none(), "not settled");
    let ask = step(&mut w, &lost, secs(t0, 14)).expect("a call");
    assert_eq!(ask.moment, Moment::PlacesLost);
    assert_eq!(ask.fallback.as_deref(), Some("You're down to position 2"));
    let p: Value = serde_json::from_str(&ask.prompt).unwrap();
    assert_eq!(p["event"]["trigger"], "places_lost");
    assert_eq!(p["facts"]["was"], 1);
    assert_eq!(p["facts"]["now"], 2);
    assert_eq!(p["facts"]["passed_by"], json!(["A"]));
    assert_eq!(p["facts"]["standing"]["car_ahead"]["gap"], "0.100");
    assert!(step(&mut w, &lost, secs(t0, 200)).is_none(), "once");
}

#[test]
fn test_places_lost_soon_after_a_call_are_told_together_later() {
    let t0 = Instant::now();
    let mut w = parked(t0);
    let one = garage(&["A", "Me", "B"]);
    step(&mut w, &one, secs(t0, 10));
    assert!(step(&mut w, &one, secs(t0, 14)).is_some());
    let two = garage(&["A", "B", "Me"]);
    for s in [20, 30, 70] {
        assert!(step(&mut w, &two, secs(t0, s)).is_none(), "{s}");
    }
    let p: Value = serde_json::from_str(&step(&mut w, &two, secs(t0, 74)).unwrap().prompt).unwrap();
    assert_eq!(p["facts"]["passed_by"], json!(["B"]));
}

#[test]
fn test_a_place_won_back_before_it_settles_is_not_told() {
    let t0 = Instant::now();
    let mut w = parked(t0);
    let lost = garage(&["A", "Me", "B"]);
    step(&mut w, &lost, secs(t0, 10));
    step(&mut w, &garage(&["Me", "A", "B"]), secs(t0, 12));
    assert!(step(&mut w, &lost, secs(t0, 15)).is_none());
}

#[test]
fn test_on_track_and_outside_qualifying_the_garage_says_nothing() {
    let t0 = Instant::now();
    let mut w = parked(t0);
    let driving = field(GAME_STATE_IN_GAME, &["A", "Me", "B"], "Me");
    let mut practice = parked(t0);
    let mut d = garage(&["A", "Me", "B"]);
    d.session_state = SESSION_PRACTICE;
    for s in [10, 20] {
        assert!(step(&mut w, &driving, secs(t0, s)).is_none());
        assert!(step(&mut practice, &d, secs(t0, s)).is_none());
    }
    // Lost on track, where the spotter calls it: no news in the garage either.
    assert!(step(&mut w, &garage(&["A", "Me", "B"]), secs(t0, 40)).is_none());
}

#[test]
fn test_another_car_shown_in_the_garage_is_not_the_players_place() {
    let t0 = Instant::now();
    let mut w = parked(t0);
    let watching = field(GAME_STATE_MENU_TIME_TICKING, &["Me", "A", "B"], "B");
    for s in [10, 20] {
        assert!(step(&mut w, &watching, secs(t0, s)).is_none());
    }
}

#[test]
fn test_without_a_lap_time_there_is_no_place_to_lose() {
    let t0 = Instant::now();
    let mut w = parked(t0);
    let mut d = garage(&["A", "Me", "B"]);
    d.participants[1].fastest_lap_time = -123.0;
    for s in [10, 20] {
        assert!(step(&mut w, &d, secs(t0, s)).is_none());
    }
}
