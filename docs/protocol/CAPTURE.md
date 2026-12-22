# Local no-Steam capture

Use PowerShell from the workspace root. The [version baseline](VERSION.md)
applies to the client and the dedicated server. Keep both game installations
unchanged. No external servers, port forwarding or new firewall rules are needed.

## Validate the tools

Run the following command with both games closed.

```powershell
.\tools\Start-PzCapture.ps1 -Scenario Smoke
```

The test uses two temporary UDP sockets on IPv4 loopback for four seconds.
On 2026-12-21, Wireshark 5.0.1 with Npcap 1.90 recorded all three test
datagrams with zero drops. TShark read the resulting PCAPNG. This checks
the capture pipeline only.

## Start the reference session

1. In the first PowerShell window, start the official server.

   ```powershell
   .\tools\Start-PzReference.ps1 -Role Server
   ```

   The installed no-Steam batch file does not forward launch arguments.
   The script runs the bundled JVM with the server classpath, a 16 GiB heap
   ceiling, `-nosteam`, `-ip 127.0.0.1`, a private cache and server name
   `RuzoidReference`. If prompted, enter a disposable administrator password
   in the game console. Never pass it on the command line.

2. Wait for the server to report startup, no Steam and the listening port.
   Confirm it is bound locally. Stop if it listens on external interfaces.
   Check for unexpected mods or loaders. In a second PowerShell window run

   ```powershell
   .\tools\Start-PzReference.ps1 -Role Client
   ```

   This launches `ProjectZomboid64.exe` directly with `-nosteam` and a separate
   cache. Do not launch through Avrix. Both launch commands support `-WhatIf`
   to check Steam build IDs and paths without running the game.

3. Check the current `captures/nosteam/server/server-console.txt` and
   `captures/nosteam/client/console.txt` for the target version, no-Steam
   startup and absence of mods. The capture script checks log markers and
   loopback bindings. These checks cannot prove the integrity of the game files.
   Use the direct address `127.0.0.1`, the reported port and a disposable player.
   Do not reuse the administrator account for a player.

## Record separate actions

Run one command at a time in the second window. Wait about one second after
the capture starts, then perform the matching action in the client.

```powershell
.\tools\Start-PzCapture.ps1 -Scenario Status -Seconds 20
```

Query the local server without joining. Then capture the actual join separately.

```powershell
.\tools\Start-PzCapture.ps1 -Scenario Join -Seconds 90
```

Join the local server. Note the furthest visible state and time. Disconnect
cleanly and repeat the join capture once. Use `-Ports` for confirmed non-default
ports. The defaults are 16261 and 16262. The filter keeps only UDP traffic
between IPv4 loopback endpoints on matching locally bound ports.

Each run stops at the first limit reached, either the requested duration,
25,000 packets or the Dumpcap file-size threshold of 32,768 kB. No packets
is a failed observation. Inspect the active mode and bindings before retrying.
Avoid running a second capture during the same action.

## Keep evidence private

Each directory under `captures/nosteam/runs/` contains `traffic.pcapng`,
`dumpcap.log` and, on success, `timing.tsv` with relative times, frame numbers,
UDP ports and UDP lengths. Inspect the drop count and preserve the matching
logs privately before restarting either process. The entire `captures/` tree
is ignored by Git. Never publish raw files or use real credentials.

Two [official no-Steam joins](packets/README.md) confirmed the loopback binding and
capture filter on UDP port 16261. Both used a private server profile with
`UPnP=false` and `Public=false`. Check those settings before starting a fresh
profile. **UNVERIFIED** — the separate status-only scenario and Steam mode.
