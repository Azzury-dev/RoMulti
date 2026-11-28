//! Named objects that keep Roblox from closing the other clients.
//!
//! How Roblox enforces a single instance (2016 source code made public, consistent with what is
//! observed in 2026: a `ROBLOX_singletonEvent` event and a `ROBLOX_singletonMutex` mutex exist as
//! long as a client is running):
//!   1. `CreateEvent("ROBLOX_singletonEvent")`. If that call fails, the client skips the whole
//!      single-instance logic and starts normally.
//!   2. `CreateMutex("ROBLOX_singletonMutex", owner)`, then it signals the event (which closes the
//!      previous client) until it obtains the mutex.
//!   3. Once it owns the mutex, it waits on the event and closes itself when a newer client
//!      signals it.
//!
//! RoMulti creates those names in ITS own process, before Roblox starts:
//!   - `ROBLOX_singletonEvent` as a *mutex*: Roblox's `CreateEvent` then fails with
//!     `ERROR_INVALID_HANDLE` (an object of a different type already carries that name), so step 1
//!     is skipped. Creating an *event* with that name would achieve nothing: Roblox would simply
//!     open it.
//!   - `ROBLOX_singletonMutex`, held, as a second line of defense: no client can obtain the mutex,
//!     so none reaches step 3.
//!
//! Nothing is done inside the Roblox process itself. Whether current clients still behave as they
//! did in 2016 is exactly what the step 1 test verifies.
//!
//! Important Windows detail: mutex ownership belongs to a *thread*. If that thread exits, the
//! mutex becomes "abandoned" and another process can take it. Every handle is therefore created,
//! held and closed by a dedicated thread that lives as long as the app.

use std::sync::mpsc;
use std::thread;

use serde::Serialize;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_INVALID_HANDLE, GetLastError, HANDLE,
};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, ReleaseMutex};
use windows::core::HSTRING;

use crate::settings::{ObjectKind, SingletonObject};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ObjectState {
    /// Not attempted yet (a Roblox client was already running at startup).
    Pending,
    /// Created and held by RoMulti.
    Held,
    /// Created successfully but released, because another object in the list could not be taken.
    Free,
    /// The name already exists with the same type: someone created it before us.
    AlreadyExists,
    /// The name already exists with a different object type (e.g. the event a Roblox client made).
    TakenByOtherType,
    /// Another Win32 error (see `error_code`).
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectReport {
    pub name: String,
    pub kind: ObjectKind,
    pub state: ObjectState,
    pub error_code: Option<u32>,
}

impl ObjectReport {
    pub fn new(object: &SingletonObject, state: ObjectState) -> Self {
        Self {
            name: object.name.clone(),
            kind: object.kind,
            state,
            error_code: None,
        }
    }
}

enum Command {
    Claim(Vec<SingletonObject>, mpsc::Sender<Vec<ObjectReport>>),
    #[cfg_attr(not(test), allow(dead_code))]
    Release(mpsc::Sender<()>),
}

/// Access to the thread that owns the named objects.
pub struct SingletonHolder {
    tx: mpsc::Sender<Command>,
}

impl SingletonHolder {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("singleton-holder".into())
            .spawn(move || holder_thread(rx))
            .expect("could not start the singleton-holder thread");
        Self { tx }
    }

    /// Tries to create and hold every object. All or nothing: if a single one fails, the ones
    /// already created are released. A no-op when the objects are already held.
    pub fn claim(&self, objects: &[SingletonObject]) -> Vec<ObjectReport> {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(Command::Claim(objects.to_vec(), reply_tx))
            .is_err()
        {
            return Vec::new();
        }
        reply_rx.recv().unwrap_or_default()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn release(&self) {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self.tx.send(Command::Release(reply_tx)).is_ok() {
            let _ = reply_rx.recv();
        }
    }
}

/// A held object. Its `Drop` must run on the owning thread (see the module header).
struct HeldObject {
    handle: HANDLE,
    object: SingletonObject,
}

impl Drop for HeldObject {
    fn drop(&mut self) {
        // SAFETY: a valid handle created by this thread, which also owns the mutex.
        unsafe {
            if self.object.kind == ObjectKind::Mutex {
                let _ = ReleaseMutex(self.handle);
            }
            let _ = CloseHandle(self.handle);
        }
    }
}

fn holder_thread(rx: mpsc::Receiver<Command>) {
    let mut held: Vec<HeldObject> = Vec::new();

    while let Ok(command) = rx.recv() {
        match command {
            Command::Claim(objects, reply) => {
                if !held.is_empty() {
                    let reports = held
                        .iter()
                        .map(|h| ObjectReport::new(&h.object, ObjectState::Held))
                        .collect();
                    let _ = reply.send(reports);
                    continue;
                }

                let mut reports = Vec::with_capacity(objects.len());
                for object in objects {
                    match create(&object) {
                        Ok(handle) => {
                            reports.push(ObjectReport::new(&object, ObjectState::Held));
                            held.push(HeldObject { handle, object });
                        }
                        Err((state, code)) => reports.push(ObjectReport {
                            error_code: code,
                            ..ObjectReport::new(&object, state)
                        }),
                    }
                }

                if reports.iter().any(|r| r.state != ObjectState::Held) {
                    held.clear();
                    for report in &mut reports {
                        if report.state == ObjectState::Held {
                            report.state = ObjectState::Free;
                        }
                    }
                }
                let _ = reply.send(reports);
            }
            Command::Release(reply) => {
                held.clear();
                let _ = reply.send(());
            }
        }
    }
}

/// Creates the object. Fails when it already existed: we only ever want to hold objects we made.
fn create(object: &SingletonObject) -> Result<HANDLE, (ObjectState, Option<u32>)> {
    let name = HSTRING::from(object.name.as_str());

    // SAFETY: `name` lives for the duration of the call; no security attributes (the user's
    // default). A mutex is created as its owner, so no Roblox client can obtain it; an event is
    // created manual-reset and non-signaled.
    let result = unsafe {
        match object.kind {
            ObjectKind::Mutex => CreateMutexW(None, true, &name),
            ObjectKind::Event => CreateEventW(None, true, false, &name),
        }
    };
    // Must be read right after the call: on success it tells whether the object already existed.
    // SAFETY: no precondition.
    let last_error = unsafe { GetLastError() };

    match result {
        Ok(handle) if last_error == ERROR_ALREADY_EXISTS => {
            // We got a handle to someone else's object: close it immediately.
            // SAFETY: a valid handle returned above.
            unsafe {
                let _ = CloseHandle(handle);
            }
            Err((ObjectState::AlreadyExists, None))
        }
        Ok(handle) => Ok(handle),
        Err(e) if e.code() == ERROR_INVALID_HANDLE.to_hresult() => {
            Err((ObjectState::TakenByOtherType, None))
        }
        Err(e) => Err((ObjectState::Failed, Some(e.code().0 as u32 & 0xFFFF))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Unique names, so Roblox's real objects are never touched during the tests.
    fn unique(tag: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        format!("RoMultiTest_{}_{nanos}_{tag}", std::process::id())
    }

    fn mutex(name: &str) -> SingletonObject {
        SingletonObject {
            name: name.into(),
            kind: ObjectKind::Mutex,
        }
    }

    fn event(name: &str) -> SingletonObject {
        SingletonObject {
            name: name.into(),
            kind: ObjectKind::Event,
        }
    }

    fn states(reports: &[ObjectReport]) -> Vec<ObjectState> {
        reports.iter().map(|r| r.state).collect()
    }

    #[test]
    fn claims_then_second_holder_sees_already_exists() {
        let objects = vec![mutex(&unique("m")), mutex(&unique("e"))];
        let first = SingletonHolder::spawn();
        assert_eq!(states(&first.claim(&objects)), [ObjectState::Held; 2]);

        let second = SingletonHolder::spawn();
        assert_eq!(
            states(&second.claim(&objects)),
            [ObjectState::AlreadyExists; 2]
        );

        first.release();
        assert_eq!(states(&second.claim(&objects)), [ObjectState::Held; 2]);
    }

    #[test]
    fn claiming_twice_is_a_no_op() {
        let objects = vec![mutex(&unique("m"))];
        let holder = SingletonHolder::spawn();
        assert_eq!(states(&holder.claim(&objects)), [ObjectState::Held]);
        assert_eq!(states(&holder.claim(&objects)), [ObjectState::Held]);
    }

    /// The mechanism RoMulti relies on: a mutex carrying the name expected for an event makes the
    /// event's creation fail.
    #[test]
    fn mutex_squatting_an_event_name_blocks_event_creation() {
        let name = unique("squat");
        let holder = SingletonHolder::spawn();
        assert_eq!(states(&holder.claim(&[mutex(&name)])), [ObjectState::Held]);

        let other = SingletonHolder::spawn();
        assert_eq!(
            states(&other.claim(&[event(&name)])),
            [ObjectState::TakenByOtherType]
        );
    }

    #[test]
    fn partial_failure_releases_everything() {
        let taken = unique("taken");
        let blocker = SingletonHolder::spawn();
        blocker.claim(&[mutex(&taken)]);

        let free_name = unique("free");
        let holder = SingletonHolder::spawn();
        let reports = holder.claim(&[mutex(&free_name), mutex(&taken)]);
        assert_eq!(
            states(&reports),
            [ObjectState::Free, ObjectState::AlreadyExists]
        );

        let third = SingletonHolder::spawn();
        assert_eq!(
            states(&third.claim(&[mutex(&free_name)])),
            [ObjectState::Held]
        );
    }
}
