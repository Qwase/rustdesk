//! Meldet die ID an die Support-Seite (techkaepsele Support).
//!
//! Die Support-Seite gibt der heruntergeladenen .exe einen kurzen Einmal-Code
//! in den Namen: techkaepsele-support-K7M2QX9RTB.exe. Die Signatur haengt nicht
//! am Namen und bleibt gueltig. Sobald sich das Programm am Vermittlungsserver
//! angemeldet hat, schickt es Code und ID an die Support-Seite; der Kunde muss
//! sie dann nicht abtippen. Ohne Code im Namen passiert nichts.
//!
//! Wird von anpassen.py nach src/ kopiert.
use hbb_common::{config::Config, log, tls::TlsType, tokio};
use std::{sync::Mutex, time::Duration};

const ADRESSE: &str = "https://support.quasebarth.org/m";
const NAME: &str = "techkaepsele-support-";
const CODE_LAENGE: usize = 10;
/// Diese Datei im Programmordner sagt dem Aufraeumen (aufraeumen.rs), dass eine
/// Sitzung stattgefunden hat und die .exe mit weg kann.
const MARKE: &str = "sitzung.txt";
const VERSUCHE: usize = 24;

static GEMELDET: Mutex<String> = Mutex::new(String::new());

/// Der Browser haengt bei doppelten Namen " (1)" an, das stoert nicht.
fn code_aus_name(name: &str) -> Option<String> {
    let klein = name.to_ascii_lowercase();
    let (_, rest) = klein.split_once(NAME)?;
    let code: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    (code.len() == CODE_LAENGE).then(|| code.to_ascii_uppercase())
}

/// Nach jeder bestaetigten Anmeldung am Vermittlungsserver. Aendert der Server
/// die ID, wird die neue noch einmal gemeldet.
pub fn angemeldet() {
    let Some(name) = std::env::var_os(crate::common::PORTABLE_APPNAME_RUNTIME_ENV_KEY) else {
        return;
    };
    let Some(code) = code_aus_name(&name.to_string_lossy()) else {
        return;
    };
    let id = Config::get_id();
    if id.is_empty() {
        return;
    }
    {
        let mut g = GEMELDET.lock().unwrap();
        if *g == id {
            return;
        }
        *g = id.clone();
    }
    std::thread::spawn(move || melden(code, id));
}

#[tokio::main(flavor = "current_thread")]
async fn melden(code: String, id: String) {
    let text = format!("{{\"code\":\"{code}\",\"id\":\"{id}\"}}");
    for i in 0..VERSUCHE {
        if *GEMELDET.lock().unwrap() != id {
            return;
        }
        // Zertifikate werden immer geprueft. Rustls zuerst, dann Windows selbst.
        let tls = if i % 2 == 0 {
            TlsType::Rustls
        } else {
            TlsType::NativeTls
        };
        let antwort = crate::hbbs_http::create_http_client_async(tls, false)
            .post(ADRESSE)
            .header("Content-Type", "application/json")
            .timeout(Duration::from_secs(12))
            .body(text.clone())
            .send()
            .await;
        match antwort {
            Ok(a) => {
                let status = a.status().as_u16();
                log::info!("Support-Seite: ID gemeldet, Antwort {status}");
                // 429 und 5xx gehen vorbei, alles andere aendert sich nicht mehr.
                if status != 429 && status < 500 {
                    return;
                }
            }
            Err(e) => log::warn!("Support-Seite nicht erreicht: {e:?}"),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

/// Eine Verbindung wurde angenommen.
pub fn sitzung_begonnen() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::write(exe.with_file_name(MARKE), "");
    }
}

#[cfg(test)]
mod tests {
    use super::code_aus_name;

    #[test]
    fn code_im_dateinamen() {
        let c = |s: &str| code_aus_name(s);
        let ja = Some("K7M2QX9RTB".to_owned());
        assert_eq!(c("techkaepsele-support-K7M2QX9RTB.exe"), ja);
        assert_eq!(c("Techkaepsele-Support-k7m2qx9rtb (1).exe"), ja);
        assert_eq!(c("techkaepsele-support-K7M2QX9RTB - Kopie.exe"), ja);
        assert_eq!(c("techkaepsele-support.exe"), None);
        assert_eq!(c("techkaepsele-support (1).exe"), None);
        assert_eq!(c("techkaepsele-support-K7M2QX9RT.exe"), None);
        assert_eq!(c("techkaepsele-support-K7M2QX9RTBB.exe"), None);
        assert_eq!(c("setup.exe"), None);
    }
}
