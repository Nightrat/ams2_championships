//! The career as one self-contained HTML file — every championship with its standings and
//! rounds, the driver statistics and the track records — for keeping or sharing outside the app.
//!
//! Built here rather than in the browser, which used to assemble it: there the lap charts were
//! fetched lazily, so they came out empty. The styling is inline and light, because the file is
//! opened on its own, long after the app that made it may have gone.

use std::fmt::Write as _;

use super::{App, ReviewView};
use crate::career::data_store::{
    ChampionshipStatus, ChampionshipView, DriverStat, LapChartEntry, SessionView, StandingsEntry,
    TrackStat, SESSION_PRACTICE, SESSION_QUALIFY, SESSION_RACE,
};
use crate::format::{self, DASH};

const CSS: &str = concat!(
    "*{box-sizing:border-box}",
    "body{font-family:-apple-system,BlinkMacSystemFont,\"Segoe UI\",sans-serif;max-width:1280px;margin:0 auto;padding:1.5rem 2rem 3rem;color:#1a1a1a;font-size:14px;line-height:1.4;background:#f6f6f6}",
    "h1{font-size:1.6rem;margin:0 0 0.2rem}",
    "h2{font-size:1.2rem;margin:2.2rem 0 0.8rem;border-bottom:2px solid #ddd;padding-bottom:0.25rem}",
    "h3{font-size:0.78rem;margin:0 0 0.4rem;color:#555;text-transform:uppercase;letter-spacing:0.05em}",
    ".export-date{color:#888;font-size:0.82rem;margin:0 0 0.8rem}",
    ".toc{display:flex;flex-wrap:wrap;gap:0.4rem 1rem;font-size:0.85rem;padding:0.6rem 0.9rem;background:#fff;border:1px solid #e2e2e2;border-radius:6px}",
    ".toc a{color:#2563a8;text-decoration:none}",
    ".toc a:hover{text-decoration:underline}",
    ".toc-sep{color:#ccc}",
    ".panel{background:#fff;border:1px solid #e2e2e2;border-radius:6px;padding:0.8rem 1rem}",
    ".champ-block{background:#fff;border:1px solid #d8d8d8;border-radius:8px;margin-bottom:1.8rem;padding:1rem 1.2rem 1.2rem}",
    ".champ-title{display:flex;align-items:center;gap:0.6rem;margin:0 0 1rem;padding-bottom:0.5rem;border-bottom:1px solid #eee}",
    ".champ-title h2{margin:0;border:none;padding:0;font-size:1.3rem}",
    ".champ-section{margin-top:1.4rem}",
    ".standings-row{display:grid;grid-template-columns:repeat(auto-fit,minmax(340px,1fr));gap:1.2rem;align-items:start}",
    ".badge{font-size:0.7rem;font-weight:700;padding:1px 5px;border-radius:3px;text-transform:uppercase;letter-spacing:0.04em;border:1px solid}",
    ".badge-active{border-color:#c0392b;color:#c0392b;background:#fdf0ef}",
    ".badge-progress{border-color:#27ae60;color:#27ae60;background:#edfaf1}",
    ".badge-final{border-color:#2980b9;color:#2980b9;background:#eaf4fb}",
    ".badge-dnf{border-color:#e67e22;color:#e67e22;background:#fef5ec}",
    "table{border-collapse:collapse;width:100%;font-size:0.83rem;background:#fff}",
    "th,td{border-bottom:1px solid #eee;padding:4px 8px;text-align:left}",
    "th{background:#f3f3f3;font-weight:600;color:#333;border-bottom:1px solid #ddd;white-space:nowrap}",
    "tbody tr:nth-child(even){background:#fbfbfb}",
    "tbody tr:hover{background:#f1f6fc}",
    ".pos,.pts,.stat-num{text-align:center;font-variant-numeric:tabular-nums}",
    ".pos{width:2.6rem;color:#666}",
    ".pts{width:3.2rem}",
    ".lap{width:5.5rem;font-variant-numeric:tabular-nums;white-space:nowrap}",
    ".stat-name{font-weight:600}",
    ".stat-group-start{border-left:2px solid #ccc}",
    ".table-wrap{overflow-x:auto;border:1px solid #e2e2e2;border-radius:6px}",
    ".result-car{color:#888;font-size:0.78rem}",
    ".manage-empty{color:#888;font-style:italic;margin:0.3rem 0}",
    "details.round{border:1px solid #e2e2e2;border-radius:6px;margin-bottom:0.4rem;background:#fff}",
    "details.round[open]{border-color:#c4c4c4}",
    "details.round>summary{display:flex;flex-wrap:wrap;align-items:baseline;gap:0.3rem 1.2rem;cursor:pointer;padding:0.45rem 0.8rem;font-size:0.88rem}",
    "details.round>summary::before{content:\"\\25B8\";color:#999;width:0.8rem}",
    "details.round[open]>summary::before{content:\"\\25BE\"}",
    "details.round>summary::-webkit-details-marker{display:none}",
    "details.round>summary{list-style:none}",
    "details.round[open]>summary{border-bottom:1px solid #eee;background:#f7f7f7}",
    ".round-no{font-weight:700;min-width:2.2rem}",
    ".round-track{font-weight:600;flex:1 1 16rem}",
    ".round-meta{color:#555;font-size:0.82rem}",
    ".round-body{padding:0.8rem}",
    ".round-sessions{display:grid;grid-template-columns:repeat(auto-fit,minmax(420px,1fr));gap:1rem;align-items:start}",
    ".round-session-label{font-size:0.8rem;color:#555;margin-bottom:0.3rem}",
    ".grid-note{font-size:0.78rem;color:#9a6700;margin-bottom:0.3rem}",
    ".session-type-badge{font-size:0.68rem;font-weight:700;border:1px solid #bbb;border-radius:2px;padding:0 3px}",
    ".session-name{font-weight:600;color:#333}",
    ".session-date,.session-drivers{color:#888}",
    ".session-track-var{color:#777;font-size:0.85em;font-weight:normal}",
    ".lap-chart{margin-top:1rem}",
    ".lap-chart-table th,.lap-chart-table td{padding:2px 4px;font-size:0.72rem;text-align:center;min-width:22px;border:1px solid #eee}",
    ".lap-chart-table .lc-driver{text-align:left;white-space:nowrap;min-width:120px;position:sticky;left:0;background:#fff}",
    ".lap-p1{background:#8e44ad;color:#fff;font-weight:700}",
    ".lap-p2{background:#2980b9;color:#fff}",
    ".lap-p3{background:#16a085;color:#fff}",
    ".lap-top{background:#eaf6e8}",
    ".track-lap-driver{color:#555;font-size:0.78rem}",
    ".track-lap-cell{font-variant-numeric:tabular-nums}",
    ".career-story{margin:0;padding-left:1.2rem}",
    ".career-story li,.career-milestones li,.review-panel li{margin:0.15rem 0}",
    ".career-milestones{color:#555;font-size:0.9em;margin:0.6rem 0 0;padding-left:1.2rem}",
    ".review-panel{display:grid;grid-template-columns:repeat(auto-fit,minmax(340px,1fr));gap:0.4rem 1.5rem}",
    ".review-panel ul{margin:0;padding-left:1.2rem}",
    ".review-headlines{color:#555;font-size:0.88em}",
    ".story-written{max-width:52rem;line-height:1.55;margin:0 0 0.8rem}",
    ".story-written p{margin:0 0 0.5rem}",
    "@media print{body{background:#fff;padding:0}.toc{display:none}.champ-block{border:none;padding:0}}",
);

/// Text the story's model wrote, a paragraph per blank-line-separated block; nothing for `None`.
fn written(h: &mut String, text: Option<&str>) {
    let Some(text) = text else { return };
    h.push_str("<div class=\"story-written\">");
    for para in text.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
        let _ = write!(h, "<p>{}</p>", esc(para));
    }
    h.push_str("</div>");
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn status_badge(status: &ChampionshipStatus) -> String {
    let (class, label) = match status {
        ChampionshipStatus::Active => ("badge-active", "Active"),
        ChampionshipStatus::Progress => ("badge-progress", "Progress"),
        ChampionshipStatus::Final => ("badge-final", "Final"),
    };
    format!("<span class=\"badge {class}\">{label}</span>")
}

fn session_type_name(t: u32) -> (&'static str, &'static str) {
    match t {
        1 => ("P", "Practice"),
        3 => ("Q", "Qualify"),
        5 => ("R", "Race"),
        _ => ("?", "Session"),
    }
}

impl App {
    /// The file name an export is offered under: `ams2_career_<today>.html`.
    pub fn career_export_file_name(&self) -> String {
        format!("ams2_career_{}.html", format::today())
    }

    /// The whole career as one HTML document — see the module documentation.
    pub fn career_export_html(&self) -> String {
        let career = self.career_view();
        let mut h = String::new();
        let _ = write!(
            h,
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"UTF-8\">\n\
             <title>AMS2 Career Championships</title>\n<style>{CSS}</style>\n</head>\n<body>\n\
             <h1>AMS2 Career Championships</h1>\n<p class=\"export-date\">Exported {}</p>\n",
            format::today()
        );
        // Contents: a long career is otherwise a long scroll to the season wanted.
        h.push_str("<nav class=\"toc\">");
        for (i, champ) in career.championships.iter().enumerate() {
            let _ = write!(h, "<a href=\"#season-{i}\">{}</a>", esc(&champ.name));
        }
        if !career.championships.is_empty() {
            h.push_str("<span class=\"toc-sep\">|</span>");
        }
        h.push_str(
            "<a href=\"#driver-stats\">Driver statistics</a><a href=\"#track-stats\">Track statistics</a></nav>\n",
        );
        self.career_story_block(&mut h);
        h.push_str("<h2>Championships</h2>\n");
        if career.championships.is_empty() {
            h.push_str("<p class=\"manage-empty\">No championships yet.</p>\n");
        }
        for (i, champ) in career.championships.iter().enumerate() {
            self.champ_block(&mut h, i, champ);
        }
        h.push_str("<h2 id=\"driver-stats\">Driver Statistics</h2>\n");
        driver_stats(&mut h, &career.driver_stats);
        h.push_str("<h2 id=\"track-stats\">Track Statistics</h2>\n");
        track_stats(&mut h, &career.track_stats_all);
        h.push_str("\n</body>\n</html>\n");
        h
    }

    /// The career as a story: a line per season raced, then the firsts. Left out when nothing
    /// has been raced.
    fn career_story_block(&self, h: &mut String) {
        // Only what the story's model has written already: an export never sets it writing.
        let story = self.career_story_as(false);
        if story.seasons.is_empty() {
            return;
        }
        h.push_str("<h2>Career</h2>\n<div class=\"panel\">");
        written(h, story.written.as_deref());
        h.push_str("<ul class=\"career-story\">");
        for s in &story.seasons {
            let _ = write!(h, "<li><strong>{}</strong> \u{2014} {}</li>", esc(&s.name), esc(&s.line));
        }
        h.push_str("</ul>\n");
        if !story.milestones.is_empty() {
            h.push_str("<ul class=\"career-milestones\">");
            for m in &story.milestones {
                let _ = write!(h, "<li>{}</li>", esc(m));
            }
            h.push_str("</ul>\n");
        }
        h.push_str("</div>\n");
    }

    /// A finished season's review, above its standings.
    fn review_block(h: &mut String, review: &ReviewView) {
        if review.lines.is_empty() {
            return;
        }
        h.push_str("<div class=\"champ-section\"><h3>Season review</h3>");
        written(h, review.written.as_deref());
        h.push_str("<div class=\"panel review-panel\"><ul>");
        for line in &review.lines {
            let _ = write!(h, "<li>{}</li>", esc(line));
        }
        h.push_str("</ul>");
        if !review.headlines.is_empty() {
            h.push_str("<ul class=\"review-headlines\">");
            for hl in &review.headlines {
                let _ = write!(h, "<li>Round {}: {}</li>", hl.round, esc(&hl.text));
            }
            h.push_str("</ul>");
        }
        h.push_str("</div></div>");
    }

    /// One season, top to bottom: its review (when finished), both standings side by side, then
    /// the rounds — each collapsed to one line naming its track, pole and winner, opening onto
    /// qualifying and race side by side with the lap chart beneath.
    fn champ_block(&self, h: &mut String, index: usize, champ: &ChampionshipView) {
        let _ = write!(
            h,
            "<section class=\"champ-block\" id=\"season-{index}\"><div class=\"champ-title\"><h2>{}</h2>{}</div>",
            esc(&champ.name),
            status_badge(&champ.status)
        );
        // Only what the story's model has written already: an export never sets it writing.
        let story = self.season_story_as(&champ.id, false).ok();
        if champ.status == ChampionshipStatus::Final {
            if let Some(story) = &story {
                Self::review_block(h, &story.review);
            }
        }
        h.push_str("<div class=\"champ-section standings-row\"><div><h3>Driver Standings</h3>");
        standings(h, &champ.driver_standings, "Driver / Team");
        h.push_str("</div>");
        if !champ.constructor_standings.is_empty() {
            h.push_str("<div><h3>Constructor Standings</h3>");
            standings(h, &champ.constructor_standings, "Car / Team");
            h.push_str("</div>");
        }
        h.push_str("</div><div class=\"champ-section\"><h3>Rounds</h3>");
        let mut any = false;
        for (i, round) in champ.rounds.iter().enumerate() {
            // Practice is never shown in a season's history: nothing is scored on it.
            let sessions: Vec<&SessionView> = round
                .sessions
                .iter()
                .filter(|s| s.session_type != SESSION_PRACTICE)
                .collect();
            if sessions.is_empty() {
                continue;
            }
            any = true;
            let race = sessions.iter().find(|s| s.session_type == SESSION_RACE).copied();
            let shown = race.unwrap_or(sessions[0]);
            let track = track_name(&shown.track, &shown.track_variation);
            let pole = sessions
                .iter()
                .find(|s| s.session_type == SESSION_QUALIFY)
                .and_then(|q| q.results.iter().filter(|r| r.race_position > 0).min_by_key(|r| r.race_position))
                .map(|r| format!("<span class=\"round-meta\">Pole: {}</span>", esc(&r.name)))
                .unwrap_or_default();
            let winner = race
                .and_then(|s| s.winner.as_deref())
                .map(|w| format!("<span class=\"round-meta\">&#127942; {}</span>", esc(w)))
                .unwrap_or_default();
            let _ = write!(
                h,
                "<details class=\"round\"><summary><span class=\"round-no\">R{}</span>\
                 <span class=\"round-track\">{track}</span>{pole}{winner}</summary>\
                 <div class=\"round-body\">",
                i + 1
            );
            let report = story
                .as_ref()
                .and_then(|st| st.news.rounds.iter().find(|r| r.round == i + 1))
                .and_then(|r| r.report.as_deref());
            written(h, report);
            h.push_str("<div class=\"round-sessions\">");
            for s in &sessions {
                self.session(h, s);
            }
            h.push_str("</div>");
            if let Some(race) = race {
                let chart = self.lap_chart(&race.id);
                if !chart.is_empty() {
                    h.push_str("<div class=\"lap-chart\"><h3>Lap Chart</h3>");
                    lap_chart(h, race, &chart);
                    h.push_str("</div>");
                }
            }
            h.push_str("</div></details>");
        }
        if !any {
            h.push_str("<p class=\"manage-empty\">No rounds assigned yet.</p>");
        }
        h.push_str("</div></section>\n");
    }

    fn session(&self, h: &mut String, s: &SessionView) {
        let (badge, name) = session_type_name(s.session_type);
        let is_race = s.session_type == SESSION_RACE;
        let _ = write!(
            h,
            "<div class=\"round-session\"><div class=\"round-session-label\">\
             <span class=\"session-type-badge\">{badge}</span> <span class=\"session-name\">{name}</span> \
             <span class=\"session-date\">{}</span> \
             <span class=\"session-drivers\">{} drivers</span></div>",
            format::date_time(s.recorded_at),
            s.results.len()
        );
        if let Some(note) = &s.grid_note {
            let _ = write!(h, "<div class=\"grid-note\">&#9888; {}</div>", esc(note));
        }
        let mut results: Vec<_> = s.results.iter().collect();
        results.sort_by_key(|r| r.race_position);
        h.push_str("<div class=\"table-wrap\"><table><thead><tr><th class=\"pos\">Pos</th><th>Driver</th>");
        if is_race {
            h.push_str("<th class=\"pts\">Pts</th>");
        }
        h.push_str("<th class=\"pts\">Laps</th><th class=\"lap\">Best</th></tr></thead><tbody>");
        for (i, r) in results.iter().enumerate() {
            let pos = if r.race_position > 0 { r.race_position as usize } else { i + 1 };
            let car = if r.car_name.is_empty() {
                String::new()
            } else {
                format!(" <span class=\"result-car\">{}</span>", esc(&r.car_name))
            };
            let dnf = if is_race && r.dnf {
                " <span class=\"badge badge-dnf\">DNF</span>"
            } else {
                ""
            };
            let _ = write!(h, "<tr><td class=\"pos\">{pos}</td><td>{}{car}{dnf}</td>", esc(&r.name));
            if is_race {
                let _ = write!(h, "<td class=\"pts\">{}</td>", r.points_earned);
            }
            let _ = write!(
                h,
                "<td class=\"pts\">{}</td><td class=\"lap\">{}</td></tr>",
                r.laps_completed,
                format::lap_time(r.fastest_lap)
            );
        }
        h.push_str("</tbody></table></div></div>");
    }
}

/// A track with its layout beside it in grey, when the layout says something the name does not.
fn track_name(track: &str, variation: &str) -> String {
    if variation.is_empty() || variation == track {
        esc(track)
    } else {
        format!("{} <span class=\"session-track-var\">({})</span>", esc(track), esc(variation))
    }
}

fn standings(h: &mut String, rows: &[StandingsEntry], heading: &str) {
    if rows.is_empty() {
        h.push_str("<p class=\"manage-empty\">No results yet.</p>");
        return;
    }
    let _ = write!(
        h,
        "<div class=\"table-wrap\"><table><thead><tr><th class=\"pos\">Pos</th><th>{heading}</th>\
         <th class=\"pts\">Pts</th><th class=\"pts\">Wins</th></tr></thead><tbody>"
    );
    for (i, d) in rows.iter().enumerate() {
        let team = d
            .team
            .as_deref()
            .map(|t| format!(" <span class=\"result-car\">{}</span>", esc(t)))
            .unwrap_or_default();
        let _ = write!(
            h,
            "<tr><td class=\"pos\">{}</td><td>{}{team}</td><td class=\"pts\">{}</td><td class=\"pts\">{}</td></tr>",
            i + 1,
            esc(&d.name),
            d.points,
            d.wins
        );
    }
    h.push_str("</tbody></table></div>");
}

/// Lap by lap, one row per driver in finishing order — the same table the Career tab draws.
fn lap_chart(h: &mut String, s: &SessionView, chart: &[LapChartEntry]) {
    let mut laps: Vec<u32> = chart.iter().map(|e| e.lap).collect();
    laps.sort_unstable();
    laps.dedup();
    let mut drivers: Vec<_> = s.results.iter().collect();
    drivers.sort_by_key(|r| r.race_position);
    let total = drivers.len() as u32;
    h.push_str("<div class=\"table-wrap\"><table class=\"lap-chart-table\"><thead><tr><th class=\"lc-driver\">Driver</th>");
    for l in &laps {
        let _ = write!(h, "<th>{l}</th>");
    }
    h.push_str("</tr></thead><tbody>");
    for d in drivers {
        let _ = write!(h, "<tr><td class=\"lc-driver\">{}</td>", esc(&d.name));
        for l in &laps {
            match chart.iter().find(|e| e.lap == *l && e.driver == d.name) {
                Some(e) => {
                    let class = match e.position {
                        1 => " class=\"lap-p1\"",
                        2 => " class=\"lap-p2\"",
                        3 => " class=\"lap-p3\"",
                        p if p <= total.div_ceil(2) => " class=\"lap-top\"",
                        _ => "",
                    };
                    let _ = write!(h, "<td{class}>{}</td>", e.position);
                }
                None => h.push_str("<td></td>"),
            }
        }
        h.push_str("</tr>");
    }
    h.push_str("</tbody></table></div>");
}

fn driver_stats(h: &mut String, rows: &[DriverStat]) {
    if rows.is_empty() {
        h.push_str("<p class=\"manage-empty\">No data.</p>\n");
        return;
    }
    h.push_str(
        "<div class=\"table-wrap\"><table><thead><tr><th class=\"stat-name\">Driver</th><th class=\"stat-num\">Races</th>\
         <th class=\"stat-num\">1st</th><th class=\"stat-num\">2nd</th><th class=\"stat-num\">3rd</th>\
         <th class=\"stat-num\">Top 10</th><th class=\"stat-num\">Avg Pos</th><th class=\"stat-num\">DNF</th>\
         <th class=\"stat-num stat-group-start\">Q Pole</th><th class=\"stat-num\">Q 2nd</th>\
         <th class=\"stat-num\">Q 3rd</th><th class=\"stat-num\">Q Top 10</th>\
         <th class=\"stat-num stat-group-start\">C 1st</th><th class=\"stat-num\">C 2nd</th>\
         <th class=\"stat-num\">C 3rd</th></tr></thead><tbody>",
    );
    for d in rows {
        let avg = if d.races > 0 { format!("{:.1}", d.avg_pos) } else { DASH.into() };
        let _ = write!(
            h,
            "<tr><td class=\"stat-name\">{}</td><td class=\"stat-num\">{}</td><td class=\"stat-num\">{}</td>\
             <td class=\"stat-num\">{}</td><td class=\"stat-num\">{}</td><td class=\"stat-num\">{}</td>\
             <td class=\"stat-num\">{avg}</td><td class=\"stat-num\">{}</td>\
             <td class=\"stat-num stat-group-start\">{}</td><td class=\"stat-num\">{}</td>\
             <td class=\"stat-num\">{}</td><td class=\"stat-num\">{}</td>\
             <td class=\"stat-num stat-group-start\">{}</td><td class=\"stat-num\">{}</td>\
             <td class=\"stat-num\">{}</td></tr>",
            esc(&d.name),
            d.races,
            d.p1,
            d.p2,
            d.p3,
            d.top10,
            d.dnf,
            d.quali_p1,
            d.quali_p2,
            d.quali_p3,
            d.quali_top10,
            d.champ_wins,
            d.champ_p2,
            d.champ_p3
        );
    }
    h.push_str("</tbody></table></div>\n");
}

fn lap_holder(time: f32, driver: &str, car: &str) -> String {
    if time <= 0.0 {
        return DASH.into();
    }
    let mut out = format::lap_time(time);
    if !driver.is_empty() {
        let car = if car.is_empty() {
            String::new()
        } else {
            format!(" <span class=\"session-track-var\">({})</span>", esc(car))
        };
        let _ = write!(out, "<div class=\"track-lap-driver\">{}{car}</div>", esc(driver));
    }
    out
}

fn track_stats(h: &mut String, rows: &[TrackStat]) {
    if rows.is_empty() {
        h.push_str("<p class=\"manage-empty\">No data.</p>\n");
        return;
    }
    h.push_str(
        "<div class=\"table-wrap\"><table><thead><tr><th class=\"stat-name\">Track</th><th class=\"stat-num\">Races</th>\
         <th class=\"stat-num\">Qualifyings</th><th class=\"stat-num\">Best Lap</th>\
         <th class=\"stat-num\">2nd Lap</th><th class=\"stat-num\">3rd Lap</th>\
         <th class=\"stat-num\">Last Visited</th></tr></thead><tbody>",
    );
    for t in rows {
        let name = track_name(&t.track, &t.track_variation);
        let _ = write!(
            h,
            "<tr><td class=\"stat-name\">{name}</td><td class=\"stat-num\">{}</td><td class=\"stat-num\">{}</td>\
             <td class=\"stat-num track-lap-cell\">{}</td><td class=\"stat-num track-lap-cell\">{}</td>\
             <td class=\"stat-num track-lap-cell\">{}</td><td class=\"stat-num\">{}</td></tr>",
            t.races,
            t.qualifyings,
            lap_holder(t.best_lap, &t.best_lap_driver, &t.best_lap_car),
            lap_holder(t.second_lap, &t.second_lap_driver, &t.second_lap_car),
            lap_holder(t.third_lap, &t.third_lap_driver, &t.third_lap_car),
            format::date_time(t.last_visited)
        );
    }
    h.push_str("</tbody></table></div>\n");
}
