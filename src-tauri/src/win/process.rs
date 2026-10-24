//! Liste des process, lecture de leur ligne de commande, et lancement d'un client.
//!
//! Lecture : `OpenProcess` n'est appelé qu'avec `PROCESS_QUERY_LIMITED_INFORMATION`, le droit
//! minimal que Windows accorde même pour les process protégés (c'est ce qu'utilise la colonne
//! « Ligne de commande » du Gestionnaire des tâches). Aucun accès mémoire, aucune injection.

use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows::Win32::Foundation::{CloseHandle, UNICODE_STRING};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    CreateProcessW, OpenProcess, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::core::{PCWSTR, PWSTR};
use zeroize::Zeroize;

use super::OwnedHandle;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("lancement du client impossible (erreur Windows {0})")]
pub struct LaunchError(pub u32);

/// Lance `exe` avec l'URI `roblox-player:` en argument, et renvoie le PID du client.
///
/// `uri` contient le ticket d'authentification (secret) : il ne doit jamais être journalisé.
/// Notre copie de la ligne de commande est effacée après l'appel.
pub fn launch_player(exe: &Path, uri: &str) -> Result<u32, LaunchError> {
    // Ligne de commande : `"<exe>" <uri>` (comme le gestionnaire de protocole avec %1).
    let mut command_line: Vec<u16> = format!("\"{}\" {uri}", exe.display())
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let application: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();

    // SAFETY : `application` et `command_line` sont valides, terminés par un zéro, et vivent
    // pendant l'appel ; `command_line` est mutable comme l'exige CreateProcessW.
    let result = unsafe {
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            PCWSTR::null(),
            &startup,
            &mut info,
        )
    };

    // La ligne de commande contient le ticket : on efface notre copie sans attendre.
    command_line.zeroize();

    match result {
        Ok(()) => {
            // On n'a pas besoin des handles du nouveau process.
            // SAFETY : handles valides renvoyés par CreateProcessW, fermés une seule fois.
            unsafe {
                let _ = CloseHandle(info.hProcess);
                let _ = CloseHandle(info.hThread);
            }
            Ok(info.dwProcessId)
        }
        Err(e) => Err(LaunchError(e.code().0 as u32 & 0xFFFF)),
    }
}

/// PIDs des process dont l'exécutable s'appelle `exe_name` (comparaison insensible à la casse).
pub fn pids_by_exe(exe_name: &str) -> Vec<u32> {
    // SAFETY : aucune précondition ; le handle est fermé par OwnedHandle.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let snapshot = OwnedHandle(snapshot);

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut pids = Vec::new();

    // SAFETY : `entry` est initialisé avec la bonne taille, comme l'exige l'API.
    let mut ok = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if exe.eq_ignore_ascii_case(exe_name) {
            pids.push(entry.th32ProcessID);
        }
        // SAFETY : idem.
        ok = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    pids
}

/// Ligne de commande d'un process, ou `None` si Windows refuse ou si le process a disparu.
pub fn command_line(pid: u32) -> Option<String> {
    // SAFETY : droit de lecture minimal ; handle fermé par OwnedHandle.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let handle = OwnedHandle(handle);

    // Premier appel : Windows indique la taille nécessaire (l'échec est attendu).
    let mut needed = 0u32;
    // SAFETY : buffer nul de taille 0, seul `needed` est écrit.
    let _ = unsafe {
        NtQueryInformationProcess(
            handle.0,
            ProcessCommandLineInformation,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    if (needed as usize) < size_of::<UNICODE_STRING>() {
        return None;
    }

    // Buffer de u64 pour respecter l'alignement de UNICODE_STRING (qui contient un pointeur).
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    let byte_len = buffer.len() * 8;
    // SAFETY : le buffer fait au moins `needed` octets et reste en vie jusqu'à la fin.
    let status = unsafe {
        NtQueryInformationProcess(
            handle.0,
            ProcessCommandLineInformation,
            buffer.as_mut_ptr().cast(),
            byte_len as u32,
            &mut needed,
        )
    };
    if status.is_err() {
        return None;
    }

    // Windows écrit un UNICODE_STRING en tête, dont `Buffer` pointe plus loin dans NOTRE buffer.
    // SAFETY : buffer aligné et assez grand pour un UNICODE_STRING (vérifié plus haut).
    let header = unsafe { &*(buffer.as_ptr() as *const UNICODE_STRING) };
    let text_start = header.Buffer.0 as usize;
    let text_len = header.Length as usize; // en octets
    let buffer_start = buffer.as_ptr() as usize;
    let buffer_end = buffer_start + byte_len;
    if header.Buffer.is_null()
        || text_start < buffer_start
        || text_start + text_len > buffer_end
        || !text_start.is_multiple_of(2)
    {
        return None;
    }
    // SAFETY : plage vérifiée ci-dessus, entièrement dans `buffer`, alignée sur u16.
    let text = unsafe { std::slice::from_raw_parts(header.Buffer.0, text_len / 2) };
    Some(String::from_utf16_lossy(text))
}

/// Vrai si la ligne de commande correspond au démarrage automatique de Roblox en arrière-plan.
pub fn is_tray_launch(command_line: &str) -> bool {
    command_line
        .split_whitespace()
        .any(|arg| arg.eq_ignore_ascii_case("--launch-to-tray"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_tray_launch() {
        assert!(is_tray_launch(
            r#""C:\Users\x\AppData\Local\Roblox\Versions\version-9ac8595712b447a7\RobloxPlayerBeta.exe" --launch-to-tray"#
        ));
        assert!(is_tray_launch("RobloxPlayerBeta.exe --LAUNCH-TO-TRAY"));
    }

    #[test]
    fn normal_launch_is_not_tray() {
        assert!(!is_tray_launch(
            r#""C:\Roblox\RobloxPlayerBeta.exe" roblox-player:1+launchmode:play"#
        ));
        assert!(!is_tray_launch(
            r#""C:\launch-to-tray\RobloxPlayerBeta.exe""#
        ));
    }

    #[test]
    fn finds_own_process_and_reads_its_command_line() {
        let exe = std::env::current_exe().unwrap();
        let exe_name = exe.file_name().unwrap().to_str().unwrap();
        let pids = pids_by_exe(exe_name);
        assert!(pids.contains(&std::process::id()));

        let line = command_line(std::process::id()).expect("ligne de commande lisible");
        assert!(line.to_lowercase().contains(&exe_name.to_lowercase()));
    }

    #[test]
    fn unknown_exe_gives_no_pid() {
        assert!(pids_by_exe("romulti-no-such-process.exe").is_empty());
    }
}
