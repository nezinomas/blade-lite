# blade-lite

A small, fast replacement for Razer Synapse on one laptop: the
**Razer Blade 18, RZ09-0529**. It is written in Rust and runs on Windows 11.

It is one app: a tray icon with a flyout, plus a one-page settings window.
It talks straight to the laptop's controller over USB HID. There are no
background services, no account and no cloud.

> **Status:** works on the author's laptop; some laptop checks are still
> open (see "Still to check on the laptop" in [docs/PLAN.md](docs/PLAN.md));
> the installer is not published (see [Install](#install)).
> **Use it at your own risk.** It sets the fans and the power limits of an
> expensive laptop. Read [Known limits](#known-limits) and
> [If the fans are stuck](#if-the-fans-are-stuck) first.

## Why

Synapse is heavy. It runs several services, wants an account, and uses memory
and CPU all the time just to set a few things on the laptop.

This app does only those few things. The targets are:

- About 0% CPU while the window and flyout are closed. With no view open the
  app still reads the CPU and GPU temperature and the charger each 10 s
  (each 2 s while a manual Custom fan runs). These reads can send: Balanced
  on a weak charge, a failed preset again, and the fan guard's full speed.
  A 1 s tick also reads Num Lock, the mic mute and the power source.
- Under 25 MB of RAM with just the tray running, and under 50 MB with the
  window open.
  Measured 2026-11-16 (ticket 226, private memory): 24 MB with just the
  tray, 37 MB with the window open and after it was closed.
- Starts at login, needs no admin rights, and works with Synapse and its
  driver removed.

## Supported hardware

Only one model is supported. Other Razer laptops and devices are out of scope.

| Field | Value |
| --- | --- |
| Model | Razer Blade 18 2025, RZ09-0529 (SKU RZ09-05299ER4) |
| Controller | USB HID, vendor `1532`, product `02C7` |
| Controller firmware | 1.6 (on this laptop); 1.7 is listed from r-helper, not checked here. Another version, or a failed read, shows a warning; the app still sends |
| Tested BIOS | 2.01 (2025-08-04) |
| OS | Windows 11 Home 26H2 (build 26300). Mica needs 22H2 or newer |

Everything model-specific is in one model profile
(`crates/razer-proto/src/profile.rs`), so another model would be a new
profile. Only the Blade 18 2025 has one.

## Features

| Feature | Where |
| --- | --- |
| Refresh rate: 60 / 120 / 240 Hz (440 Hz in 1920×1200 mode) | Display |
| Switch to 60 Hz on battery, the old rate back on the charger | Display |
| Native display mode: 3840×2400 at 240 Hz or 1920×1200 at 440 Hz (after a restart) | Display |
| Presets: Silent, Balanced, Performance, also on battery or a weak charge (anything but the Razer charger's reply, such as a USB-C monitor) | Performance |
| Custom preset: CPU boost, GPU boost, manual fan or auto; only on the Razer charger | Performance |
| Battery charge limit (80%) and battery health | Performance |
| Keyboard brightness and a static colour (swatches and a custom colour) | Keyboard and touchpad |
| Lid logo light, vapor chamber light | Keyboard and touchpad |
| Touchpad on/off, with the touchpad key lit to match | Keyboard and touchpad |
| Export, import and reset of the settings | Settings |
| Live readings: CPU and GPU temperature and load, both fans, battery, power draw | Header card |
| The power-mode key steps the preset; a popup shows it | Keyboard |
| Fn + mic mutes the Windows default mic and lights the key | Keyboard |
| Fn + F10 / F11 keyboard brightness is followed by the app | Keyboard |
| Heat warning: a popup when the CPU or GPU stays too hot | Popup |
| Fan guard: a manual Custom fan goes to full speed when the CPU or GPU gets hot | Background |

**Not planned:** lighting effects, per-key colour, global hotkeys, cloud
profiles, GPU mode (no switch on the controller; the NVIDIA app handles it),
and other Razer devices.

## UI

The look follows Windows 11 Settings, so the app feels like part of Windows.

- **Light theme**, the Windows accent colour, **Mica** backdrop, Fluent
  controls and Segoe UI Variable.
- **Tray flyout:** a plain list like the Wi-Fi flyout: preset, refresh rate,
  "Switch to 60 Hz on battery", keyboard brightness, touchpad, "Reset to
  Balanced" and "Open window".
- **Tray menu:** Open window, Start with Windows, and Quit.
- **Window:** one scrolling page, like Settings > System > Display. A header
  card shows the laptop, a plugged-in or battery pill and the live readings.
  Below it are the groups.
- Closing the window hides it to the tray. **Quit** in the tray menu ends the
  app and sends Balanced (Silent stays Silent), with a manual fan set to
  auto first while Custom runs. See the limits below.
- **For an installer:** `blade-lite.exe --quit` asks the running copy to
  quit as Quit does and waits for it to end; `blade-lite.exe --reset`, with
  no copy running, sets the fans to auto and sends Balanced. Each must be
  the only argument; any other argument starts nothing. They show no
  window or box. Exit codes (the log says why):
  - 0: it worked.
  - 1: it failed.
  - 2 (`--quit` only): the copy may be quitting but has not ended within
    140 s, or an error came while it may be quitting. Don't end it. Run
    `--quit` again until it gives 0 or 1, then run `--reset`.

  See [docs/recovery.md](docs/recovery.md).

The UI toolkit is [Slint](https://slint.dev) with its Fluent style.

## Known limits

- One model only (above). Firmware 1.6 is checked on this laptop; 1.7 is
  listed but not checked here.
- If the app is ended in Task Manager (a kill), it sends nothing: a manual
  Custom fan, the fan guard's full speed or Performance keeps running with
  no app to watch it. A crash during the start is the same (ticket 164).
- Quit on battery or a weak charge sends only Balanced's mode write; whether
  that alone ends a manual fan is not checked (laptop check 12).
- A shutdown, restart or sign-out tries to send the same as Quit; not checked
  on the laptop (laptop check 23), and rarely nothing goes (ticket 159).
- A login start that can't open the controller shows a box once and keeps
  trying every 30 s, with no tray icon until it opens; a start by hand meanwhile
  does nothing (ticket 153).
- While Razer's own software runs, the app warns, and the fan guard and the
  background reads are off, but clicks and the power-mode key still send.
  With no guard, Custom then runs with the fans on auto, not a manual fan
  (the saved fan comes back once it is gone). Any program whose name starts with `rz`
  counts. While it sees a Razer updater, it sends nothing, Quit too. The
  updater check goes by name and is a guess (no updater was seen yet).
- The heat warning and the "Fans" popup may not show over a full-screen game
  (ticket 155). The fan guard's GPU part is not checked on the laptop (laptop
  check 19). A GPU whose reads fail never turns the guard on (ticket 163).
- Other Razer chargers and strong USB-C chargers are not checked; they may
  count as weak (only Silent and Balanced).
- Other tools that drive the same controller are not checked beside it:
  r-helper, razer-ctl, OpenRGB, SignalRGB. HWiNFO and MSI Afterburner are not
  checked yet either (laptop check 25). Don't run them at the same time.
- With Num Lock on, the power-mode key (Fn + numpad Enter) also gives Windows
  a plain Enter: the keyboard sends it, not the app. It presses whatever has
  the focus, such as a tile in the Win + A panel or a dialog's default button
  (ticket 198).
- Only one Windows user can run it at a time (not checked with two users;
  tickets 148 and 149).

## If the fans are stuck

If the fans stay fast or slow, or Custom stays on battery, see
[docs/recovery.md](docs/recovery.md).

## If the keyboard lights go off or blink

Windows lets the Razer USB device (keyboard, lights and fan controller) sleep
a few seconds after its last use. This is USB selective suspend. At each wake
the controller drops the keyboard lights: they go off when the laptop is
idle, blink each 10 s with the app in the tray, or show the colour cycle
(tickets 202 and 204). On this laptop suspend was on for this device.

Run this once in an admin PowerShell, with Blade Lite quit (tray, Quit) and
no `blade-dev` or `cargo hw` test running:

```powershell
powershell -ExecutionPolicy Bypass -File tools\Set-RazerUsbSuspend.ps1
```

It sets `SelectiveSuspendEnabled` to 0 on the device's 4 USB interfaces and
restarts the device (the keyboard and lights go off for a moment). It prints
each old and new value. It changes nothing if it does not find exactly the
Blade 18's 4 interfaces, or if a value is not 0 or 1. The setting is kept in
the registry, so it should stay after a restart of Windows (not checked on
the laptop yet, laptop check 48). If Windows sets the device up
again (a driver reinstall, for example), the value may go back to 1; then run
the script again. The script prints "already" when there is nothing to do.
The awake device may use more battery, in sleep too (not measured yet,
laptop check 48). It can also keep Windows out of its deepest sleep state:
Microsoft says the USB controller powers down in Modern Standby only once
all its devices are in selective suspend, and in one sleep Windows logged
the Razer device as "draining system power" and removed and re-added it
(ticket 242, `docs/NOTES.md`). OpenRazer's
Linux driver turns suspend off for Razer keyboards, but leaves it on for
Blade laptops, with no reason given; no source here says why.

To put it back as it was (suspend on):

```powershell
powershell -ExecutionPolicy Bypass -File tools\Set-RazerUsbSuspend.ps1 -Undo
```

## How it is built

Work goes in small stages and tickets, listed in [docs/PLAN.md](docs/PLAN.md).
Each one is built test first (red, green, refactor), then checked by
reviewers before it is merged. Laptop facts are in
[docs/NOTES.md](docs/NOTES.md), and the coding rules in
[CODING_STANDARDS.md](CODING_STANDARDS.md).

Hardware sits behind small traits (`Transport`, `Controller`, `DisplayApi`,
`Registry`, `KeyInjector`, `Sensors` and others). Most have a fake, so almost
every test runs on any Windows machine without a Blade. The window, flyout
and popup are drawn off screen over the fakes (the sensors are still the real
ones, ticket 163), clicked by script, and compared with saved pictures. Tests that need the real laptop
are marked `#[ignore]` and run by hand, one at a time (alias in
`.cargo/config.toml`). `cargo hw` runs only the test named, by its exact
name; with no name it runs nothing. The tests that run the fans on manual
also need `BLADE_FAN_TEST=1`. "1 passed" alone does not mean your test ran:
a name no test has runs nothing, and a test without its switch skips. Look
for your test's own `test <name> ... ok` line and its output; `cargo hw`
prints the names it was asked for, and "skipped" for a skipped test:

```bash
cargo hw <test name>
```

A test that changes the fans or the preset starts a helper first. If the
test crashes, or its own put-back fails, the helper sends Custom with the
fans on auto and the lowest boosts, then Balanced, once the test program
ends. It writes what it did to `target/tmp/hw-put-back.log`.

After a stopped `cargo hw` (Ctrl+C, a closed terminal, a killed cargo) the
fans may stay manual: cargo ends the helper with the test. Then run
`blade-lite.exe --reset` (with no Blade Lite running). It sends the same two
steps as the helper.

The main checks (CI also runs `cargo deny check`, the capture script tests
and a build on the oldest supported Rust):

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

### Crates

| Crate | Job |
| --- | --- |
| `razer-proto` | Builds and parses packets, the checksum, the command table and the model profile. No I/O |
| `razer-device` | The `Transport` trait, the HID transport, reads again on Busy (never sends again), opens the controller again after its handle dies |
| `blade-core` | Presets, Custom, config (TOML in `%APPDATA%\blade-lite`), apply, power and charger rules, sensor polling |
| `platform` | All Windows calls. The only crate allowed `unsafe` |
| `ui` | View models, the heat warning and the fan guard (unit-tested) |
| `blade-lite` (exe) | The tray app, its window and flyout. One copy at a time, starts at login |
| `blade-dev` (exe) | Developer tool for single commands. Not for users |

## Install

To install, build it on your own PC, or ask the owner of this repo for the
installer. The installer is not published here.

To build it, you need Rust (1.92 or newer) and Inno Setup 6. Run this in the
repo's root folder (the setup takes its version from the exe, which takes it
from `Cargo.toml`):

```powershell
cargo build --release --locked -p blade-lite
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" installer\blade-lite.iss
```

That is where `winget install --id JRSoftware.InnoSetup -e --scope user`
puts Inno Setup. A machine-wide install has it in
`C:\Program Files (x86)\Inno Setup 6`.

Then run `target\installer\blade-lite-setup-<version>.exe`.

- It installs for your Windows user only, with no admin rights, into
  `%LOCALAPPDATA%\Programs\Blade Lite`, and adds a Start menu item.
- At the first install, "Start Blade Lite when I sign in" sets up
  autostart (the same as the tray menu's "Start with Windows"). An upgrade
  keeps what the tray menu set.
- An upgrade first quits the running Blade Lite with `--quit`, so it sends
  its quit preset, then sets the fans to auto with `--reset` (see "For an
  installer" above). If Blade Lite is still quitting, such as with its tray
  menu open, the installer asks you to close the menu and retry; it never
  ends a copy that is quitting. A copy that does not answer is ended, and
  `--reset` then sets the fans to auto.
- Installing an older version asks first: it forgets the settings it does
  not know the next time it saves them.
- Each Windows user installs it for themselves, but only one copy runs on
  the PC at a time. A second user's copy ends at once (not checked with two
  users).

To uninstall, use Settings > Apps > Installed apps > Blade Lite. It quits
Blade Lite and sets the fans to auto as an upgrade does, removes the
autostart, and asks whether to delete your settings and the log
(`%APPDATA%\blade-lite`); only Yes deletes them. A silent uninstall keeps
them. These stay as
they are:

- The laptop keeps the charge limit, the keyboard colour and the screen's
  native mode. The lid logo comes on again at the next sleep.
- If you turned the touchpad off, Windows keeps it off.
- If you hid the Razer drivers from Windows Update, run
  `tools\Block-RazerDriverUpdates.ps1 -Undo` to show them again.
- If you turned USB suspend off, run `tools\Set-RazerUsbSuspend.ps1 -Undo`.

### Unsigned installer and SmartScreen

The installer is **not code-signed**. Windows SmartScreen may show
"Windows protected your PC" the first time you run it.

1. Click **More info**.
2. Click **Run anyway**.

Only do this for an installer you built yourself or got from the owner of
this repo.

### Removing Synapse

The app is made to run with Synapse and its Razer Control Device driver
removed. Step-by-step removal and rollback notes will be added later. Make a restore point and keep the Synapse installer first.

## Credits

This app ports code and protocol facts from other open-source projects.
Their notices are in [NOTICE](NOTICE), and their full licence texts are in
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

### Reused code

| Project | Licence | What we use |
| --- | --- | --- |
| [r-helper, Blade 18 fork](https://github.com/brandonjank/r-helper) by brandonjank | MIT | The 02C7 support: interface, transaction ID, command table, fan channels, sensor reads and its [capability notes](https://github.com/brandonjank/r-helper/blob/main/docs/razer-controller-capabilities.md). It is a fork of [Fatalution/r-helper](https://github.com/Fatalution/r-helper) (MIT) |
| [razer-ctl](https://github.com/tdakhran/razer-ctl) by tdakhran | MIT | The laptop command set (performance modes, boost, fans, brightness), packet code and reverse-engineering notes |

### Used as documentation only (no code copied)

| Project | Licence | What we learn from it |
| --- | --- | --- |
| [OpenRazer](https://github.com/openrazer/openrazer) | GPL | The 90-byte report format and lighting commands |
| [razer-laptop-control-no-dkms](https://github.com/Razer-Linux/razer-laptop-control-no-dkms) | Not yet checked | A second source for fan and power commands |
| [G-Helper](https://github.com/seerge/g-helper) | GPL-3.0 | The product idea: a small tray app that replaces a heavy vendor suite (ASUS) |

### Dependencies

The main crates the app uses. `cargo deny` (`deny.toml`) checks the licences
of every crate in CI.

| Crate | Use |
| --- | --- |
| [slint](https://slint.dev) | UI toolkit (royalty-free licence for desktop apps, with attribution) |
| [hidapi](https://crates.io/crates/hidapi) | USB HID transport |
| [windows](https://crates.io/crates/windows) and [windows-sys](https://crates.io/crates/windows-sys) | Windows APIs (display, power, DWM, registry, devices, audio) |
| [tray-icon](https://crates.io/crates/tray-icon) | The tray icon and its menu |
| [nvml-wrapper](https://crates.io/crates/nvml-wrapper) | GPU temperature and load |
| [serde](https://crates.io/crates/serde) and [toml](https://crates.io/crates/toml) | Config file |
| [thiserror](https://crates.io/crates/thiserror) | Errors |

## Licence

MIT. See [LICENSE](LICENSE).

Razer, Synapse and Blade are trademarks of Razer Inc. This project is not
made by, or connected to, Razer.
