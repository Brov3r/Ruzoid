<#
.SYNOPSIS
Starts one side of the isolated local Project Zomboid reference session.
.DESCRIPTION
Checks the installed Steam build and uses a separate cache for each role.
Run the server first and keep its interactive console open. Use -WhatIf to
check the launch paths without creating profiles or starting the game.
.PARAMETER Role
Server uses the bundled JVM on loopback. Client starts the stock executable.
.OUTPUTS
The server writes its own console output. A failed preflight throws an error.
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Server', 'Client')]
    [string]$Role
)

$ErrorActionPreference = 'Stop'
$steamApps = Join-Path ${env:ProgramFiles(x86)} 'Steam\steamapps'
$root = Split-Path -Parent $PSScriptRoot
$profileDir = Join-Path $root ('captures\nosteam\' + $Role.ToLowerInvariant())

if ($Role -eq 'Server') {
    $app = '380870'
    $build = '27379959'
    $dir = Join-Path $steamApps 'common\Project Zomboid Dedicated Server'
    $exe = Join-Path $dir 'jre64\bin\java.exe'
    $jar = Join-Path $dir 'java\projectzomboid.jar'
} else {
    $app = '108600'
    $build = '27379912'
    $dir = Join-Path $steamApps 'common\ProjectZomboid'
    $exe = Join-Path $dir 'ProjectZomboid64.exe'
    $jar = Join-Path $dir 'projectzomboid.jar'
}

$manifest = Join-Path $steamApps "appmanifest_$app.acf"
if (-not (Select-String -LiteralPath $manifest -Pattern ('^\s*"buildid"\s+"' + $build + '"\s*$') -Quiet)) {
    throw "Steam build changed for $Role. Check docs/protocol/VERSION.md before running."
}
foreach ($file in $exe, $jar) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing $file" }
}
if (-not $PSCmdlet.ShouldProcess($exe, "Start $Role with -nosteam and cache $profileDir")) { return }

[void][System.IO.Directory]::CreateDirectory($profileDir)
Push-Location -LiteralPath $dir
try {
    if ($Role -eq 'Server') {
        # The supplied no-Steam batch file does not forward cache or binding options.
        $jvm = @(
            '-Djava.awt.headless=true', '-Dzomboid.steam=0', '-Dzomboid.znetlog=1',
            '-XX:+UseZGC', '-XX:-CreateCoredumpOnCrash', '-XX:-OmitStackTraceInFastThrow',
            '-Xmx16g', '-Djava.library.path=natives/', '-cp', 'java/;java/projectzomboid.jar'
        )
        & $exe @jvm zombie.network.GameServer -nosteam "-cachedir=$profileDir" -servername RuzoidReference -ip 127.0.0.1 -statistic 0
        if ($LASTEXITCODE -ne 0) { throw "Reference server exited with code $LASTEXITCODE." }
    } else {
        Start-Process -FilePath $exe -WorkingDirectory $dir -ArgumentList '-nosteam', ('"-cachedir=' + $profileDir + '"')
    }
} finally {
    Pop-Location
}
