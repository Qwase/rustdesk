//! Richtet den festen Fernzugriff ein (techkaepsele Fernzugriff).
//!
//! Das Cockpit gibt der heruntergeladenen .exe einen Einmal-Code in den Namen:
//! techkaepsele-fernzugriff-K7M2QX9RTB.exe. Ein Doppelklick genuegt: Das Programm
//! prueft den Code und installiert sich als Windows-Dienst. Den Rest erledigt das
//! installierte Programm, denn nur von dem nimmt der Dienst Einstellungen an: Es
//! holt das Passwort, setzt es und meldet ID und Rechnername. Danach gilt der Code
//! nicht mehr. Das Passwort steht nie in der Datei, im Protokoll oder in einer
//! Befehlszeile.
//!
//! Wird von anpassen.py nach src/ kopiert.
use hbb_common::{bail, log, tls::TlsType, tokio, ResultType};
use std::{
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};

const ADRESSE: &str = "https://support.quasebarth.org/z";
const NAME: &str = "techkaepsele-fernzugriff";
const ARGUMENT: &str = "--einrichten";
/// Zweiter Teil, gestartet aus dem installierten Programm.
const ABSCHLUSS: &str = "abschluss";
const CODE_LAENGE: usize = 10;

fn ist_code(code: &str) -> bool {
    code.len() == CODE_LAENGE && code.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Der Browser haengt bei doppelten Namen " (1)" an, das stoert nicht.
fn code_aus_name(name: &str) -> Option<String> {
    let klein = name.to_ascii_lowercase();
    let (_, rest) = klein.split_once(&format!("{NAME}-"))?;
    let code: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    ist_code(&code).then(|| code.to_ascii_uppercase())
}

/// Liefert true, wenn dieser Start eine Einrichtung war und damit erledigt ist.
pub fn start(args: &[String]) -> bool {
    let code = if args.is_empty() {
        // Nur der Selbstentpacker setzt diese Variable; das installierte Programm
        // zeigt ganz normal sein Fenster.
        let Some(name) = std::env::var_os(crate::common::PORTABLE_APPNAME_RUNTIME_ENV_KEY) else {
            return false;
        };
        std::env::remove_var(crate::common::PORTABLE_APPNAME_RUNTIME_ENV_KEY);
        code_aus_name(&name.to_string_lossy())
    } else if args[0] == ARGUMENT {
        args.get(1).filter(|c| ist_code(c)).cloned()
    } else {
        return false;
    };
    hbb_common::init_log(false, "einrichten");
    let Some(code) = code else {
        melde("Im Dateinamen fehlt der Code. Bitte die Datei in der Kundenakte neu herunterladen und nicht umbenennen.", false);
        return true;
    };
    if !crate::platform::is_elevated(None).unwrap_or(false) {
        if args.is_empty() {
            match crate::platform::elevate(&format!("{ARGUMENT} {code}")) {
                Ok(true) => {}
                _ => melde(
                    "Ohne Administratorrechte lässt sich der Fernzugriff nicht einrichten.",
                    false,
                ),
            }
        }
        return true;
    }
    if args.get(2).map(String::as_str) != Some(ABSCHLUSS) {
        if let Err(e) = installieren(&code) {
            melde_fehler(&e);
        }
        entpacktes_loeschen();
        return true;
    }
    match abschliessen(&code) {
        Ok((id, online)) => {
            let mut text = format!("Der Fernzugriff ist eingerichtet.\n\nID: {id}\n\nDer Zugang steht jetzt in der Kundenakte.");
            if !online {
                text += "\n\nAchtung: Der Dienst erreicht rd.quasebarth.org noch nicht. Bitte ausgehend TCP 21115 bis 21117 und UDP 21116 erlauben.";
            }
            melde(&text, true);
        }
        Err(e) => melde_fehler(&e),
    }
    true
}

fn melde_fehler(e: &hbb_common::anyhow::Error) {
    melde(
        &format!("Der Fernzugriff wurde nicht fertig eingerichtet.\n\n{e}"),
        false,
    );
}

fn installieren(code: &str) -> ResultType<()> {
    // Zuerst der Code: Ist er ungueltig, bleibt der Server unveraendert.
    passwort_holen(code)?;
    log::info!("Installation beginnt");
    crate::platform::install_me("", "".to_owned(), true, false)?;
    let (_, _, _, exe) = crate::platform::get_install_info();
    if !Path::new(&exe).is_file() {
        bail!("Die Installation ist fehlgeschlagen.");
    }
    // Wartet, bis auch das Ergebnisfenster geschlossen ist.
    let ende = Command::new(&exe)
        .args([ARGUMENT, code, ABSCHLUSS])
        .status()?;
    log::info!("Abschluss beendet: {ende}");
    if !ende.success() {
        bail!("Das installierte Programm wurde unerwartet beendet ({ende}).");
    }
    Ok(())
}

fn passwort_holen(code: &str) -> ResultType<String> {
    let antwort = anfrage(&serde_json::json!({ "code": code }), 4)?;
    let passwort = serde_json::from_str::<serde_json::Value>(&antwort)
        .ok()
        .and_then(|v| v["passwort"].as_str().map(str::to_owned))
        .unwrap_or_default();
    if passwort.len() < 32 {
        bail!("Unerwartete Antwort des Cockpits.");
    }
    Ok(passwort)
}

fn abschliessen(code: &str) -> ResultType<(String, bool)> {
    let passwort = passwort_holen(code)?;
    let mut id = String::new();
    for _ in 0..90 {
        if crate::platform::is_self_service_running() {
            // Direkt vom Dienst: get_id() faellt sonst auf die Einstellungen des
            // angemeldeten Benutzers zurueck.
            if let Ok(Some(v)) = crate::ipc::get_config("id") {
                if !v.is_empty() {
                    id = v;
                    break;
                }
            }
        }
        sleep(Duration::from_secs(1));
    }
    if id.is_empty() {
        bail!("Der Dienst ist nach der Installation nicht gestartet.");
    }
    let mut gesetzt = false;
    for _ in 0..20 {
        match crate::ipc::set_permanent_password(passwort.clone()) {
            Ok(()) => {
                gesetzt = true;
                break;
            }
            Err(e) => log::warn!("Passwort noch nicht gesetzt: {e}"),
        }
        sleep(Duration::from_secs(1));
    }
    if !gesetzt {
        bail!("Das Passwort liess sich nicht setzen.");
    }
    let mut online = false;
    for _ in 0..30 {
        online = angemeldet().unwrap_or(false);
        if online {
            break;
        }
        sleep(Duration::from_secs(1));
    }
    // Der Vermittlungsserver kann die ID bei der Anmeldung aendern.
    if let Ok(Some(v)) = crate::ipc::get_config("id") {
        if !v.is_empty() {
            id = v;
        }
    }
    let rechner = std::env::var("COMPUTERNAME").unwrap_or_default();
    log::info!("Dienst laeuft, ID {id}, angemeldet: {online}");
    anfrage(
        &serde_json::json!({ "code": code, "id": id, "rechner": rechner }),
        12,
    )?;
    log::info!("Einrichtung gemeldet");
    Ok((id, online))
}

#[tokio::main(flavor = "current_thread")]
async fn angemeldet() -> ResultType<bool> {
    let mut c = crate::ipc::connect(1_000, "").await?;
    c.send(&crate::ipc::Data::OnlineStatus(None)).await?;
    Ok(matches!(
        c.next_timeout(1_000).await?,
        Some(crate::ipc::Data::OnlineStatus(Some((x, _)))) if x > 0
    ))
}

#[tokio::main(flavor = "current_thread")]
async fn anfrage(inhalt: &serde_json::Value, versuche: usize) -> ResultType<String> {
    let text = inhalt.to_string();
    let mut grund = String::new();
    for i in 0..versuche {
        // Zertifikate werden immer geprueft. Rustls zuerst, dann Windows selbst.
        let tls = if i % 2 == 0 {
            TlsType::Rustls
        } else {
            TlsType::NativeTls
        };
        let antwort = crate::hbbs_http::create_http_client_async(tls, false)
            .post(ADRESSE)
            .header("Content-Type", "application/json")
            .timeout(Duration::from_secs(15))
            .body(text.clone())
            .send()
            .await;
        match antwort {
            Ok(a) => {
                let status = a.status().as_u16();
                log::info!("Cockpit antwortet {status}");
                match status {
                    200..=299 => return Ok(a.text().await.unwrap_or_default()),
                    404 => bail!("Der Code ist abgelaufen oder schon benutzt. Bitte die Datei in der Kundenakte neu herunterladen."),
                    429 | 500..=599 => grund = format!("HTTP {status}"),
                    _ => bail!("support.quasebarth.org lehnt die Anfrage ab (HTTP {status}). Erlaubt sind nur Anschlüsse aus Deutschland."),
                }
            }
            Err(e) => {
                log::warn!("Cockpit nicht erreicht: {e:?}");
                grund = "keine Verbindung".to_owned();
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    bail!("support.quasebarth.org ist nicht erreichbar ({grund}).")
}

/// Fenster mit dem Ergebnis; im Probelauf (NO_DIALOG=Y) nur das Protokoll.
fn melde(text: &str, gut: bool) {
    use winapi::um::winuser::{
        MessageBoxW, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
    };
    log::info!("Ergebnis: {}", text.replace('\n', " "));
    if std::env::var("NO_DIALOG").unwrap_or_default() == "Y" {
        return;
    }
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let symbol = if gut {
        MB_ICONINFORMATION
    } else {
        MB_ICONWARNING
    };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide("techkäpsele Fernzugriff").as_ptr(),
            MB_OK | MB_SETFOREGROUND | symbol,
        );
    }
}

/// Genau der Ordner, in den der Selbstentpacker schreibt, sonst nichts.
fn ist_entpackt(ordner: &Path) -> bool {
    let teile: Vec<String> = ordner
        .iter()
        .rev()
        .take(3)
        .map(|t| t.to_string_lossy().to_lowercase())
        .collect();
    teile == [NAME, "local", "appdata"]
}

/// Das laufende Programm liegt selbst darin, darum loescht die Eingabeauf-
/// forderung nach dem Ende. Der Pfad steht in einer Umgebungsvariablen.
fn entpacktes_loeschen() {
    use winapi::um::winbase::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW};
    let (Ok(exe), Some(windows)) = (std::env::current_exe(), std::env::var_os("SystemRoot")) else {
        return;
    };
    let Some(ordner) = exe.parent().filter(|o| ist_entpackt(o)) else {
        return;
    };
    let system = Path::new(&windows).join("System32");
    let starten = |flags: u32| {
        Command::new(system.join("cmd.exe"))
        .raw_arg("/d /q /c for /l %i in (1,1,20) do if exist \"%TK_ORDNER%\" (ping -n 2 127.0.0.1 >nul & rd /s /q \"%TK_ORDNER%\")")
        .env("TK_ORDNER", ordner)
        .current_dir(&system)
        .creation_flags(CREATE_NO_WINDOW | flags)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    };
    // Ueber SSH gestartet, beendet Windows mit der Sitzung alles, was sie
    // gestartet hat. Das Aufraeumen loest sich davon, wo es erlaubt ist.
    let _ = starten(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| starten(0));
}
