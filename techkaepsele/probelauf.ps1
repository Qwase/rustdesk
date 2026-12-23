# Startet die fertige .exe wie beim Kunden und zeichnet jede ausgehende
# Verbindung und jeden aufgeloesten Namen auf (Windows-Ueberwachung 5156,
# DNS-Client-Protokoll). Ein fremdes Ziel laesst den Build scheitern: Der
# Datenschutzhinweis sagt zu, dass nur rd.quasebarth.org und zum Melden der ID
# support.quasebarth.org angesprochen werden. Die Probe laeuft mit einem Code im
# Dateinamen; die Support-Seite kennt ihn nicht (oder sperrt das Land des
# Build-Rechners), eine Antwort 4xx ist deshalb richtig.
param([string]$Exe, [string]$Name = 'techkaepsele-support', [string[]]$Argumente = @(), [int]$Sekunden = 90)
$ErrorActionPreference = 'Continue'
$server = 'rd.quasebarth.org'
$seite = 'support.quasebarth.org'
$mitCode = Join-Path (Split-Path (Resolve-Path $Exe).Path) "$Name-TESTTEST22.exe"
Copy-Item $Exe $mitCode
$Exe = $mitCode
New-Item -ItemType Directory -Force probe | Out-Null
$erlaubt = @($server, $seite | ForEach-Object { [System.Net.Dns]::GetHostAddresses($_) } | ForEach-Object { $_.ToString() })

wevtutil sl Security /ms:209715200
wevtutil sl Microsoft-Windows-DNS-Client/Operational /e:true /q:true
auditpol /set '/subcategory:{0CCE9226-69AE-11D9-BED3-505054503030}' /success:enable /failure:enable | Out-Null
$start = Get-Date
if ($Argumente.Count) { Start-Process $Exe -ArgumentList $Argumente } else { Start-Process $Exe }

$pids = @{}
$angemeldet = $false
$cfg = "$env:APPDATA\$Name\config"
for ($i = 0; $i -lt $Sekunden; $i++) {
  Start-Sleep -Seconds 1
  Get-Process -Name $Name -ErrorAction SilentlyContinue | ForEach-Object { $pids[[int]$_.Id] = $true }
  if (-not $angemeldet) {
    $t = Get-ChildItem $cfg -Filter *.toml -ErrorAction SilentlyContinue | Get-Content -Raw -ErrorAction SilentlyContinue
    if ("$t" -match 'key_confirmed = true') { $angemeldet = $true }
  }
}

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$bmp.Save("$PWD\probe\bild.png")

# 5156 = erlaubt, 5157 = geblockt. Felder: 1 Programm, 2 Richtung, 5 Ziel, 6 Port, 7 Protokoll
$ziele = Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 5156, 5157; StartTime = $start } -ErrorAction SilentlyContinue |
  Where-Object { $_.Properties[1].Value -like "*\$Name.exe" -and $_.Properties[2].Value -eq '%%14593' } |
  ForEach-Object { '{0} {1} {2}' -f $_.Properties[5].Value, $_.Properties[6].Value, $_.Properties[7].Value } |
  Group-Object | Sort-Object Name
$namen = Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-DNS-Client/Operational'; StartTime = $start } -ErrorAction SilentlyContinue |
  Where-Object { $pids.ContainsKey([int]$_.ProcessId) -and $_.Message -match 'for the name ([^\s,]+)' } |
  ForEach-Object { if ($_.Message -match 'for the name ([^\s,]+)') { $Matches[1].TrimEnd('.').ToLower() } } |
  Group-Object | Sort-Object Name

$lokal = '^(127\.|::1$|0\.0\.0\.0$|::$)'
$fremdZiel = @($ziele | Where-Object { $z = ($_.Name -split ' ')[0]; $z -notmatch $lokal -and $erlaubt -notcontains $z })
$eigene = @($server, $seite, $env:COMPUTERNAME.ToLower(), 'localhost')
$fremdName = @($namen | Where-Object { $eigene -notcontains $_.Name })

$meldung = @(Get-ChildItem "$env:APPDATA\$Name\log" -Recurse -Filter *.log -ErrorAction SilentlyContinue |
  Select-String 'Support-Seite' | ForEach-Object Line)

& {
  "Anmeldung am Server: $angemeldet"
  '--- Meldung an die Support-Seite'
  $meldung
  "Erlaubt: $server, $seite ($($erlaubt -join ', '))"
  '--- Ausgehende Verbindungen (Ziel Port Protokoll, 6 = TCP, 17 = UDP)'
  $ziele | ForEach-Object { "$($_.Count)x $($_.Name)" }
  '--- Aufgeloeste Namen'
  $namen | ForEach-Object { "$($_.Count)x $($_.Name)" }
  '--- Fremd'
  $fremdZiel + $fremdName | ForEach-Object { $_.Name }
  '--- Prozesse'
  Get-Process -Name $Name -ErrorAction SilentlyContinue | Select-Object Id, MainWindowTitle, Path | Format-List
  '--- Ordner'
  foreach ($d in $env:LOCALAPPDATA, $env:APPDATA, $env:PROGRAMDATA, $env:TEMP, $env:PUBLIC) {
    Get-ChildItem $d -Recurse -Depth 2 -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'rustdesk|techk' } | ForEach-Object FullName
  }
  '--- Protokoll'
  Get-ChildItem "$env:APPDATA\$Name\log" -Recurse -Filter *.log -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName; Get-Content $_.FullName -Tail 80 }
} 2>&1 | Out-File -Encoding utf8 probe\bericht.txt
Get-Content probe\bericht.txt

$fehler = @()
if (-not $angemeldet) { $fehler += 'Client hat sich nicht am Server angemeldet' }
if (-not ($meldung -match 'Antwort 4\d\d')) { $fehler += 'Die ID wurde nicht an die Support-Seite gemeldet' }
if (-not $ziele) { $fehler += 'keine Verbindung aufgezeichnet, die Pruefung ist wertlos' }
if ($fremdZiel.Count -or $fremdName.Count) { $fehler += "fremde Server: $(($fremdZiel + $fremdName | ForEach-Object Name) -join '; ')" }
$fehler | ForEach-Object { Write-Output "::error::$_" }
if ($fehler) { exit 1 }
exit 0
