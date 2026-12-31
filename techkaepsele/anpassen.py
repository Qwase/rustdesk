#!/usr/bin/env python3
"""Passt den RustDesk-Quellcode fuer "techkaepsele Support" an.

Mit VARIANTE=fernzugriff entsteht stattdessen "techkaepsele Fernzugriff": fester
Zugang als Windows-Dienst mit Passwort (fernzugriff.json, einrichten.rs).

Laeuft im Build (.github/workflows/techkaepsele.yml) auf einem frischen
Checkout. Die Upstream-Dateien im Repo bleiben unveraendert, damit sich der
Fork konfliktfrei abgleichen laesst. Jede Stelle muss genau so oft vorkommen
wie erwartet -- aendert Upstream etwas, bricht der Build hier ab, statt
still einen Client mit falschem Server zu bauen.
"""
import json
import os
import shutil
from pathlib import Path

HIER = Path(__file__).resolve().parent
WURZEL = HIER.parent
VARIANTE = os.environ.get('VARIANTE') or 'support'
if VARIANTE not in ('support', 'fernzugriff'):
    raise SystemExit(f'Unbekannte Variante: {VARIANTE}')
FEST = VARIANTE == 'fernzugriff'
CLIENT = json.loads((HIER / ('fernzugriff.json' if FEST else 'client.json')).read_text(encoding='utf-8'))
SERVER = CLIENT['override-settings']['custom-rendezvous-server']
SCHLUESSEL = CLIENT['override-settings']['key']
ANZEIGE = 'techkäpsele Fernzugriff' if FEST else 'techkäpsele Support'
EXE = f"{CLIENT['app-name']}.exe"


def ersetze(datei: str, alt: str, neu: str, anzahl: int = 1) -> None:
    p = WURZEL / datei
    text = p.read_bytes().decode('utf-8').replace('\r\n', '\n')
    gefunden = text.count(alt)
    if gefunden != anzahl:
        raise SystemExit(f'{datei}: {gefunden} statt {anzahl} Treffer fuer:\n{alt}')
    p.write_bytes(text.replace(alt, neu).encode('utf-8'))
    print(f'{datei}: {anzahl}x angepasst')


# 1. Server und Schluessel, auch als Rueckfall: der Client soll nie einen
#    fremden Server ansprechen.
K = 'libs/hbb_common/src/config.rs'
ersetze(K, '&["rs-ny.rustdesk.com"]', f'&["{SERVER}"]')
ersetze(K, 'pub const RS_PUB_KEY: &str = "OeVuKk5nlHiXp+APNn0Y3pC1Iwpwn44JGqrQCsWqmBw=";',
        f'pub const RS_PUB_KEY: &str = "{SCHLUESSEL}";')

# 2. Einstellungen fest einbauen. Upstream liest sie aus custom.txt und
#    verlangt dort die Signatur von RustDesk; hier kommen sie aus client.json
#    und custom.txt wird ignoriert.
C = 'src/common.rs'
ersetze(C, 'pub fn load_custom_client() {\n',
        'pub fn load_custom_client() {\n'
        f'    apply_custom_client(include_bytes!("../techkaepsele/{"fernzugriff" if FEST else "client"}.json"));\n'
        '}\n\n'
        '#[allow(dead_code)]\n'
        'fn load_custom_client_upstream() {\n')
ersetze(C, '    let Ok(mut data) =\n        serde_json::from_slice::<std::collections::HashMap<String, serde_json::Value>>(&data)\n',
        '    apply_custom_client(&data);\n}\n\n'
        'fn apply_custom_client(data: &[u8]) {\n'
        '    let Ok(mut data) =\n        serde_json::from_slice::<std::collections::HashMap<String, serde_json::Value>>(data)\n')

# 3. Es gibt keinen Pro-Server: keine Anfragen an <server>:21114.
ersetze(C, 'fn get_api_server_(api: String, custom: String) -> String {\n',
        '#[allow(unreachable_code, unused_variables)]\n'
        'fn get_api_server_(api: String, custom: String) -> String {\n'
        '    return String::new();\n')

# 3b. Keine fremden Server fuer die Adressermittlung. Upstream fragt beim Start
#     und beim Verbindungsaufbau vier oeffentliche STUN-Server (Cloudflare,
#     Google, Antisip, Nextcloud) nach der eigenen Adresse und loest in reinen
#     IPv6-Netzen Adressen ueber nip.io auf. Der Datenschutzhinweis im Cockpit
#     sagt zu, dass das Programm nur rd.quasebarth.org und (zum Melden der ID)
#     support.quasebarth.org anspricht; der Probelauf im Build prueft es. Direkte Verbindungen bleiben moeglich.
W = 'libs/hbb_common/src/webrtc.rs'
ersetze(W, '''static DEFAULT_ICE_SERVERS: [&str; 4] = [
    "stun:stun.cloudflare.com:3478",
    "stun:stun.l.google.com:19302",
    "stun:stun.antisip.com:3478",
    "stun:stun.nextcloud.com:443",
];''', 'static DEFAULT_ICE_SERVERS: [&str; 0] = [];')
ersetze(W, '        if !has_stun {\n', '        if !has_stun && !DEFAULT_ICE_SERVERS.is_empty() {\n')
ersetze(C, '''    Some(tokio::spawn(async {
        use hbb_common::futures::future::{select_ok, FutureExt};
''', '''    // select_ok verlangt mindestens einen Eintrag
    if hbb_common::webrtc::WebRTCStream::default_stun_servers().is_empty() {
        return None;
    }
    Some(tokio::spawn(async {
        use hbb_common::futures::future::{select_ok, FutureExt};
''')
N = 'libs/hbb_common/src/socket_client.rs'
ersetze(N, '''    tokio::net::lookup_host(format!("{}.nip.io:{}", addr.ip(), addr.port()))
        .await?
        .find(|x| x.is_ipv6())
        .context("Failed to get ipv6 from nip.io")
''', '    anyhow::bail!("no IPv6 route to {}", addr)\n')
ersetze(N, 'return addr.replace(ip, &format!("{ip}.nip.io"));', 'log::warn!("no IPv6 route to {}", ip);')

# 4. Anzeigename mit Umlaut; der technische Name (Ordner, Prozess) bleibt ASCII.
ersetze(C, 'pub fn get_app_name() -> String {\n',
        f'pub fn get_display_name() -> String {{\n    "{ANZEIGE}".to_owned()\n}}\n\n'
        '#[inline]\npub fn get_app_name() -> String {\n')
ersetze('src/lang.rs', '                let app_name = crate::get_app_name();\n',
        '                let app_name = crate::get_display_name();\n')
ersetze('src/flutter_ffi.rs', '    SyncReturn(get_app_name())\n',
        '    SyncReturn(crate::get_display_name())\n')
# Fenstertitel und die Suche nach dem schon offenen Fenster muessen gleich sein.
ersetze('src/flutter.rs', 'wide_string(&crate::get_app_name())', 'wide_string(&crate::get_display_name())')

# 5. Startseite: nur ID und Status. Kein Passwortfeld (der Kunde bestaetigt
#    jede Verbindung selbst), kein Menue zu den gesperrten Einstellungen.
H = 'flutter/lib/desktop/pages/desktop_home_page.dart'
ersetze(H, '      if (!isOutgoingOnly) buildPasswordBoard(context),\n', '')
ersetze(H, '                        buildPopupMenu(context)\n',
        '                        if (!bind.isDisableSettings()) buildPopupMenu(context)\n')
ersetze('src/lang/de.rs', '"Mit dieser ID und diesem Passwort kann auf Ihren Desktop zugegriffen werden."',
        '"Über dieses Programm betreut techkäpsele diesen Computer. Der Zugriff ist mit einem Passwort geschützt."' if FEST else
        '"Bitte geöffnet lassen. Sie bestätigen die Verbindung gleich selbst. Die ID brauchen Sie nur, wenn die Support-Seite danach fragt."')
ersetze('src/lang/en.rs', '"Your desktop can be accessed with this ID and password."',
        '"techkäpsele supports this computer through this program. Access is protected by a password."' if FEST else
        '"Please keep this open. You will confirm the connection yourself. You only need the ID if the support page asks for it."')
ersetze('src/lang/de.rs', '"Verbinden mit dem RustDesk-Netzwerk …"', '"Verbindung wird hergestellt …"')

if not FEST:
    # 5b. Das Programm meldet seine ID selbst an die Support-Seite, wenn im
    #     Dateinamen ein Code steht (melden.rs), und merkt sich, ob es eine
    #     Sitzung gab.
    shutil.copyfile(HIER / 'melden.rs', WURZEL / 'src/melden.rs')
    ersetze('src/lib.rs', 'mod custom_server;\n', 'mod custom_server;\nmod melden;\n')
    ersetze('src/rendezvous_mediator.rs', '                        Config::set_host_key_confirmed(&self.host_prefix, true);\n',
            '                        Config::set_host_key_confirmed(&self.host_prefix, true);\n'
            '                        crate::melden::angemeldet();\n')
    ersetze('src/server/connection.rs', '        self.authorized = true;\n',
            '        self.authorized = true;\n        crate::melden::sitzung_begonnen();\n')

# 5c. Fester Fernzugriff: Der Doppelklick auf die heruntergeladene .exe richtet
#     den Dienst ein (einrichten.rs), statt ein Fenster zu oeffnen.
if FEST:
    shutil.copyfile(HIER / 'einrichten.rs', WURZEL / 'src/einrichten.rs')
    ersetze('src/lib.rs', 'mod custom_server;\n', 'mod custom_server;\n#[cfg(windows)]\nmod einrichten;\n')
    ersetze('src/core_main.rs', '    let click_setup = cfg!(windows) && args.is_empty()',
            '    #[cfg(windows)]\n'
            '    if crate::einrichten::start(&args) {\n'
            '        return None;\n'
            '    }\n'
            '    let click_setup = cfg!(windows) && args.is_empty()')
    # Verbindungen laufen ueber rd.quasebarth.org; von aussen muss nichts herein.
    # "block" statt keiner Regel: So fragt Windows nie nach einer Freigabe.
    ersetze('src/platform/windows.rs', 'dir=in action=allow program', 'dir=in action=block program')
    # Die Suche im lokalen Netz ist aus, der Port dafuer bliebe trotzdem offen.
    ersetze('src/rendezvous_mediator.rs', 'let start_lan_listening = crate::platform::is_installed();',
            'let start_lan_listening = false;')
    # Die Deinstallation nimmt auch Einstellungen (Passwort, ID) und Protokolle mit,
    # beim Dienst und in jedem Benutzerprofil. Nur hier, nicht in get_uninstall():
    # Das laeuft auch beim Einrichten ueber einen alten Stand, die ID soll bleiben.
    ersetze('src/platform/windows.rs', '    run_cmds(get_uninstall(kill_self, true)?, true, "uninstall")\n',
            '    let daten = format!(\n'
            '        "\n'
            '    if exist \\"%SystemRoot%\\\\ServiceProfiles\\\\LocalService\\\\AppData\\\\Roaming\\\\{app_name}\\" rd /s /q \\"%SystemRoot%\\\\ServiceProfiles\\\\LocalService\\\\AppData\\\\Roaming\\\\{app_name}\\"\n'
            '    for /d %%u in (\\"%PUBLIC%\\\\..\\\\*\\") do if exist \\"%%u\\\\AppData\\\\Roaming\\\\{app_name}\\" rd /s /q \\"%%u\\\\AppData\\\\Roaming\\\\{app_name}\\"\n'
            '    ",\n'
            '        app_name = crate::get_app_name(),\n'
            '    );\n'
            '    run_cmds(get_uninstall(kill_self, true)? + &daten, true, "uninstall")\n')
    # Volle Fassung unter "Installierte Apps", sonst steht bei jedem Build 1.5.5.
    ersetze('src/platform/windows.rs', 'reg add {subkey} /f /v DisplayVersion /t REG_SZ /d \\"{version}\\"\nreg add {subkey} /f /v Version ',
            f'reg add {{subkey}} /f /v DisplayVersion /t REG_SZ /d \\"{os.environ["CLIENT_VERSION"]}\\"\nreg add {{subkey}} /f /v Version ', 2)

# 6. Der Selbstentpacker kopiert sonst eine Windows-Systemdatei (RuntimeBroker)
#    fuer den Privatmodus. Der ist aus, und Virenscanner stoeren sich daran.
P = 'libs/portable/src/main.rs'
ersetze(P, '    win::copy_runtime_broker(&dir);\n', '    let _ = win::copy_runtime_broker as fn(&Path);\n')

if not FEST:
    # 6b. Nach dem Beenden raeumt der Selbstentpacker auf (aufraeumen.rs): Er startet
    #     sich dafuer nach der Anwendung noch einmal ohne Fenster.
    shutil.copyfile(HIER / 'aufraeumen.rs', WURZEL / 'libs/portable/src/aufraeumen.rs')
    ersetze(P, '#[cfg(windows)]\nmod ui;\n', '#[cfg(windows)]\nmod aufraeumen;\n#[cfg(windows)]\nmod ui;\n')
    ersetze(P, '    let click_setup = args.is_empty() && arg_exe',
            '    #[cfg(windows)]\n'
            '    if args == [aufraeumen::ARGUMENT] {\n'
            '        aufraeumen::nach_ende();\n'
            '        return Ok(());\n'
            '    }\n'
            '    #[cfg(windows)]\n'
            '    let _sperre = aufraeumen::sperren();\n'
            '    let click_setup = args.is_empty() && arg_exe')
    ersetze(P, '        execute(exe, args, ui);\n',
            '        execute(exe, args, ui);\n'
            '        #[cfg(windows)]\n'
            '        aufraeumen::starten();\n')
    ersetze('libs/portable/Cargo.toml', 'features = ["winbase", "libloaderapi"]',
            'features = ["winbase", "libloaderapi", "handleapi", "processthreadsapi", "synchapi", "tlhelp32", "winnt"]')

    # 6c. Prozesse mit erhoehten Rechten schreiben kein Protokoll. Der Dienst laeuft
    #     als SYSTEM und legte es unter C:\Windows\ServiceProfiles ab, wo das
    #     Aufraeumen ohne Administratorrechte nicht hinkommt.
    ersetze('src/core_main.rs', '    hbb_common::init_log(false, &log_name);\n',
            '    if !_is_elevate && !_is_run_as_system && log_name != "portable-service" {\n'
            '        hbb_common::init_log(false, &log_name);\n'
            '    }\n')

# 7. Datei-Eigenschaften (erscheinen in UAC-Abfrage und Task-Manager). Der
#    Urheberhinweis von RustDesk bleibt stehen.
R = 'flutter/windows/runner/Runner.rc'
ersetze(R, '"FileDescription", "RustDesk Remote Desktop"', f'"FileDescription", "{ANZEIGE}"')
ersetze(R, '"ProductName", "RustDesk"', f'"ProductName", "{ANZEIGE} (basiert auf RustDesk)"')
ersetze(R, '"OriginalFilename", "rustdesk.exe"', f'"OriginalFilename", "{EXE}"')
T = 'libs/portable/Cargo.toml'
ersetze(T, 'FileDescription = "RustDesk Remote Desktop"', f'FileDescription = "{ANZEIGE}"')
ersetze(T, 'ProductName = "RustDesk"', f'ProductName = "{ANZEIGE} (basiert auf RustDesk)"')
ersetze(T, 'OriginalFilename = "rustdesk.exe"', f'OriginalFilename = "{EXE}"')

# 8. Symbole
B = HIER / 'bilder'
for ziel in ('res/icon.ico', 'res/tray-icon.ico', 'flutter/windows/runner/resources/app_icon.ico'):
    shutil.copyfile(B / 'icon.ico', WURZEL / ziel)
for name in ('icon.png', 'logo.png'):
    shutil.copyfile(B / name, WURZEL / 'flutter/assets' / name)
print('Symbole ersetzt')
