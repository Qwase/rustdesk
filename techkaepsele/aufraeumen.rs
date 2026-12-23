//! Raeumt nach dem Ende des Programms auf (techkaepsele Support).
//!
//! Der Selbstentpacker startet nach der Anwendung sich selbst noch einmal mit
//! `--aufraeumen`. Dieser zweite Prozess hat kein Fenster, wartet, bis alle
//! Prozesse aus dem Programmordner beendet sind, und loescht dann genau zwei
//! Ordner: %LOCALAPPDATA%\<name> (entpacktes Programm) und %APPDATA%\<name>
//! (Einstellungen, Protokoll). Hat eine Sitzung stattgefunden (Marke aus
//! melden.rs), loescht er auch die heruntergeladene .exe; sonst bleibt sie
//! liegen, damit ein versehentlich geschlossenes Programm wieder startet.
//!
//! Eine Sperre verhindert, dass geloescht wird, waehrend ein neuer Start gerade
//! entpackt; nach dem Warten auf die Sperre wird noch einmal geprueft.
//!
//! Wird von anpassen.py nach libs/portable/src/ kopiert.
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};
use winapi::{
    shared::minwindef::{DWORD, FALSE, MAX_PATH},
    um::{
        handleapi::{CloseHandle, INVALID_HANDLE_VALUE},
        processthreadsapi::{GetCurrentProcessId, OpenProcess, ProcessIdToSessionId},
        synchapi::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
        tlhelp32::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        winbase::{QueryFullProcessImageNameW, CREATE_NO_WINDOW, WAIT_ABANDONED, WAIT_OBJECT_0},
        winnt::{HANDLE, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

pub const ARGUMENT: &str = "--aufraeumen";
/// Fester Name, nicht aus Argumenten oder dem Dateinamen: Er bestimmt, was geloescht wird.
const NAME: &str = "techkaepsele-support";
/// Wie in melden.rs
const MARKE: &str = "sitzung.txt";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Haelt die Sperre, bis der Wert verfaellt.
pub struct Sperre(HANDLE);

pub fn sperren() -> Sperre {
    unsafe {
        let h = CreateMutexW(
            std::ptr::null_mut(),
            FALSE,
            wide(&format!("Local\\{NAME}-ablage")).as_ptr(),
        );
        if !h.is_null() {
            // Laenger als das Loeschen dauern darf; danach geht es ohne Sperre weiter.
            let r = WaitForSingleObject(h, 60_000);
            if r != WAIT_OBJECT_0 && r != WAIT_ABANDONED {
                CloseHandle(h);
                return Sperre(std::ptr::null_mut());
            }
        }
        Sperre(h)
    }
}

impl Drop for Sperre {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}

/// Den wartenden zweiten Prozess starten.
pub fn starten() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = Command::new(exe)
        .arg(ARGUMENT)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn sitzung(pid: DWORD) -> Option<DWORD> {
    let mut s = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
}

fn programmpfad(pid: DWORD) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if h.is_null() {
            return None;
        }
        let mut puffer = [0u16; 4 * MAX_PATH];
        let mut n = puffer.len() as DWORD;
        let ok = QueryFullProcessImageNameW(h, 0, puffer.as_mut_ptr(), &mut n);
        CloseHandle(h);
        (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&puffer[..n as usize])))
    }
}

fn liegt_in(pfad: &Path, ordner: &Path) -> bool {
    let klein = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    klein(pfad).starts_with(klein(ordner))
}

/// Laeuft noch etwas aus dem Programmordner? Der Dienst mit erhoehten Rechten
/// gehoert SYSTEM und verraet seinen Pfad nicht; er zaehlt, wenn er so heisst
/// und in derselben Windows-Sitzung laeuft.
fn laeuft(ordner: &Path) -> bool {
    let ich = unsafe { GetCurrentProcessId() };
    let gesucht = format!("{NAME}.exe");
    unsafe {
        let schnappschuss = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if schnappschuss == INVALID_HANDLE_VALUE {
            return true;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as DWORD;
        let mut gefunden = false;
        let mut weiter = Process32FirstW(schnappschuss, &mut e) != 0;
        while weiter {
            let ende = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&e.szExeFile[..ende]);
            let pid = e.th32ProcessID;
            if pid != ich && name.eq_ignore_ascii_case(&gesucht) {
                gefunden = match programmpfad(pid) {
                    Some(p) => liegt_in(&p, ordner),
                    None => sitzung(pid) == sitzung(ich),
                };
                if gefunden {
                    break;
                }
            }
            weiter = Process32NextW(schnappschuss, &mut e) != 0;
        }
        CloseHandle(schnappschuss);
        gefunden
    }
}

/// Der zweite Prozess: warten, dann loeschen.
pub fn nach_ende() {
    let (Some(lokal), Some(roaming)) = (dirs::data_local_dir(), dirs::config_dir()) else {
        return;
    };
    let programm = lokal.join(NAME);
    let ordner = [programm.clone(), roaming.join(NAME)];
    // Schon beim Warten merken: Sind zwei heruntergeladene Dateien offen, wartet
    // je ein Prozess, und der erste loescht die Marke mit dem Ordner.
    let marke = programm.join(MARKE);
    let mut sitzung_gelaufen = false;
    loop {
        // Dreimal hintereinander ruhig: Beim Wechsel auf erhoehte Rechte loesen
        // sich Prozesse kurz nacheinander ab.
        let mut ruhig = 0;
        while ruhig < 3 {
            sleep(Duration::from_millis(700));
            sitzung_gelaufen |= marke.exists();
            ruhig = if laeuft(&programm) { 0 } else { ruhig + 1 };
        }
        let _sperre = sperren();
        if laeuft(&programm) {
            continue;
        }
        sitzung_gelaufen |= marke.exists();
        // Windows und Virenscanner geben Dateien manchmal verzoegert frei.
        for _ in 0..40 {
            for o in &ordner {
                let _ = std::fs::remove_dir_all(o);
            }
            if !ordner.iter().any(|o| o.exists()) {
                break;
            }
            sleep(Duration::from_millis(500));
        }
        if sitzung_gelaufen {
            exe_loeschen();
        }
        return;
    }
}

/// Nur die eigene Datei mit dem erwarteten Namen, auch mit Code oder " (1)".
fn loeschbar(exe: &Path) -> bool {
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.starts_with(NAME) && name.ends_with(".exe")
}

/// Ein laufendes Programm kann sich nicht selbst loeschen; das uebernimmt die
/// Eingabeaufforderung, sobald dieser Prozess beendet ist. Der Pfad steht in
/// einer Umgebungsvariablen, damit Sonderzeichen darin nichts bewirken.
fn exe_loeschen() {
    let (Ok(exe), Some(windows)) = (std::env::current_exe(), std::env::var_os("SystemRoot")) else {
        return;
    };
    if !loeschbar(&exe) {
        return;
    }
    let system = Path::new(&windows).join("System32");
    let _ = Command::new(system.join("cmd.exe"))
        .raw_arg("/d /q /c for /l %i in (1,1,30) do if exist \"%TK_DATEI%\" (ping -n 2 127.0.0.1 >nul & del /f /q \"%TK_DATEI%\")")
        .env("TK_DATEI", &exe)
        .current_dir(&system)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_die_eigene_datei() {
        let l = |s: &str| loeschbar(Path::new(s));
        assert!(l(
            "C:\\Users\\a\\Downloads\\techkaepsele-support-K7M2QX9RTB (1).exe"
        ));
        assert!(l("C:\\Users\\a\\Downloads\\Techkaepsele-Support.exe"));
        assert!(!l("C:\\Users\\a\\Downloads\\anderes.exe"));
        assert!(!l("C:\\Users\\a\\Downloads\\techkaepsele-support.txt"));
    }

    #[test]
    fn nur_der_eigene_ordner() {
        let o = Path::new("C:\\Users\\a\\AppData\\Local\\techkaepsele-support");
        let p = |s: &str| liegt_in(Path::new(s), o);
        assert!(p(
            "c:\\users\\A\\appdata\\local\\Techkaepsele-Support\\techkaepsele-support.exe"
        ));
        assert!(!p("C:\\Users\\a\\Downloads\\techkaepsele-support.exe"));
        assert!(!p(
            "C:\\Users\\a\\AppData\\Local\\techkaepsele-support-alt\\x.exe"
        ));
    }
}
