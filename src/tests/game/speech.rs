use super::*;
use crate::game::spotter::{Call, CallKind};

fn c(kind: CallKind, text: &str, urgent: bool) -> Call {
    Call { text: text.to_string(), kind, urgent }
}

fn texts(q: &mut SpeechQueue, now: Instant) -> Vec<String> {
    std::iter::from_fn(|| q.pop(now)).map(|c| c.text).collect()
}

#[test]
fn test_urgent_calls_go_first_and_the_rest_in_order() {
    let t0 = Instant::now();
    let mut q = SpeechQueue::default();
    q.push(c(CallKind::Position, "Position 4", false), t0);
    q.push(c(CallKind::GapAhead, "0.8 seconds to A", false), t0);
    q.push(c(CallKind::Flag, "Yellow flag", true), t0);
    assert_eq!(texts(&mut q, t0), vec!["Yellow flag", "Position 4", "0.8 seconds to A"]);
}

#[test]
fn test_a_newer_call_of_a_kind_replaces_the_waiting_one() {
    let t0 = Instant::now();
    let mut q = SpeechQueue::default();
    q.push(c(CallKind::Flag, "Safety Car deployed", true), t0);
    q.push(c(CallKind::Position, "Position 4", false), t0);
    q.push(c(CallKind::Flag, "Green flag", true), t0);
    assert_eq!(texts(&mut q, t0), vec!["Green flag", "Position 4"]);
}

#[test]
fn test_stale_calls_are_dropped_unsaid() {
    let t0 = Instant::now();
    let mut q = SpeechQueue::default();
    q.push(c(CallKind::GapAhead, "0.8 seconds to A", false), t0);
    q.push(c(CallKind::Fuel, "Fuel for 4 laps, 5 to go", false), t0);
    // A gap is old news after three seconds; a fuel call is not.
    assert_eq!(texts(&mut q, t0 + Duration::from_secs(4)), vec!["Fuel for 4 laps, 5 to go"]);
}

#[test]
fn test_clear_empties_the_queue() {
    let t0 = Instant::now();
    let mut q = SpeechQueue::default();
    q.push(c(CallKind::Position, "Position 4", false), t0);
    q.clear();
    assert_eq!(q.pop(t0), None);
}

#[test]
fn test_an_engineer_line_never_replaces_another() {
    // The qualifying debrief and the race briefing both come in the race's lobby.
    let t0 = Instant::now();
    let mut q = SpeechQueue::default();
    q.push(c(CallKind::Engineer, "P three, a tenth off Prost.", false), t0);
    q.push(c(CallKind::Engineer, "Target is eighth.", false), t0);
    assert_eq!(texts(&mut q, t0), vec!["P three, a tenth off Prost.", "Target is eighth."]);
}
