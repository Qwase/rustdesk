#!/usr/bin/env python3
"""Signaturen der inneren Dateien abnehmen, anwenden und pruefen.

Signiert wird am Mac, gepackt auf dem GitHub-Windows. Zwischen beiden wandern
nur die Signaturen (oeffentliche Daten) durch dieses Repo, nie die Programme:

  signaturen.py liste    ORDNER                 PE-Dateien ohne Signatur
  signaturen.py abnehmen UNSIGNIERT SIGNIERT ZIEL VERSION
  signaturen.py anwenden ORDNER QUELLE VERSION  bricht bei jeder Abweichung ab
  signaturen.py pruefen  SERIENNUMMER DATEI...  Signatur, Kette, Zeitstempel (nur Linux)

Nur Standardbibliothek; "pruefen" braucht openssl.
"""
import hashlib
import json
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path


def kopf(b: bytes):
    """Lage von Pruefsumme und Zertifikatseintrag, dazu (Versatz, Laenge) der Signatur."""
    if b[:2] != b'MZ':
        return None
    pe = struct.unpack_from('<I', b, 0x3C)[0]
    if b[pe:pe + 4] != b'PE\0\0':
        return None
    opt = pe + 24
    eintrag = opt + (112 if struct.unpack_from('<H', b, opt)[0] == 0x20B else 96) + 4 * 8
    return opt + 64, eintrag, struct.unpack_from('<II', b, eintrag)


def sha(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def unsignierte(ordner: Path):
    for p in sorted(ordner.rglob('*')):
        if p.is_file():
            k = kopf(p.read_bytes())
            if k and k[2][0] == 0:
                yield p.relative_to(ordner).as_posix()


def zusammensetzen(roh: bytes, pruefsumme: int, tabelle: bytes) -> bytes:
    summe, eintrag, _ = kopf(roh)
    b = bytearray(roh + b'\0' * (-len(roh) % 8))
    struct.pack_into('<II', b, eintrag, len(b), len(tabelle))
    struct.pack_into('<I', b, summe, pruefsumme)
    return bytes(b) + tabelle


def abnehmen(unsigniert: Path, signiert: Path, ziel: Path, version: str) -> None:
    dateien = {}
    ziel.mkdir(parents=True, exist_ok=True)
    for name in unsignierte(unsigniert):
        roh, neu = (unsigniert / name).read_bytes(), (signiert / name).read_bytes()
        summe, _, (versatz, laenge) = kopf(neu)
        if not versatz or versatz + laenge != len(neu):
            raise SystemExit(f'{name}: keine Signatur am Dateiende')
        pruefsumme = struct.unpack_from('<I', neu, summe)[0]
        if zusammensetzen(roh, pruefsumme, neu[versatz:]) != neu:
            raise SystemExit(f'{name}: Inhalt weicht vom Build ab')
        sig = name.replace('/', '__') + '.sig'
        (ziel / sig).write_bytes(neu[versatz:])
        dateien[name] = {'signatur': sig, 'pruefsumme': pruefsumme, 'vorher': sha(roh), 'nachher': sha(neu)}
    if not dateien:
        raise SystemExit('Keine unsignierten Dateien gefunden')
    for alt in ziel.glob('*.sig'):
        if alt.name not in {d['signatur'] for d in dateien.values()}:
            alt.unlink()
    (ziel / 'liste.json').write_text(json.dumps({'version': version, 'dateien': dateien}, indent=2) + '\n', encoding='utf-8')
    print(f'{len(dateien)} Signaturen abgenommen')


def anwenden(ordner: Path, quelle: Path, version: str) -> None:
    liste = json.loads((quelle / 'liste.json').read_text(encoding='utf-8'))
    if liste['version'] != version:
        raise SystemExit(f"Signaturen gehoeren zu {liste['version']}, gebaut ist {version}")
    offen = set(unsignierte(ordner))
    if offen != set(liste['dateien']):
        raise SystemExit(f"Dateien passen nicht zur Liste: {sorted(offen ^ set(liste['dateien']))}")
    for name, d in liste['dateien'].items():
        roh = (ordner / name).read_bytes()
        neu = zusammensetzen(roh, d['pruefsumme'], (quelle / d['signatur']).read_bytes())
        if sha(roh) != d['vorher'] or sha(neu) != d['nachher']:
            raise SystemExit(f'{name}: Pruefsumme stimmt nicht')
        (ordner / name).write_bytes(neu)
        print('signiert', name)


def openssl(*a, **k):
    return subprocess.run(['openssl', *map(str, a)], capture_output=True, **k)


def pruefe(datei: Path, seriennummer: str) -> str:
    b = datei.read_bytes()
    k = kopf(b)
    if not k or not k[2][0]:
        raise SystemExit(f'{datei.name}: nicht signiert')
    summe, eintrag, (versatz, _) = k
    laenge, _, art = struct.unpack_from('<IHH', b, versatz)
    if art != 2:
        raise SystemExit(f'{datei.name}: unbekannte Signaturart')
    der = b[versatz + 8:versatz + laenge]
    inhalt = hashlib.sha256(b[:summe] + b[summe + 4:eintrag] + b[eintrag + 8:versatz]).digest()
    with tempfile.TemporaryDirectory() as t:
        t = Path(t)
        (t / 'sig').write_bytes(der)
        L = []
        for z in openssl('asn1parse', '-inform', 'DER', '-in', t / 'sig').stdout.decode('utf-8', 'replace').splitlines():
            m = re.match(r'\s*(\d+):d=(\d+)\s+hl=(\d+) l=\s*(\d+) (?:prim|cons): (.*)', z)
            if m:
                L.append((*map(int, m.groups()[:4]), m[5]))
        i = next(n for n, e in enumerate(L) if e[4].endswith(':1.3.6.1.4.1.311.2.1.4'))
        o, _, hl, ln, _ = L[i + 2]
        spc = der[o + hl:o + hl + ln]
        opus = next(n for n, e in enumerate(L) if e[4].endswith(':1.3.6.1.4.1.311.2.1.11'))
        a = next(e for e in reversed(L[:opus]) if e[1] == 5 and 'cont [ 0 ]' in e[4])
        attr = der[a[0]:a[0] + a[2] + a[3]]
        s = next(e for e in L if e[0] > a[0] and e[1] == 5 and 'OCTET' in e[4])
        if not spc.endswith(inhalt) or hashlib.sha256(spc).digest() not in attr:
            raise SystemExit(f'{datei.name}: Signatur gehoert zu einem anderen Inhalt')
        if not any('id-smime-ct-TSTInfo' in e[4] for e in L):
            raise SystemExit(f'{datei.name}: ohne Zeitstempel')
        zeit = [e[4].split(':')[-1] for e in L if 'UTCTIME' in e[4]][-1]
        (t / 'attr').write_bytes(b'\x31' + attr[1:])
        (t / 'wert').write_bytes(der[s[0] + s[2]:s[0] + s[2] + s[3]])
        certs = openssl('pkcs7', '-inform', 'DER', '-in', t / 'sig', '-print_certs').stdout.decode()
        blatt = None
        for pem in re.findall(r'-----BEGIN CERTIFICATE-----.*?-----END CERTIFICATE-----\n', certs, re.S):
            nr = openssl('x509', '-noout', '-serial', input=pem.encode()).stdout.decode().strip().split('=')[-1]
            if nr.lower() == seriennummer.lower():
                blatt = pem
        if not blatt:
            raise SystemExit(f'{datei.name}: anderes Zertifikat')
        (t / 'alle.pem').write_text(certs)
        (t / 'blatt.pem').write_text(blatt)
        (t / 'pub.pem').write_bytes(openssl('x509', '-noout', '-pubkey', '-in', t / 'blatt.pem').stdout)
        r = openssl('verify', '-purpose', 'any', '-CApath', '/etc/ssl/certs', '-untrusted', t / 'alle.pem', t / 'blatt.pem')
        if r.returncode:
            raise SystemExit(f'{datei.name}: Zertifikatskette ungueltig\n{r.stderr.decode()}')
        if openssl('dgst', '-sha256', '-verify', t / 'pub.pem', '-signature', t / 'wert', t / 'attr').returncode:
            raise SystemExit(f'{datei.name}: Signatur ungueltig')
    return zeit


def main(a) -> None:
    if a[:1] == ['liste'] and len(a) == 2:
        print('\n'.join(unsignierte(Path(a[1]))))
    elif a[:1] == ['abnehmen'] and len(a) == 5:
        abnehmen(Path(a[1]), Path(a[2]), Path(a[3]), a[4])
    elif a[:1] == ['anwenden'] and len(a) == 4:
        anwenden(Path(a[1]), Path(a[2]), a[3])
    elif a[:1] == ['pruefen'] and len(a) >= 3:
        for d in a[2:]:
            print(f'{Path(d).name}: gueltig, Zeitstempel {pruefe(Path(d), a[1])}')
    else:
        raise SystemExit(__doc__)


if __name__ == '__main__':
    main(sys.argv[1:])
