//! The renderer's process, started and ended away from the window's thread. Windows can take seconds to start a program it has not
//! run for a while (3.5 s on one machine: it is read from disk and scanned first), and the window stood still that long.
use super::times;
use std::{
    io::Write,
    process::{Child, ChildStdout, Command},
    sync::{Arc, Mutex, mpsc::Receiver},
};

enum State {
    /// Asked for, and not there yet; whether it is to have full time once it is.
    Coming(bool),
    Up(Child),
    /// It could not be started: why.
    Never(String),
    /// Nobody wants it any more.
    Gone,
}
pub(super) struct Proc(Arc<Mutex<State>>);

/// Windows gives a renderer working out of sight the time others leave, and full time again once it is on show.
#[cfg(windows)]
fn pace_of(child: &Child, full: bool) {
    use std::os::windows::io::AsRawHandle;
    unsafe extern "system" {
        fn SetPriorityClass(process: *mut std::ffi::c_void, class: u32) -> i32;
    }
    // SAFETY: the handle is the child's own, open while `child` is; NORMAL_PRIORITY_CLASS or BELOW_NORMAL_PRIORITY_CLASS.
    unsafe { SetPriorityClass(child.as_raw_handle() as _, if full { 0x20 } else { 0x4000 }) };
}
#[cfg(not(windows))]
fn pace_of(_: &Child, _: bool) {}

impl Proc {
    /// Starts `cmd`, whose stdin and stdout are pipes. `commands` go to it in order, also those sent before it was there. `up` is called
    /// once it is, and `read` with what it says, on a thread of its own.
    pub(super) fn start(
        mut cmd: Command,
        quiet: bool,
        commands: Receiver<String>,
        up: impl FnOnce() + Send + 'static,
        read: impl FnOnce(ChildStdout) + Send + 'static,
    ) -> Self {
        let state = Arc::new(Mutex::new(State::Coming(!quiet)));
        let own = state.clone();
        // On Linux the child ends with the thread that started it (PR_SET_PDEATHSIG): this one stays for as long as it takes commands.
        std::thread::spawn(move || {
            let made = crate::launch::spawn_helper(&mut cmd);
            let mut at = own.lock().unwrap();
            let mut child = match made {
                Ok(child) => child,
                Err(why) => {
                    if !matches!(*at, State::Gone) {
                        *at = State::Never(why.to_string());
                    }
                    return;
                }
            };
            let State::Coming(full) = *at else {
                drop(at);
                let _ = child.kill();
                let _ = child.wait();
                return;
            };
            if !full {
                pace_of(&child, false);
            }
            let mut pipe = child.stdin.take().expect("piped stdin");
            let output = child.stdout.take().expect("piped stdout");
            *at = State::Up(child);
            drop(at);
            up();
            std::thread::spawn(move || read(output));
            let mut open = true;
            for cmd in commands {
                open = open && pipe.write_all(cmd.as_bytes()).is_ok();
            }
        });
        Self(state)
    }
    pub(super) fn id(&self) -> Option<u32> {
        match &*self.0.lock().unwrap() {
            State::Up(child) => Some(child.id()),
            _ => None,
        }
    }
    /// How it ended, or why it never started; none while it runs or is on its way.
    pub(super) fn ended(&self) -> Option<String> {
        match &mut *self.0.lock().unwrap() {
            State::Coming(_) => None,
            State::Up(child) => match child.try_wait() {
                Ok(None) => None,
                state => Some(format!("{state:?}")), // i18n-ok: log
            },
            State::Never(why) => Some(why.clone()),
            State::Gone => Some(String::new()),
        }
    }
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub(super) fn hurry(&self) {
        match &mut *self.0.lock().unwrap() {
            State::Coming(full) => *full = true,
            State::Up(child) => pace_of(child, true),
            _ => {}
        }
    }
    /// Ends it without waiting: a graphics card's driver takes its time to let a program go.
    pub(super) fn end(&self) {
        let was = std::mem::replace(&mut *self.0.lock().unwrap(), State::Gone);
        if let State::Up(mut child) = was {
            let _ = child.kill();
            std::thread::spawn(move || {
                let _ = child.wait();
                times("renderer ended"); // i18n-ok: log
            });
        }
    }
}
impl Drop for Proc {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use std::{io::Read, process::Stdio, sync::mpsc, time::Duration};

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh"); // i18n-ok: test
        cmd.args(["-c", script]).stdin(Stdio::piped()).stdout(Stdio::piped());
        cmd
    }
    fn until(what: impl Fn() -> bool) {
        for _ in 0..500 {
            if what() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("it never came");
    }

    #[test]
    fn what_was_said_before_it_was_there_arrives_in_order() {
        let (tell, rx) = mpsc::channel();
        let (heard, said) = mpsc::channel();
        tell.send("size 1 2\n".to_owned()).unwrap(); // i18n-ok: test
        tell.send("load a\n".to_owned()).unwrap(); // i18n-ok: test
        let p = Proc::start(sh("read a; read b; echo \"$a,$b\""), false, rx, || {}, move |mut out| { // i18n-ok: test
            let mut text = String::new();
            out.read_to_string(&mut text).unwrap();
            heard.send(text).unwrap();
        });
        assert_eq!(said.recv_timeout(Duration::from_secs(5)).unwrap(), "size 1 2,load a\n"); // i18n-ok: test
        until(|| p.ended().is_some());
    }

    #[test]
    fn a_program_that_is_not_there_is_said_later_and_not_waited_for() {
        let (_tell, rx) = mpsc::channel();
        let mut cmd = Command::new("/nonexistent/renderer"); // i18n-ok: test
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
        let p = Proc::start(cmd, false, rx, || panic!("it is not up"), |_| {});
        until(|| p.ended().is_some());
        assert_eq!(p.id(), None);
    }

    #[test]
    fn one_nobody_wants_any_more_does_not_stay() {
        let (_tell, rx) = mpsc::channel();
        let (heard, closed) = mpsc::channel();
        let p = Proc::start(sh("exec sleep 60"), true, rx, || {}, move |mut out| { // i18n-ok: test
            let _ = out.read_to_end(&mut Vec::new());
            heard.send(()).unwrap();
        });
        until(|| p.id().is_some());
        drop(p);
        closed.recv_timeout(Duration::from_secs(5)).expect("its pipe closes with it");
    }
}
