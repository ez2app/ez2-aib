<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- DRAFT (11-08, C2): user-facing text — Andy reads it before the release is published. -->
# Installing aibd (preview)

aibd is the Rust version of the AIB background service. **This is a preview**: it runs next to the
Python `aib`, it does not replace it, and it is not on PyPI.

| Your computer | File |
|---|---|
| Mac with Apple Silicon (M1 or later) | `aibd-<version>-aarch64-apple-darwin` |
| Mac with an Intel processor | not in this preview yet (no Intel machine to verify it on) |
| Windows x64 (tested on GitHub's Windows machines; real-PC acceptance in progress) | `aibd-<version>-x86_64-pc-windows-msvc.exe` |

All files and `SHA256SUMS` are on the release page:
`https://github.com/ez2app/ez2-aib/releases/tag/aibd-v<version>`

**The files are not signed** (Apple and Windows signing are not set up yet). macOS and Windows may warn
you; the steps below check the file against `SHA256SUMS` before you run it.

## macOS

> **0.2.0-preview.20 is not published yet.** Until it is, paste the block from the
> [0.2.0-preview.19 release page](https://github.com/ez2app/ez2-aib/releases/tag/aibd-v0.2.0-preview.19) instead,
> or change the version in the block below to `0.2.0-preview.19`.

```sh
V=0.2.0-preview.21
F=aibd-$V-aarch64-apple-darwin
C=aib-capture-$V-aarch64-apple-darwin
B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v$V
cd ~/Downloads \
  && curl -fLO "$B/$F" && curl -fLO "$B/$C" && curl -fLO "$B/SHA256SUMS" \
  && grep " $F\$" SHA256SUMS | shasum -a 256 -c - \
  && grep " $C\$" SHA256SUMS | shasum -a 256 -c - \
  && chmod +x "$F" && chmod 555 "$C" && mkdir -p ~/.local/bin \
  && mv "$C" ~/.local/bin/aib-capture && mv "$F" ~/.local/bin/aibd \
  && ~/.local/bin/aibd --version && ~/.local/bin/aibd selfcheck
```
Paste it as one block. If a download fails or the checksum does not match, it stops there: nothing is installed
and nothing is run.

`aib-capture` is the small program that takes screenshots (📸 / 🎥) for aibd. It is built for this exact aibd and
must sit next to it, in the same folder; it is the only one you allow under System Settings → Privacy & Security →
Screen & System Audio Recording (Screen Recording on some Macs), and you tick it yourself (AIB never does). After each update macOS sees a new aib-capture, so you
tick it again. Without it aibd works, but screenshots are unavailable. To type plain `aibd`, add `~/.local/bin` to your PATH; the full path `~/.local/bin/aibd` works too.

Downloaded with a browser instead of `curl`? macOS marks the file; after the checksum says OK, remove the mark
with `xattr -d com.apple.quarantine ~/.local/bin/aibd ~/.local/bin/aib-capture`.

## Windows (PowerShell)

> **0.2.0-preview.20 is not published yet.** Until it is, change the version in the block below to
> `0.2.0-preview.19`. The Windows block on the [0.2.0-preview.19 release page](https://github.com/ez2app/ez2-aib/releases/tag/aibd-v0.2.0-preview.19)
> is for Command Prompt (cmd): do not paste it into PowerShell.

```powershell
$ErrorActionPreference = "Stop"
$V = "0.2.0-preview.21"
$F = "aibd-$V-x86_64-pc-windows-msvc.exe"
$B = "https://github.com/ez2app/ez2-aib/releases/download/aibd-v$V"
$D = "$env:LOCALAPPDATA\aibd"; New-Item -ItemType Directory -Force $D | Out-Null
Invoke-WebRequest "$B/$F" -OutFile "$D\aibd.exe"
Invoke-WebRequest "$B/SHA256SUMS" -OutFile "$D\SHA256SUMS"
$line = Select-String -SimpleMatch " $F" "$D\SHA256SUMS" | Select-Object -First 1
if (-not $line) { Remove-Item "$D\aibd.exe"; throw "$F is not in SHA256SUMS — file removed" }
$want = ([regex]::Match($line.Line, '^[0-9a-fA-F]{64}')).Value.ToLower()
$got = (Get-FileHash "$D\aibd.exe" -Algorithm SHA256).Hash.ToLower()
if (-not $want -or $want -ne $got) { Remove-Item "$D\aibd.exe"; throw "checksum does not match — file removed" }
Unblock-File "$D\aibd.exe"
& "$D\aibd.exe" --version
& "$D\aibd.exe" selfcheck
if ($LASTEXITCODE -eq 0) { & "$D\aibd.exe" setup }
```
Paste it as one block. If the checksum does not match it stops and deletes the download; nothing is run.

The last step, `aibd setup`, does the rest without any further commands: it puts the program and its no-window starter in `%LOCALAPPDATA%\AIB`,
starts it when you sign in to Windows, puts an "AIB" shortcut on the desktop and in the Start menu, starts it in the
background (no window) and opens the page. The window you pasted into shows a pairing code (already filled in on the page): confirm as the page asks. Once you are in, you can close that window;
AIB keeps running in the background. Open it with that shortcut from then on; to stop it, press 「結束 AIB」 in the page's settings panel.
(If another `aib` command is already on the computer, none is added — use the shortcut.) Do not run it "as administrator".
If AIB is already running it asks before ending the old copy (only typing y then Enter ends it; Enter alone or anything else does not; open AI seats stop too, your data stays).

If SmartScreen says "Windows protected your PC", that is because the file is not signed. The block above only runs
the file after the checksum matched.

## What `selfcheck` tells you

It prints your platform, what aibd can do there, and every part that is **not verified** on that platform
(for example, on macOS a clean stop of a process tree can never be proven, so that row says `unverified`).
Exit code 0 means no row failed; read the "not verified" lines before relying on a feature.

On Linux in a container, start the container with `--init` (for example `docker run --init …`). Without an init
as the container's first process (aibd itself, or a shell), what stopped seats leave behind may never be cleaned
up; the `pid1_no_init` row says so.

## Auto-advance (自動推進) — macOS

Auto-advance is two more programs from the same release: `aib-drive` works out what each AIB seat can do
next, and `aib-slice` reads the open pull requests it needs. aibd wakes `aib-drive` every 10 minutes.
It needs the Python `aib` with seats already set up; its records go to `~/.ez2-aib/drive/`.

**Installed, it sends nothing.** Its four switches — `nudge`, `open_review`, `notify_fix`, `dispatch` — are off;
each 10-minute round only writes what it *would* send to `~/.ez2-aib/drive/act-dryrun.jsonl`.
`dispatch` is not open in this preview: leave it off.

### Install

> **0.2.0-preview.20 is not published yet.** Until it is, paste the block from the
> [0.2.0-preview.19 release page](https://github.com/ez2app/ez2-aib/releases/tag/aibd-v0.2.0-preview.19) instead,
> or change the version in the block below to `0.2.0-preview.19`.

Run the aibd block above first, then:

```sh
(
  set -e
  V=0.2.0-preview.21
  B=https://github.com/ez2app/ez2-aib/releases/download/aibd-v$V
  cd ~/Downloads && curl -fLO "$B/SHA256SUMS"
  for p in aib-drive aib-slice; do
    F=$p-$V-aarch64-apple-darwin
    curl -fLO "$B/$F"
    grep " $F\$" SHA256SUMS | shasum -a 256 -c -
    chmod +x "$F" && mv "$F" ~/.local/bin/$p
  done
  ~/.local/bin/aib-drive switch 2>&1 | head -1
)
```
Paste it as one block. A failed download or a checksum that does not match stops it before that program is moved.

`aib-slice` reads pull requests with the GitHub CLI from a local clone of the repository your seats work on.
Sign in once and tell auto-advance where the clone is (one line, the full path):

```sh
gh auth login
mkdir -p ~/.ez2-aib/drive && echo "$HOME/<path to your clone>" > ~/.ez2-aib/drive/refresh-repo
```
Without this file the scan is refused, the pull-request part of the list stays unknown, and `open_review` /
`notify_fix` never have anything to send.

Then start aibd at login with auto-advance on. `aibd install` writes `~/Library/LaunchAgents/app.ez2.aibd.plist`
and starts it:

```sh
~/.local/bin/aibd install \
  --env AIBD_DRIVE_WAKE=1 \
  --env AIB_DRIVE="$HOME/.local/bin/aib-drive" \
  --env AIBD_LOG=info \
  --env PATH="$HOME/.local/bin:$HOME/.ez2-aib/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
```

The first time, macOS asks for your fingerprint once (a Mac without Touch ID asks for your login password): that
makes the key aibd uses to pair this Mac's page with you. Later installs check the key and ask nothing.
Pairing and the page's owner asks are on by default on macOS and Windows; nothing needs to be set for them.
`--env AIBD_PAIRING=off` turns pairing off.

Running it again (to update) stops the aibd that is running first, keeps every variable already in the plist
(`--unset-env NAME` takes one out), and loads the new file. It writes `ProcessType` `Standard` (with
`Background`, macOS slows aibd and the programs it starts so much that a round runs past its time limit).

`PATH` starts with `~/.local/bin`, where `aib` is. Without it, aibd's rounds cannot find `aib` and no message
is sent even with a switch on.

Check it runs: within 10 minutes `~/.ez2-aib/drive/act-dryrun.jsonl` has a new line, and
`~/.local/bin/aib-drive next --json` lists no source as `unknown` (`partial` is fine: on a new machine some parts are not complete yet).

### Turn a switch on

```sh
~/.local/bin/aib-drive switch nudge on --by <your seat, 5 letters> --why "<why>"
```
`nudge` reminds a seat of a message still waiting after 5 minutes; `open_review` asks a review seat to review a
pull request that is ready; `notify_fix` tells the author what to fix. Every change is written to
`~/.ez2-aib/drive/switches.jsonl`.

### Stop it

- One kind of message: `aib-drive switch <name> off --by <seat> --why "<why>"`.
- Pause new work, switches kept as they are: `aib-drive switch paused on --by <seat> --why "<why>"`
  (`paused off` to go on). Review requests and fix notices wait; reminders still go out. To send nothing
  at all, turn each switch off.
- aibd itself until the next login: `~/.local/bin/aibd stop`.

### Remove it

```sh
~/.local/bin/aibd uninstall --yes
rm ~/.local/bin/aib-drive ~/.local/bin/aib-slice
```
`aibd uninstall --yes` stops aibd and removes its plist and `~/.local/bin/aibd`; aibd's data folder stays.
Its records in `~/.ez2-aib/drive/` stay; delete that folder yourself if you no longer want them.

Windows: in this preview auto-advance only lists (`aib-drive next`); it does not send and does not start at login.

## Removing it

macOS: `~/.local/bin/aibd uninstall --yes` (if you set up auto-advance, also remove it as above) · Windows: run `& "$env:LOCALAPPDATA\AIB\aibd.exe" setup --uninstall` (removes the start-at-sign-in entry, the "AIB" shortcuts, the PATH entry and the item under Settings > Apps), end `aibd.exe` in Task Manager, then delete `%LOCALAPPDATA%\AIB` and `%LOCALAPPDATA%\aibd` (your data folder `%LOCALAPPDATA%\Ez2\AIB\data` is not one of them and stays)
