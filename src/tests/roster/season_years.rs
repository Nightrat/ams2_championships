use super::*;

#[test]
fn test_season_year_known_class_returns_year() {
    assert_eq!(season_year("F-Classic_Gen1"), Some(1986));
    assert_eq!(season_year("F-Vintage_Gen1"), Some(1967));
}

#[test]
fn test_season_year_unknown_class_returns_none() {
    assert_eq!(season_year("F-Some-Unlisted-Class"), None);
}

#[test]
fn test_season_years_table_has_no_duplicate_names() {
    let mut names: Vec<&str> = SEASON_YEARS.iter().map(|(n, _)| *n).collect();
    let before = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), before, "duplicate class name in SEASON_YEARS");
}

#[test]
fn test_an_override_answers_for_a_class_the_table_has_never_heard_of() {
    // The case this exists for: Formula Edge is a fictional car, registered as `FE-G1`, so no
    // shipped table can say what season it models - it is whichever livery mod is installed.
    let mut years = BTreeMap::new();
    years.insert("FE-G1".to_string(), 1995);
    assert_eq!(season_year("FE-G1"), None);
    assert_eq!(season_year_with("FE-G1", &years), Some(1995));
}

#[test]
fn test_an_override_beats_the_shipped_table() {
    let mut years = BTreeMap::new();
    years.insert("F-Classic_Gen1".to_string(), 1987);
    assert_eq!(season_year_with("F-Classic_Gen1", &years), Some(1987));
    // ...and only for the class it names.
    assert_eq!(season_year_with("F-Classic_Gen2", &years), Some(1988));
}

#[test]
fn test_no_overrides_is_the_shipped_table() {
    let none = BTreeMap::new();
    for (class, year) in SEASON_YEARS {
        assert_eq!(season_year_with(class, &none), Some(*year));
    }
    assert_eq!(season_year_with("Formula Renault", &none), None);
}

#[test]
fn test_a_roster_says_its_season_in_a_header_comment() {
    let xml = "<?xml version=\"1.0\"?>\n<!-- season: 1989 -->\n<!-- by someone -->\n<custom_ai_drivers>\n</custom_ai_drivers>";
    assert_eq!(roster_season(xml), Some(1989));
    // Spacing is free, and it need not be the first comment.
    assert_eq!(roster_season("<!-- credits --><!--season:1985--><custom_ai_drivers>"), Some(1985));
    assert_eq!(roster_season("<!--   season:  1974   -->"), Some(1974));
}

#[test]
fn test_a_season_anywhere_but_the_header_or_out_of_range_is_not_one() {
    // A comment inside a driver block is about that block, never the roster.
    let inside = "<custom_ai_drivers>\n<driver livery_name=\"x\">\n<!-- season: 1989 -->\n</driver>\n</custom_ai_drivers>";
    assert_eq!(roster_season(inside), None);
    assert_eq!(roster_season("<!-- season: 89 --><custom_ai_drivers>"), None);
    assert_eq!(roster_season("<!-- season: next year --><custom_ai_drivers>"), None);
    assert_eq!(roster_season("<!-- the 1989 season --><custom_ai_drivers>"), None);
    assert_eq!(roster_season(""), None);
}

#[test]
fn test_the_heading_names_both_years_only_when_they_differ() {
    assert_eq!(years_label(Some(1990), Some(1989)).as_deref(), Some("1990 cars \u{b7} 1989 season"));
    assert_eq!(years_label(Some(1990), Some(1990)).as_deref(), Some("1990"));
    assert_eq!(years_label(Some(1990), None).as_deref(), Some("1990"));
    // Formula Edge has no car year of its own; its roster says what it is.
    assert_eq!(years_label(None, Some(1995)).as_deref(), Some("1995 season"));
    assert_eq!(years_label(None, None), None);
}