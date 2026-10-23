//! Tout le code spécifique à Windows (et tout le code `unsafe`) vit ici.

pub mod dpapi;
pub mod process;
pub mod registry;
pub mod singleton;

use windows::Win32::Foundation::{CloseHandle, HANDLE};

/// Handle fermé automatiquement à la fin du scope.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY : le handle a été obtenu par un appel Win32 réussi et n'est fermé qu'ici.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
