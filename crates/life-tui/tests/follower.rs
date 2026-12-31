use life_tui::voxtype::{Voxtype, Watch};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

const NAME: &str = "follow-voxtype";
const LONG_ENOUGH: Duration = Duration::from_millis(1500);

fn times_it_slept() -> u64 {
    let own = fs::read_dir("/proc/self/task").unwrap().map(|thread| thread.unwrap().path());
    let is_follower = |thread: &Path| fs::read_to_string(thread.join("comm")).unwrap().trim() == NAME;
    let follower = own.into_iter().find(|thread| is_follower(thread)).unwrap();
    let status = fs::read_to_string(follower.join("status")).unwrap();
    let slept = status.lines().find_map(|line| line.strip_prefix("voluntary_ctxt_switches:")).unwrap();
    slept.trim().parse().unwrap()
}

#[test]
fn the_follower_of_a_silent_voxtype_sleeps_without_waking() {
    let runtime = tempfile::tempdir().unwrap();
    let folder = runtime.path().join("voxtype");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("state"), "idle").unwrap();
    let _watch = Watch::over(Voxtype::new(folder.clone(), "voxtype".into()), |_| true);
    thread::sleep(Duration::from_millis(300));
    let before = times_it_slept();
    thread::sleep(LONG_ENOUGH);
    assert_eq!(times_it_slept(), before);
    fs::write(folder.join("state"), "recording").unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(times_it_slept() > before);
}
