# Prueft im Build, dass nach dem Beenden nichts zurueckbleibt (aufraeumen.rs)
# und dass das X im Fenster das Programm wirklich beendet. Laeuft nach
# probelauf.ps1; das dort gestartete Programm ist noch offen.
param([string]$Exe, [string]$Name = 'techkaepsele-support')
$ErrorActionPreference = 'Continue'
$programm = "$env:LOCALAPPDATA\$Name"
$daten = "$env:APPDATA\$Name"
# Ablage der Prozesse mit erhoehten Rechten (SYSTEM)
$system = @("$env:WINDIR\ServiceProfiles\LocalService\AppData", "$env:WINDIR\System32\config\systemprofile\AppData") |
  ForEach-Object { "$_\Roaming\$Name"; "$_\Local\$Name" }
$fehler = @()

function Innen { @(Get-CimInstance Win32_Process -Filter "Name='$Name.exe'" | Where-Object { $_.ExecutablePath -like "$programm\*" }) }
function Helfer { @(Get-CimInstance Win32_Process -Filter "Name='$Name.exe'" | Where-Object { $_.CommandLine -match '--aufraeumen' }) }
function Warte([scriptblock]$Bedingung, [int]$Sekunden) {
  $bis = (Get-Date).AddSeconds($Sekunden)
  while ((Get-Date) -lt $bis) { if (& $Bedingung) { return $true }; Start-Sleep -Milliseconds 500 }
  return [bool](& $Bedingung)
}
function Fenster { @(Innen | ForEach-Object { Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue } | Where-Object { $_.MainWindowHandle -ne 0 }) }
function Schliessen { Fenster | ForEach-Object { [void]$_.CloseMainWindow() } }
function Abschiessen { Innen | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } }
function Sauber([string]$Fall) {
  $ok = Warte { -not (Test-Path $programm) -and -not (Test-Path $daten) -and -not (Helfer) } 60
  Write-Output "$Fall -> aufgeraeumt: $ok"
  if (-not $ok) {
    $script:fehler += "${Fall}: nicht aufgeraeumt"
    Get-CimInstance Win32_Process -Filter "Name='$Name.exe'" | Select-Object ProcessId, CommandLine | Format-List
    Get-ChildItem $programm, $daten -Recurse -ErrorAction SilentlyContinue | Select-Object -First 20 | ForEach-Object FullName
  }
}

& {
  '--- Prozesse vor dem Schliessen'
  Get-CimInstance Win32_Process -Filter "Name='$Name.exe'" | ForEach-Object { "$($_.ProcessId) $((Invoke-CimMethod -InputObject $_ -MethodName GetOwner).User) $($_.CommandLine)" }

  '--- 1. Fenster mit X schliessen'
  Schliessen
  $weg = Warte { -not (Innen) } 25
  "Programm beendet: $weg"
  if (-not $weg) { $script:fehler += 'Das X beendet das Programm nicht'; Abschiessen }
  Sauber 'Fenster geschlossen'
  if (-not (Test-Path $Exe)) { $script:fehler += 'Die heruntergeladene Datei ist weg' }

  '--- 2. Zweimal gestartet, dann abgestuerzt'
  Start-Process $Exe; Start-Sleep 2; Start-Process $Exe; Start-Sleep 15
  $da = (Innen).Count -gt 0 -and (Test-Path "$programm\librustdesk.dll")
  "Laeuft: $da, wartende Helfer: $((Helfer).Count)"
  if (-not $da) { $script:fehler += 'Doppelter Start: Programm laeuft nicht' }
  Abschiessen
  Sauber 'Abgestuerzt'

  '--- 3. Sofort nach dem Ende neu gestartet'
  Start-Process $Exe; Start-Sleep 12; Abschiessen; Start-Sleep 2; Start-Process $Exe; Start-Sleep 20
  $da = (Fenster).Count -gt 0 -and (Test-Path "$programm\librustdesk.dll") -and (Test-Path "$programm\data\app.so")
  "Laeuft vollstaendig: $da"
  if (-not $da) { $script:fehler += 'Neustart: Programm laeuft nicht oder ist unvollstaendig' }
  Schliessen; Start-Sleep 8; Abschiessen
  Sauber 'Neu gestartet'

  '--- 4. Ohne Administratorrechte'
  runas /trustlevel:0x20000 "`"$((Resolve-Path $Exe).Path)`"" 2>&1 | Out-String
  if (Warte { (Innen).Count -gt 0 } 20) {
    Start-Sleep 12
    Get-CimInstance Win32_Process -Filter "Name='$Name.exe'" | ForEach-Object { "$($_.ProcessId) $($_.CommandLine)" }
    Schliessen
    $weg = Warte { -not (Innen) } 25
    "Programm beendet: $weg"
    if (-not $weg) { $script:fehler += 'Ohne Administratorrechte: Das X beendet das Programm nicht'; Abschiessen }
    Sauber 'Ohne Administratorrechte'
  } else { 'Start ohne Administratorrechte hier nicht moeglich, nicht geprueft' }

  '--- Reste der Prozesse mit erhoehten Rechten'
  $reste = @($system | Where-Object { Test-Path $_ })
  $reste | ForEach-Object { Get-ChildItem $_ -Recurse -Force | ForEach-Object { "$($_.Length) $($_.FullName)" } }
  if ($reste) { $script:fehler += "Reste: $($reste -join '; ')" }
  '--- Registry (nur zur Kenntnis)'
  reg query HKCU /s /f $Name 2>&1 | Select-Object -First 30
} 2>&1 | Out-File -Encoding utf8 probe\aufraeumen.txt
Get-Content probe\aufraeumen.txt
$fehler | ForEach-Object { Write-Output "::error::$_" }
if ($fehler) { exit 1 }
exit 0
