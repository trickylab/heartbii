use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[test]
#[ignore = "sets and clears the real lid flag; run with `cargo test -- --ignored`, lid open, heartbii quit"]
fn sigterm_does_not_stop_guard_and_eof_releases_it() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_heartbii"))
        .args(["lid", "hold"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();

    thread::sleep(Duration::from_secs(1));
    let status = Command::new("/bin/kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    thread::sleep(Duration::from_secs(1));
    assert!(child.try_wait().unwrap().is_none());

    drop(stdin);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(0));
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("guard did not exit within 3 seconds after stdin EOF");
        }
        thread::sleep(Duration::from_millis(50));
    }
}
