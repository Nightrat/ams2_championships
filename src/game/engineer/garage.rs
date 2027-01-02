//! Qualifying from the garage: the places the player loses while parked. On track the spotter
//! calls every position; in the garage nobody does, and a lap by someone else is what decides
//! whether to go out again.

use std::time::{Duration, Instant};

use serde_json::json;

use super::{document, qualifying_standing, session, EngineerAsk, Moment};
use crate::game::recorder::ams2::{GAME_STATE_IN_GAME, GAME_STATE_PAUSED, SESSION_QUALIFY};
use crate::game::shared_memory::{LiveSessionData, ParticipantData};
use crate::game::spotter::RaceBrief;

#[cfg(test)]
#[path = "../../tests/game/engineer/garage.rs"]
mod tests;

/// How long a lost place must stand before it is news: several cars often finish a lap together.
const SETTLE: Duration = Duration::from_secs(4);
/// The least time between two calls; places lost meanwhile are told together in the next.
const BETWEEN_CALLS: Duration = Duration::from_secs(60);

/// The player's place on the timing screen, as last heard or last seen from the car.
#[derive(Default)]
pub(crate) struct GarageWatch {
    /// Who was driving. In the garage the game can show another car, which then reads as the
    /// player's; its place is not the player's news.
    driver: Option<String>,
    place: u32,
    /// The cars ahead at that place, to name the ones that came past.
    ahead: Vec<String>,
    lost_since: Option<Instant>,
    last_call: Option<Instant>,
}

impl GarageWatch {
    /// One frame. Asks the engineer when the player, in the garage with a lap time set, has lost
    /// places since leaving the track or since the last call.
    pub(crate) fn frame(
        &mut self,
        brief: Option<&RaceBrief>,
        data: &LiveSessionData,
        player: &ParticipantData,
        at: Instant,
    ) -> Option<EngineerAsk> {
        if data.session_state != SESSION_QUALIFY || data.game_state == GAME_STATE_PAUSED || !player.is_player {
            return None;
        }
        if data.game_state == GAME_STATE_IN_GAME && !player.in_pits && data.pit_mode == 0 {
            self.driver = Some(player.name.clone());
            self.hold(data, player);
            return None;
        }
        if self.driver.as_deref() != Some(player.name.as_str())
            || player.race_position == 0
            || player.fastest_lap_time <= 0.0
        {
            return None;
        }
        if self.place == 0 || player.race_position <= self.place {
            self.hold(data, player);
            return None;
        }
        let since = *self.lost_since.get_or_insert(at);
        if at.saturating_duration_since(since) < SETTLE
            || self.last_call.is_some_and(|t| at.saturating_duration_since(t) < BETWEEN_CALLS)
        {
            return None;
        }
        let (was, now) = (self.place, player.race_position);
        let passed_by: Vec<String> =
            cars_ahead(data, player).into_iter().filter(|n| !self.ahead.contains(n)).collect();
        let mut facts = json!({
            "was": was,
            "now": now,
            "places_lost": now - was,
            "passed_by": passed_by,
            "standing": qualifying_standing(brief, data, player),
        });
        if let Some(target) = brief.and_then(|b| b.target_place) {
            facts["dropped_out_of_target"] = (was <= target && now > target).into();
        }
        self.hold(data, player);
        self.last_call = Some(at);
        Some(EngineerAsk {
            moment: Moment::PlacesLost,
            at,
            prompt: document(Moment::PlacesLost, session("qualifying", brief, data, player), facts, Vec::new()),
            fallback: Some(format!("You're down to position {now}")),
        })
    }

    /// Takes the place as it is now for the one the player knows of.
    fn hold(&mut self, data: &LiveSessionData, player: &ParticipantData) {
        self.place = player.race_position;
        self.ahead = cars_ahead(data, player);
        self.lost_since = None;
    }
}

fn cars_ahead(data: &LiveSessionData, player: &ParticipantData) -> Vec<String> {
    data.participants
        .iter()
        .filter(|p| p.race_position > 0 && p.race_position < player.race_position)
        .map(|p| p.name.clone())
        .collect()
}
