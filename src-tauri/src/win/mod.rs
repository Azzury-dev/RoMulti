//! All the Windows-specific code (and all the `unsafe` code) lives here.

pub mod dpapi;
pub mod process;
pub mod registry;
pub mod singleton;
pub mod version;
pub mod window;

use windows::Win32::Foundation::{CloseHandle, HANDLE};

/// A handle closed automatically at the end of the scope.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful Win32 call and is only closed here.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
