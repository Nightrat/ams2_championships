use super::*;
use std::time::Duration;

/// Asked about this very test process, never about a real AMS2.
#[test]
fn test_a_running_process_says_when_it_started() {
    let exe = std::env::current_exe().unwrap();
    let name = exe.file_name().unwrap().to_str().unwrap();
    let at = started(&[name]).expect("this process is running");
    let age = SystemTime::now().duration_since(at).expect("started in the past");
    assert!(age < Duration::from_secs(3600), "{age:?}");
}

#[test]
fn test_a_process_that_is_not_running_has_no_start() {
    assert_eq!(started(&["no_such_game_here.exe"]), None);
}
