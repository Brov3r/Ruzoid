<#
.SYNOPSIS
Records a bounded IPv4 UDP exchange on the Npcap loopback interface.
.DESCRIPTION
Writes a private PCAPNG and a tab-separated timing summary to a new run
directory. Fails if the capture is empty or a tool reports an error.
.PARAMETER Scenario
Smoke tests local sockets without starting Project Zomboid. Status and Join
require both isolated game logs and a confirmed loopback listener.
.PARAMETER Seconds
Capture duration from 1 to 180 seconds. Smoke always lasts four seconds.
.PARAMETER Ports
One or two candidate server ports. Only ports bound to 127.0.0.1 are used.
.OUTPUTS
Returns the capture path and frame count. No payloads are printed.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Smoke', 'Status', 'Join')]
    [string]$Scenario,
    [ValidateRange(1, 180)]
    [int]$Seconds = 60,
    [ValidateCount(1, 2)]
    [ValidateRange(1, 65535)]
    [int[]]$Ports = @(16261, 16262)
)

$ErrorActionPreference = 'Stop'
$base = Join-Path (Split-Path -Parent $PSScriptRoot) 'captures\nosteam'
$dumpcap = Join-Path $env:ProgramFiles 'Wireshark\dumpcap.exe'
$tshark = Join-Path $env:ProgramFiles 'Wireshark\tshark.exe'
$adapter = '\Device\NPF_Loopback'
$interfaces = & $dumpcap -D
if ($LASTEXITCODE -ne 0 -or -not ($interfaces -match [regex]::Escape($adapter))) {
    throw 'Npcap loopback is unavailable. Check the driver and capture permissions.'
}
if (-not (Test-Path -LiteralPath $tshark -PathType Leaf)) { throw "Missing $tshark" }

$receiver = $null
$sender = $null
try {
    if ($Scenario -eq 'Smoke') {
        $Seconds = 4
        $loopback = [Net.IPAddress]::Loopback
        $receiver = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new($loopback, 0))
        $sender = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new($loopback, 0))
        $destination = $receiver.Client.LocalEndPoint
        $portFilter = "src port $($sender.Client.LocalEndPoint.Port) and dst port $($destination.Port)"
    } else {
        foreach ($name in 'server\server-console.txt', 'client\console.txt') {
            $log = Join-Path $base $name
            if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { throw "Missing reference log $log" }
            $versions = Select-String -LiteralPath $log -Pattern '\bversion=(\d+\.\d+\.\d+)\b'
            if (-not $versions -or $versions[-1].Matches[0].Groups[1].Value -ne '42.23.0') {
                throw "Cannot confirm Build 42.23.0 in $log. Check VERSION.md."
            }
            if (Select-String -LiteralPath $log -Pattern 'Avrix-Loader|javaagent:.*Avrix' -Quiet) {
                throw "Unexpected loader in $log. Verify the reference installation."
            }
            if (-not (Select-String -LiteralPath $log -Pattern 'SteamUtils started without Steam|Steam is not enabled' -Quiet)) {
                throw "Cannot confirm no-Steam mode in $log."
            }
        }
        $listeners = [Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveUdpListeners()
        $bound = @($listeners | Where-Object { $_.Port -in $Ports -and $_.Address.Equals([Net.IPAddress]::Loopback) } |
            Select-Object -ExpandProperty Port -Unique)
        if (-not $bound) { throw 'No matching server port bound to 127.0.0.1. Check the server console.' }
        $portFilter = ($bound | ForEach-Object { "port $_" }) -join ' or '
    }

    $filter = "udp and src host 127.0.0.1 and dst host 127.0.0.1 and ($portFilter)"
    $run = Join-Path $base ('runs\' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + '-' + $Scenario.ToLowerInvariant())
    New-Item -ItemType Directory -Path $run | Out-Null
    $capture = Join-Path $run 'traffic.pcapng'
    $diagnostics = Join-Path $run 'dumpcap.log'
    $options = @('-i', $adapter, '-p', '-f', ('"' + $filter + '"'), '-a', "duration:$Seconds",
        '-a', 'filesize:32768', '-c', '25000', '-q', '-w', ('"' + $capture + '"'))
    $process = Start-Process -FilePath $dumpcap -ArgumentList $options -WindowStyle Hidden -PassThru -RedirectStandardError $diagnostics
    if ($Scenario -eq 'Smoke') {
        $probe = [Text.Encoding]::ASCII.GetBytes('Ruzoid loopback check')
        foreach ($i in 1..3) {
            Start-Sleep -Milliseconds 750
            [void]$sender.Send($probe, $probe.Length, $destination)
        }
    } else {
        Write-Host "Starting $Scenario capture for up to $Seconds seconds. Filter: $filter"
    }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Dumpcap failed. See $diagnostics" }
    $rows = & $tshark -n -r $capture -T fields -e frame.number -e frame.time_relative -e udp.srcport -e udp.dstport -e udp.length
    if ($LASTEXITCODE -ne 0) { throw "TShark could not read $capture" }
    if (-not $rows) { throw "No packets matched. Check $diagnostics" }
    @("frame`tseconds`tsource_port`tdestination_port`tudp_length") + @($rows) |
        Set-Content -LiteralPath (Join-Path $run 'timing.tsv') -Encoding ascii
    [PSCustomObject]@{ Capture = $capture; Frames = @($rows).Count }
} finally {
    if ($sender) { $sender.Dispose() }
    if ($receiver) { $receiver.Dispose() }
}
