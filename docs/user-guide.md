# CW Contest Trainer - User Documentation

A Morse code contest simulator for practicing CW contest operating skills.

## Quick Start

1. Launch the application
2. Press **F1** or **Enter** to call CQ
3. Copy the callsign of responding stations into the **Call** field
4. Press **Tab** or **Space** to move through the exchange fields and enter the received exchange
5. Press **Enter** to log the QSO
6. Repeat!

## Keyboard Shortcuts

| Key | Action |
|-----|--------|
| F1 | Send CQ |
| F2 | Send your exchange |
| F3 | Send TU (thank you) |
| F5 | Send his callsign |
| F8 | Request repeat (AGN/?) |
| F12 | Wipe/clear current QSO |
| Enter | Submit current field (or send CQ when callsign is empty) |
| Tab | Move to next field (Shift+Tab moves backward) |
| Space | Move to next field (Shift+Space moves backward) |
| Esc | Stop your transmission |

Notes:
- If you press **F5** after copying the callsign correctly, the station may acknowledge with **"R R"** instead of repeating the full callsign.

## Settings

Access settings via **File > Settings**. Settings are automatically saved to your system's config directory.

---

## User Settings

### Your Callsign
- **Purpose**: Your amateur radio callsign used during the simulated contest
- **Default**: `N9UNX`
- **Values**: Any valid callsign string

### Your WPM
- **Purpose**: The speed at which your CW transmissions are sent
- **Default**: `32`
- **Values**: 15-50 WPM

### Font Size
- **Purpose**: UI font size for the application
- **Default**: `14.0`
- **Values**: 10.0-24.0

### AGN Message
- **Purpose**: The message sent when you request a repeat from a station
- **Default**: `?`
- **Values**: Typically `?` or `AGN`

### Show Status Line
- **Purpose**: Toggle visibility of the status indicator showing current contest state
- **Default**: `true` (enabled)
- **Values**: true/false

### Show Main Field Hints
- **Purpose**: Show or hide hint text in the main callsign/exchange input fields
- **Default**: `false` (disabled)
- **Values**: true/false

Contest-specific exchange fields (like Name, Zone, Section, or Exchange) are configured under **Active Contest**.

---

## Contest Settings

### Contest Type
- **Purpose**: Select the contest format to simulate
- **Default**: `CWT`
- **Values**:
  - **CQ World Wide (CqWw)**: Exchange is RST + CQ Zone (e.g., `599 05`)
  - **CQ WPX**: Exchange is RST + Serial (e.g., `599 1053`)
  - **ARRL Sweepstakes**: Exchange is serial + precedence + callsign + check + section (e.g., `42 A K5ZD 99 CT`)
  - **CWT**: Exchange is name + number or name + state (e.g., `BOB 123` or `JOE TX`)
  - **ARRL DX CW**: Exchange is RST + exchange (state/province or power) (e.g., `599 CT` or `599 100`)

---

## Active Contest

These fields are defined by the selected contest and can vary by contest type.

### CQ Message
- **Purpose**: The CQ message sent when calling CQ
- **Default**: `CQ TEST`
- **Values**: Any CQ message string

### Callsign File
- **Purpose**: Path to the file containing callsigns for simulated stations
- **Default**: Varies by contest (e.g., `callsigns.txt`, `cwt_callsigns.txt`, `arrldx_callsigns.txt`, `ss_callsigns.txt`)
- **Values**: Path to a contest-appropriate callsign file

**Sweepstakes** uses `ss_callsigns.txt` (Call,Sect,State,CK,UserText). Section and Check are required; State and UserText are ignored.

### Your Exchange
- **Purpose**: Contest-defined exchange fields for your station
- **Examples**:
  - **CWT**: Name + Number/State
  - **CQ WW**: CQ Zone
  - **Sweepstakes**: Precedence + Check + Section (your callsign is included automatically)
  - **ARRL DX CW**: Exchange (State/Province or Power)
  - **CQ WPX**: Serial number

### Serial Range (CQ WPX)
- **Purpose**: Minimum and maximum serial numbers used by calling stations
- **Default**: `1000-2500`
- **Values**: 1-12000 (min must be <= max)

---

## Simulation Settings

### Max Simultaneous Stations
- **Purpose**: Maximum number of stations that can call you at once (pile-up simulation)
- **Default**: `2`
- **Values**: 1-5

### Station Probability
- **Purpose**: How busy the band is. Higher values bring new stations to your frequency more often (on average one every `6 / (Station Probability x Max Simultaneous Stations)` seconds while you are operating). At low values some CQs go unanswered and you have to call again.
- **Default**: `0.7` (70%)
- **Values**: 0.1-1.0

### WPM Range (Min/Max)
- **Purpose**: Speed range for simulated calling stations
- **Default**: `28-36` WPM
- **Values**: 10-50 WPM (min must be <= max)

### Caller Spread (Hz)
- **Purpose**: How far callers are spread around your frequency, as on a real band where nobody zero-beats you exactly. Each caller gets a random pitch up to half this value above or below your tone, so `300` puts callers anywhere within ±150 Hz.
- **Default**: `300` Hz
- **Values**: 100-500 Hz
- **Note**: This is not a filter, and it does not change what you can hear. The receiver's filter is **Receiver Bandwidth** under Audio Settings; see [Caller Spread and the Receiver Filter](#caller-spread-and-the-receiver-filter) for how the two work together. This setting was labelled "Filter Width" in 0.8.0 and earlier; the settings file key, `frequency_spread_hz`, is unchanged.

### Signal Strength Range (Min/Max)
- **Purpose**: Amplitude range for simulated station signals (simulates varying signal strengths)
- **Default**: `0.4-1.0`
- **Values**: 0.1-1.0 (min must be <= max)

### Caller Needs Repeat Probability
- **Purpose**: Probability that a calling station will request you repeat your exchange (sends AGN or ?)
- **Default**: `0.1` (10%)
- **Values**: 0.0-1.0

### Filter Callers by Country
- **Purpose**: Bias the caller pool toward DX or domestic stations using callsign prefix lookups
- **Default**: `false` (disabled)
- **Values**: true/false

### Same Country Probability
- **Purpose**: When filtering is enabled, controls how often callers are from your same DXCC country
- **Default**: `0.1` (10% domestic)
- **Values**: 0.0-1.0 (lower = more DX, higher = more domestic)

**How it works**: Callsigns are mapped to DXCC entities using the embedded `cty.dat` prefix database. When filtering is enabled, the simulator uses this mapping to bias caller selection toward DX or same‑country stations according to the probability setting.

---

## Audio Settings

### Tone Frequency (Hz)
- **Purpose**: The pitch of the CW sidetone
- **Default**: `600` Hz
- **Values**: 400-1000 Hz

### Noise Level
- **Purpose**: Base level of background static/white noise
- **Default**: `0.15`
- **Values**: 0.0-0.5

### Receiver Bandwidth (Hz)
- **Purpose**: Width of the receiver's CW filter, centered on the tone frequency. Narrower values give more focused, resonant noise and cut callers that are off your frequency; wider values let more of both through. Your own sidetone is not filtered.
- **Default**: `350` Hz
- **Values**: 100-1000 Hz

### Receiver Filter Applies to Callers
- **Purpose**: When enabled, callers pass through the receiver filter, so a caller near the edge of the passband is weaker and one outside it is mostly gone. When disabled, the filter shapes only the noise and every caller is heard at full strength wherever it is.
- **Default**: `true` (enabled)
- **Values**: true/false

### Caller Spread and the Receiver Filter

Two settings decide which callers you hear, and they are independent:

- **Caller Spread** (Simulation Settings) decides where callers are: how far above or below your frequency each one sits.
- **Receiver Bandwidth** (Audio Settings) decides what you hear: it is a filter centered on your tone that cuts whatever falls outside it.

Narrowing the receiver does not move the callers or squeeze them closer together. They keep the same pitches, and the ones outside the passband get weaker.

- **Receiver wider than the spread** (the defaults, 350 Hz and 300 Hz): every caller is inside the passband and is heard at close to full strength.
- **Receiver narrower than the spread**: callers near your frequency stay clear, those further out fade, and the furthest are hard or impossible to hear. As a rough guide, with a 100 Hz receiver and a 300 Hz spread only about a third of callers land inside the passband.

A caller you cannot hear is still there. They keep calling, they count toward Max Simultaneous Stations, and they stay until their patience runs out. With a narrow receiver the status line can say a station is calling while you hear nothing, and there is no RIT to go and find them. If that happens often, widen the Receiver Bandwidth, reduce the Caller Spread, or turn off **Receiver Filter Applies to Callers**.

### Master Volume
- **Purpose**: Overall audio volume
- **Default**: `0.7`
- **Values**: 0.0-1.0

### Mute Background Noise During TX
- **Purpose**: Silence background noise while your CW is being sent (makes your transmissions clearer)
- **Default**: `true` (enabled)
- **Values**: true/false

---

## Static/QRN Settings

These settings simulate realistic band noise conditions.

### Crash Rate
- **Purpose**: Frequency of static crashes (lightning-like noise bursts)
- **Default**: `0.3` per second
- **Values**: 0.0-2.0 per second (0.0 disables)

### Crash Intensity
- **Purpose**: Volume/strength of static crashes
- **Default**: `0.4`
- **Values**: 0.0-1.0

### Pop Rate
- **Purpose**: Frequency of clicks and pops
- **Default**: `2.0` per second
- **Values**: 0.0-10.0 per second (0.0 disables)

### Pop Intensity
- **Purpose**: Volume/strength of pops and clicks
- **Default**: `0.3`
- **Values**: 0.0-1.0

### QRN Intensity
- **Purpose**: Level of atmospheric noise rumble (low-frequency noise)
- **Default**: `0.2`
- **Values**: 0.0-1.0

---

## Main Window Controls

The function keys shown across the main window (F1, F2, ... Esc) can also be clicked with the mouse; a click does the same as pressing the key.

### Reset Stats
Clears all QSO counts, points, and session statistics.

### Toggle Static (ON/OFF)
Enables or disables background noise and QRN effects.

### Session Stats
Opens a detailed statistics window showing:
- Total QSOs and accuracy rates
- Callsign and exchange accuracy breakdown
- AGN usage statistics
- Calling station WPM analysis
- Character error analysis (identifies which characters you struggle with)
- Recent QSO history

---

## Exchange Formats by Contest

| Contest | Exchange Format | Example |
|---------|----------------|---------|
| CQ WW | RST + Zone | `599 05` |
| CQ WPX | RST + Serial | `599 1053` |
| Sweepstakes | Serial + Prec + Call + Check + Section | `42 A K5ZD 99 CT` |
| CWT | Name + Number (or Name + State) | `BOB 123` or `JOE TX` |
| ARRL DX CW | RST + Exchange (State/Province or Power) | `599 CT` or `599 100` |

---

## Realism Behaviors

The simulator includes several behaviors that model real contest operating conditions.

### Call Correction

When you enter the wrong callsign for a station, the calling station may or may not correct you:

- **~80% of the time**: The station will send a correction
- **~20% of the time**: The station will just proceed with the wrong call (you'll get a "busted call" penalty)

When a station corrects you, they send their callsign once (75%) or twice for emphasis (25%), e.g., "W1ABC W1ABC".

A station will attempt to correct you up to 2 times before giving up.

These behaviors are controlled by the `[simulation.call_correction]` settings.

### Caller Persistence and Retry Behavior

Stations in the pileup don't robotically call every single CQ. Each caller has a "patience" level (2-5 attempts) determining how many times they'll try before giving up.

**Callers don't always call back-to-back.** Two mechanisms create realistic intermittent calling:

1. **Retry Delay**: After each CQ, callers wait a random delay (200-1200ms) before they're ready to call again. If you send your next CQ quickly, some callers won't be ready yet.

2. **Call Probability**: Even when ready, callers may "sit out" a round:
   - Patience 2: 60% chance to call each round
   - Patience 3: 70% chance to call each round
   - Patience 5: 90% chance to call each round

This models real operator behavior—pausing to tune around, waiting for the pileup to thin, or timing their call strategically.

More patient callers are more persistent, but even they exhibit natural variation. A caller with patience 3 might call on rounds 1 and 3, skipping round 2 entirely.

### Repeats and Silence

A pileup never comes back the same way twice. Each caller's reaction time varies a little every time they call, so when you repeat a CQ or send **?** the order and overlap shift. When you send **?** to a pileup, now and then one of the callers stays quiet that time.

You can also just say nothing. Callers who hear nothing for a couple of seconds (1.5-4 s) send their call again on their own, and once one does, the others follow. This uses up their patience, so a caller you keep waiting eventually leaves; if they all leave, you are back to calling CQ. Typing does not hold them off, only transmitting does.

These behaviors are controlled by the `[simulation.pileup]` settings.

---

## Configuration File

Settings are stored in TOML format at:
- **Linux**: `~/.config/contest_trainer/settings.toml`
- **macOS**: `~/Library/Application Support/contest_trainer/settings.toml`
- **Windows**: `%APPDATA%\contest_trainer\settings.toml`

Settings are automatically saved when changed in the UI.
