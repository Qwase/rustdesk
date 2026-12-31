# Richtet den festen Fernzugriff auf dem Build-Rechner wirklich ein. Das Cockpit
# spielt ein kleiner Webserver auf diesem Rechner (hosts-Eintrag und eigenes
# Zertifikat); der Vermittlungsserver ist der echte. Geprueft wird: falscher Code
# aendert nichts, Dienst laeuft, Passwort gesetzt, ID gemeldet, kein fremdes Ziel,
# ID ueberlebt Neustart und erneutes Einrichten, Deinstallation entfernt alles
# samt Einstellungen und Protokollen.
param([string]$Exe)
$ErrorActionPreference = 'Continue'
$name = 'techkaepsele-fernzugriff'
$seite = 'support.quasebarth.org'
$server = 'rd.quasebarth.org'
$env:NO_DIALOG = 'Y'
New-Item -ItemType Directory -Force probe | Out-Null
$fehler = New-Object System.Collections.ArrayList
function Soll([string]$was, [bool]$ok) { Write-Output "$(if ($ok) { '  ok    ' } else { '  FEHLER' }) $was"; if (-not $ok) { [void]$fehler.Add($was) } }
function Warten([int]$sek, [scriptblock]$bis) { for ($i = 0; $i -lt $sek; $i++) { if (& $bis) { return $true }; Start-Sleep 1 }; $false }

$zert = New-SelfSignedCertificate -DnsName $seite -CertStoreLocation Cert:\LocalMachine\My
$wurzel = New-Object Security.Cryptography.X509Certificates.X509Store 'Root', 'LocalMachine'
$wurzel.Open('ReadWrite'); $wurzel.Add($zert); $wurzel.Close()
Add-Content "$env:SystemRoot\System32\drivers\etc\hosts" "`r`n127.0.0.1 $seite"
netsh http add sslcert ipport=0.0.0.0:443 certhash=$($zert.Thumbprint) appid='{7b0c1f5e-5d0b-4b0e-9f43-0d6f8f3a1c11}' | Out-Null
$anfragen = "$PWD\probe\anfragen.txt"
$dienst = Start-Job -ArgumentList $seite, $anfragen -ScriptBlock {
  param($seite, $datei)
  $h = New-Object Net.HttpListener; $h.Prefixes.Add("https://${seite}:443/"); $h.Start()
  while ($true) {
    $k = $h.GetContext()
    $t = (New-Object IO.StreamReader $k.Request.InputStream).ReadToEnd()
    Add-Content $datei "$($k.Request.Url.AbsolutePath) $t"
    $j = $t | ConvertFrom-Json
    if ($j.code -ne 'GUTERCODE1') { $k.Response.StatusCode = 404 }
    elseif ($j.id) { $k.Response.StatusCode = 204 }
    else { $b = [Text.Encoding]::UTF8.GetBytes('{"passwort":"' + ('Probe123' * 8) + '"}'); $k.Response.OutputStream.Write($b, 0, $b.Length) }
    $k.Response.Close()
  }
}
Start-Sleep 3
$pfad = (Resolve-Path $Exe).Path; $ordner = Split-Path $pfad
$programm = "$env:ProgramFiles\$name"
$cfg = "$env:SystemRoot\ServiceProfiles\LocalService\AppData\Roaming\$name\config"
function Zeilen { if (Test-Path $anfragen) { @(Get-Content $anfragen) } else { @() } }

Copy-Item $pfad "$ordner\$name-FALSCH1234.exe"
Start-Process "$ordner\$name-FALSCH1234.exe"
$null = Warten 60 { (Zeilen).Count -ge 1 }; Start-Sleep 8
Soll 'falscher Code: nichts installiert' ((Zeilen).Count -ge 1 -and -not (Test-Path $programm) -and -not (Get-Service $name -ErrorAction SilentlyContinue))

wevtutil sl Security /ms:209715200
wevtutil sl Microsoft-Windows-DNS-Client/Operational /e:true /q:true
auditpol /set '/subcategory:{0CCE9226-69AE-11D9-BED3-505054503030}' /success:enable /failure:enable | Out-Null
$start = Get-Date
Copy-Item $pfad "$ordner\$name-GUTERCODE1 (1).exe"
Start-Process "$ordner\$name-GUTERCODE1 (1).exe"
$gemeldet = Warten 240 { @(Zeilen | Where-Object { $_ -match '"id":"\d{6,}"' }).Count -ge 1 }
Soll 'ID gemeldet' $gemeldet
$m = (Zeilen | Where-Object { $_ -match '"id"' } | Select-Object -Last 1) -replace '^\S+ ', '' | ConvertFrom-Json
Soll 'Rechnername gemeldet' ($m.rechner -eq $env:COMPUTERNAME)
$s = Get-CimInstance Win32_Service -Filter "Name='$name'"
Soll 'Dienst laeuft und startet automatisch' ($s.State -eq 'Running' -and $s.StartMode -eq 'Auto')
$toml = "$(Get-ChildItem $cfg -Filter *.toml -ErrorAction SilentlyContinue | Get-Content -Raw)"
Soll 'Passwort gesetzt, nicht im Klartext' ($toml -match "(?m)^password = ['`"].{20,}['`"]" -and $toml -notmatch 'Probe123')
$regeln = @(Get-NetFirewallRule -DisplayName "$name Service" -ErrorAction SilentlyContinue | ForEach-Object { "$($_.Direction) $($_.Action)" } | Sort-Object)
Soll "Firewall laesst nichts herein ($($regeln -join ', '))" (($regeln -join ', ') -eq 'Inbound Block, Outbound Allow')
Soll 'am Vermittlungsserver angemeldet' (Warten 60 { "$(Get-ChildItem $cfg -Filter *.toml | Get-Content -Raw)" -match 'key_confirmed = true' })
Soll 'entpackter Ordner ist weg' (Warten 45 { -not (Test-Path "$env:LOCALAPPDATA\$name") })
Soll 'Passwort nicht im Protokoll' (-not (Get-ChildItem "$env:APPDATA\$name", "$cfg\.." -Recurse -Filter *.log -ErrorAction SilentlyContinue | Select-String 'Probe123'))

Start-Sleep 20
$erlaubt = @([Net.Dns]::GetHostAddresses($server) | ForEach-Object { $_.ToString() })
$ziele = @(Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 5156, 5157; StartTime = $start } -ErrorAction SilentlyContinue |
  Where-Object { $_.Properties[1].Value -like "*\$name.exe" -and $_.Properties[2].Value -eq '%%14593' } | ForEach-Object { $_.Properties[5].Value } | Sort-Object -Unique)
$fremd = @($ziele | Where-Object { $_ -notmatch '^(127\.|::1$|0\.0\.0\.0$|::$)' -and $erlaubt -notcontains $_ })
Soll "nur eigene Server angesprochen ($($ziele -join ', '))" ($ziele.Count -gt 0 -and $fremd.Count -eq 0)

$nr = @(Get-Process $name | ForEach-Object { $_.Id })
$offen = @(Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { $nr -contains $_.OwningProcess } | ForEach-Object { "TCP $($_.LocalPort)" }) +
  @(Get-NetUDPEndpoint -ErrorAction SilentlyContinue | Where-Object { $nr -contains $_.OwningProcess -and $_.LocalPort -lt 49152 } | ForEach-Object { "UDP $($_.LocalPort)" })
Soll "kein fester Port offen ($($offen -join ', '))" ($nr.Count -gt 0 -and $offen.Count -eq 0)

Restart-Service $name -Force; Start-Sleep 15
$id = (& "$programm\$name.exe" --get-id | Out-String).Trim()
Soll "ID nach Neustart gleich ($id)" ($id -eq $m.id)

$schluessel = "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"
$anzeige = (Get-ItemProperty $schluessel -ErrorAction SilentlyContinue).DisplayVersion
Soll "volle Fassung unter Installierte Apps ($anzeige)" ($anzeige -eq $env:CLIENT_VERSION)

# Noch einmal ueber den vorhandenen Stand: Die ID muss bleiben.
$vorher = @(Zeilen | Where-Object { $_ -match '"id":' }).Count
Start-Process "$ordner\$name-GUTERCODE1 (1).exe"
Soll 'noch einmal eingerichtet' (Warten 240 { @(Zeilen | Where-Object { $_ -match '"id":' }).Count -gt $vorher })
$m2 = (Zeilen | Where-Object { $_ -match '"id":' } | Select-Object -Last 1) -replace '^\S+ ', '' | ConvertFrom-Json
Soll "ID beim erneuten Einrichten gleich ($($m2.id))" ($m2.id -eq $m.id)
$null = Warten 45 { -not (Test-Path "$env:LOCALAPPDATA\$name") }

# Vor der Deinstallation, danach sind die Protokolle weg
Get-ChildItem "$env:APPDATA\$name\log", "$cfg\..\log" -Recurse -Filter *.log -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName; Get-Content $_.FullName -Tail 60 } | Out-File -Encoding utf8 probe\protokoll.txt
Start-Process "$programm\$name.exe" -ArgumentList '--uninstall'
Soll 'Deinstallation entfernt Dienst und Programm' (Warten 60 { -not (Get-Service $name -ErrorAction SilentlyContinue) -and -not (Test-Path "$programm\$name.exe") })
$reste = @("$env:SystemRoot\ServiceProfiles\LocalService", "$env:SystemRoot\System32\config\systemprofile") + @(Get-ChildItem C:\Users -Directory -Force | ForEach-Object { $_.FullName }) |
  ForEach-Object { "$_\AppData\Roaming\$name"; "$_\AppData\Local\$name" }
$null = Warten 45 { -not ($reste | Where-Object { Test-Path $_ }) }
$da = @($reste | Where-Object { Test-Path $_ })
Soll "Deinstallation laesst keine Einstellungen zurueck ($($da -join ', '))" ($da.Count -eq 0)

Stop-Job $dienst
Get-Content probe\protokoll.txt | Where-Object { $_ -match 'einrichten|ipc|WARN' -and $_ -notmatch 'hwcodec' } | Select-Object -First 80
$fehler | ForEach-Object { Write-Output "::error::$_" }
if ($fehler.Count) { exit 1 }
exit 0
