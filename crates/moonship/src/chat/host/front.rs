//! parity (0.29): the agent's own program in the chat's own Terminal form,
//! where no shell is there to bring it back with `fg`. Ctrl-Z stops it
//! there as anywhere: the chat, its parent, sees it stopped and goes on
//! with it at once, as `fg` does, the Terminal given back to it first. It
//! redraws itself as after `fg`, and nothing is said for it. The same for
//! every agent's.

use crate::sys;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A thread that waits for the program in front to stop or end. Once this
/// is dropped, as the chat takes the Terminal back, it does nothing more.
pub(super) struct Keeping {
    front: Arc<Mutex<bool>>,
}

impl Keeping {
    pub(super) fn of(pid: u32) -> Keeping {
        let front = Arc::new(Mutex::new(true));
        let still = Arc::clone(&front);
        let pid = pid as sys::Pid;
        let _ = std::thread::Builder::new().name("chat-front".into()).spawn(move || {
            while sys::wait_stopped(pid) {
                // Never once the chat has the Terminal again: the lock keeps
                // it from taking it back meanwhile.
                let Ok(front) = still.lock() else { return };
                if !*front || sys::bring_back(0, pid).is_err() {
                    return;
                }
                drop(front);
                // One that stops again at once is not gone on with more
                // often than this.
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        Keeping { front }
    }
}

impl Drop for Keeping {
    fn drop(&mut self) {
        if let Ok(mut front) = self.front.lock() {
            *front = false;
        }
    }
}
