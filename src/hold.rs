use crate::types::Decision;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub struct Hold {
    guard_command: Command,
    /// Writes the lid flag: `true` sets it, `false` gives it back.
    lid: Box<dyn Fn(bool) -> Result<(), String>>,
    caffeinate: Option<(Child, bool)>,
    guard: Option<(Child, ChildStdin)>,
    /// True from the start of a guard until a clear of the lid flag succeeded.
    flag_set: bool,
}

impl Hold {
    pub fn new(mut guard: Command, lid: impl Fn(bool) -> Result<(), String> + 'static) -> Hold {
        guard.stdin(Stdio::piped()).stdout(Stdio::null());
        Hold {
            guard_command: guard,
            lid: Box::new(lid),
            caffeinate: None,
            guard: None,
            flag_set: false,
        }
    }

    /// Brings the children in line with `d`. `Err` names what could not be held or released.
    pub fn apply(&mut self, d: &Decision) -> Result<(), String> {
        let idle = self.apply_caffeinate(d);
        let lid = self.apply_guard(d.awake && d.lid);
        idle.and(lid)
    }

    fn apply_caffeinate(&mut self, d: &Decision) -> Result<(), String> {
        if !d.awake {
            if let Some((mut child, _)) = self.caffeinate.take() {
                stop_kill(&mut child);
            }
            return Ok(());
        }
        let running = match self.caffeinate.as_mut() {
            Some((child, display)) => matches!(child.try_wait(), Ok(None)) && *display == d.display,
            None => false,
        };
        if running {
            return Ok(());
        }
        let mut cmd = Command::new("/usr/bin/caffeinate");
        cmd.arg("-i").arg("-w").arg(std::process::id().to_string());
        if d.display {
            cmd.arg("-d");
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // The new one starts before the old one stops, so the hold has no gap.
        let child = cmd
            .spawn()
            .map_err(|e| format!("caffeinate did not start: {e}"))?;
        if let Some((mut old, _)) = self.caffeinate.replace((child, d.display)) {
            stop_kill(&mut old);
        }
        Ok(())
    }

    fn apply_guard(&mut self, wanted: bool) -> Result<(), String> {
        if wanted {
            let alive = matches!(
                self.guard.as_mut().map(|(child, _)| child.try_wait()),
                Some(Ok(None))
            );
            if !alive {
                // The guard comes first: it is what clears the flag when this app is killed.
                let mut child = self
                    .guard_command
                    .spawn()
                    .map_err(|e| format!("lid guard did not start: {e}"))?;
                self.flag_set = true;
                let Some(stdin) = child.stdin.take() else {
                    stop_kill(&mut child);
                    return Err("lid guard has no input pipe".into());
                };
                self.guard = Some((child, stdin));
            }
            // The guard repeats this each second. Done here too, a refusal shows in the menu.
            return (self.lid)(true).map_err(|e| format!("lid flag refused: {e}"));
        }
        if let Some((mut child, stdin)) = self.guard.take() {
            // End of input tells the guard to clear the flag and exit. Never kill it first.
            drop(stdin);
            let deadline = Instant::now() + Duration::from_secs(2);
            while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            stop_kill(&mut child);
        }
        // Cleared from here too: a guard that died or hung has not done it. Retried until it works.
        if self.flag_set {
            (self.lid)(false).map_err(|e| format!("lid flag not cleared: {e}"))?;
            self.flag_set = false;
        }
        Ok(())
    }

    #[cfg(test)]
    fn child_pids(&self) -> (u32, u32) {
        (
            self.caffeinate.as_ref().map_or(0, |(c, _)| c.id()),
            self.guard.as_ref().map_or(0, |(c, _)| c.id()),
        )
    }

    #[cfg(test)]
    fn caffeinate_args(&self) -> Vec<String> {
        let pid = self.child_pids().0.to_string();
        let out = Command::new("/bin/ps")
            .args(["-o", "args=", "-p", &pid])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(String::from)
            .collect()
    }
}

fn stop_kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some((mut child, _)) = self.caffeinate.take() {
            stop_kill(&mut child);
        }
        let _ = self.apply_guard(false);
    }
}

#[cfg(test)]
mod tests {
    use super::Hold;
    use crate::types::Decision;
    use std::cell::RefCell;
    use std::process::Command;
    use std::rc::Rc;
    use std::thread;
    use std::time::{Duration, Instant};

    /// Every value written to the lid flag, in order.
    type Writes = Rc<RefCell<Vec<bool>>>;

    fn decision(awake: bool, lid: bool, display: bool) -> Decision {
        Decision {
            awake,
            lid,
            display,
            status: String::new(),
        }
    }

    fn alive(pid: u32) -> bool {
        Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    }

    fn gone(pid: u32) {
        let until = Instant::now() + Duration::from_secs(3);
        while alive(pid) && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!alive(pid), "process {pid} still alive");
    }

    fn kill(pid: u32) {
        Command::new("/bin/kill")
            .args(["-9", &pid.to_string()])
            .status()
            .unwrap();
        thread::sleep(Duration::from_millis(50));
    }

    /// A hold with a stand-in lid flag, so no test writes the real one.
    fn hold_with(guard: &str) -> (Hold, Writes) {
        let writes = Writes::default();
        let seen = writes.clone();
        let hold = Hold::new(Command::new(guard), move |on| {
            seen.borrow_mut().push(on);
            Ok(())
        });
        (hold, writes)
    }

    /// `cat` exits at the end of its input, like the real guard.
    fn hold() -> (Hold, Writes) {
        hold_with("/bin/cat")
    }

    #[test]
    fn starts_children_and_caffeinate_has_required_arguments() {
        let (mut h, _) = hold();
        h.apply(&decision(true, true, false)).unwrap();
        let (c, g) = h.child_pids();
        assert!(alive(c) && alive(g));
        let args = h.caffeinate_args();
        for required in ["-i", "-w", &std::process::id().to_string()] {
            assert!(args.iter().any(|a| a == required));
        }
    }

    #[test]
    fn unchanged_decision_keeps_children() {
        let (mut h, _) = hold();
        let d = decision(true, true, false);
        h.apply(&d).unwrap();
        let pids = h.child_pids();
        h.apply(&d).unwrap();
        assert_eq!(h.child_pids(), pids);
    }

    #[test]
    fn stopping_lid_only_stops_guard() {
        let (mut h, _) = hold();
        h.apply(&decision(true, true, false)).unwrap();
        let (c, g) = h.child_pids();
        h.apply(&decision(true, false, false)).unwrap();
        gone(g);
        assert_eq!(h.child_pids().0, c);
    }

    #[test]
    fn display_change_replaces_caffeinate() {
        let (mut h, _) = hold();
        h.apply(&decision(true, false, false)).unwrap();
        let old = h.child_pids().0;
        h.apply(&decision(true, false, true)).unwrap();
        let new = h.child_pids().0;
        assert_ne!(old, new);
        assert!(alive(new));
        gone(old);
    }

    #[test]
    fn asleep_stops_both() {
        let (mut h, _) = hold();
        h.apply(&decision(true, true, false)).unwrap();
        let (c, g) = h.child_pids();
        h.apply(&decision(false, true, false)).unwrap();
        gone(c);
        gone(g);
    }

    #[test]
    fn dead_caffeinate_restarts() {
        let (mut h, _) = hold();
        h.apply(&decision(true, false, false)).unwrap();
        let old = h.child_pids().0;
        kill(old);
        h.apply(&decision(true, false, false)).unwrap();
        assert_ne!(old, h.child_pids().0);
        assert!(alive(h.child_pids().0));
    }

    #[test]
    fn dead_guard_restarts() {
        let (mut h, _) = hold();
        h.apply(&decision(true, true, false)).unwrap();
        let old = h.child_pids().1;
        kill(old);
        h.apply(&decision(true, true, false)).unwrap();
        assert_ne!(old, h.child_pids().1);
        assert!(alive(h.child_pids().1));
    }

    #[test]
    fn drop_stops_both() {
        let (c, g) = {
            let (mut h, _) = hold();
            h.apply(&decision(true, true, false)).unwrap();
            h.child_pids()
        };
        gone(c);
        gone(g);
    }

    #[test]
    fn lid_flag_is_written_only_while_the_guard_runs() {
        let (mut h, writes) = hold();
        h.apply(&decision(true, false, false)).unwrap();
        assert!(writes.borrow().is_empty());
        h.apply(&decision(true, true, false)).unwrap();
        assert_eq!(*writes.borrow(), [true]);
        h.apply(&decision(true, false, false)).unwrap();
        assert_eq!(*writes.borrow(), [true, false]);
    }

    #[test]
    fn killed_guard_still_gets_the_flag_cleared() {
        let (mut h, writes) = hold();
        h.apply(&decision(true, true, false)).unwrap();
        kill(h.child_pids().1);
        h.apply(&decision(false, false, false)).unwrap();
        assert_eq!(writes.borrow().last(), Some(&false));
    }

    #[test]
    fn drop_clears_the_flag() {
        let (mut h, writes) = hold();
        h.apply(&decision(true, true, false)).unwrap();
        drop(h);
        assert_eq!(writes.borrow().last(), Some(&false));
    }

    #[test]
    fn refused_lid_flag_is_reported() {
        let mut h = Hold::new(Command::new("/bin/cat"), |_| Err("refused".into()));
        let problem = h.apply(&decision(true, true, false)).unwrap_err();
        assert!(problem.contains("refused"), "{problem}");
    }

    #[test]
    fn missing_guard_is_reported_and_the_flag_stays_untouched() {
        let (mut h, writes) = hold_with("/nonexistent/x");
        let problem = h.apply(&decision(true, true, false)).unwrap_err();
        assert!(problem.contains("lid guard"), "{problem}");
        // Nothing would clear the flag after a crash, so it must not be set.
        assert!(writes.borrow().is_empty());
        assert!(alive(h.child_pids().0));
    }
}
