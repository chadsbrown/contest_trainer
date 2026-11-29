# Contest Trainer State Machine

This document describes the state machine that governs the contest simulation flow. It serves as both a developer reference and context for understanding the application behavior.

## Overview

The contest trainer simulates a CW (Morse code) contest QSO flow. The user calls CQ, stations respond, and the user exchanges information with them. The state machine manages all the transitions between these phases.

## Architecture

### Design Philosophy: Information-Driven State Machine

The state machine uses an **information-driven** design rather than an action-driven one. Instead of having many states that encode every possible action combination (which led to 27+ states), we have:

1. **Minimal states** (~9 states) that describe *who is transmitting/waiting*
2. **Rich context** (`QsoContext`) that tracks progress and situation details
3. **Progress tracking** (`QsoProgress`) that records what information has been exchanged

This design enables:
- Flexible user actions (F2/F5/F8 available in more contexts)
- Graceful recovery from TX interruptions
- Clean architecture for future 2BSIQ mode (two independent state machines)

### Key Components

- **ContestState**: Minimal enum (~8 states) describing who is transmitting
- **QsoContext**: Holds all QSO state data (callers, correction status, timers)
- **QsoProgress**: Tracks what information has been sent/received
- **CallerResponse**: Determines how a caller responds based on what they've heard
- **CallerManager**: Manages a persistent queue of callers with patience/retry behavior
- **ActiveCaller**: Wrapper around StationParams for a station currently in play
- **InputField**: Tracks whether user is in Callsign or which Exchange field index is focused

### Audio Events

Two types of audio events drive state transitions:
- **UserSegmentComplete(id, type)**: A segment of user's message finished (updates QsoProgress)
- **UserMessageComplete(id)**: User's transmission finished (CQ, exchange, TU, AGN)

Every user message gets a `MessageId`. The app remembers the id of the message currently on the air and ignores events carrying any other id, so a message that was stopped (Escape) or replaced (another key pressed mid-transmission) can never advance the state. A stopped message emits no completion event.

Nothing waits on a station finishing its transmission; see `StationTransmitting` below.

## Data Structures

### QsoProgress - Tracks Communication Status

```rust
pub struct QsoProgress {
    /// We have completed sending the caller's callsign
    pub sent_their_call: bool,
    /// We have completed sending our exchange
    pub sent_our_exchange: bool,
}
```

The `QsoProgress` struct is updated by `UserSegmentComplete` events from the audio engine, which fire when each segment of a user message finishes playing. This enables accurate tracking even if a transmission is interrupted.

### QsoContext - Holds All QSO State Data

```rust
pub struct QsoContext {
    pub progress: QsoProgress,
    pub current_caller: Option<ActiveCaller>,
    pub active_callers: Vec<ActiveCaller>,
    pub correction_in_progress: bool,
    pub correction_attempts: u8,
    pub wait_until: Option<Instant>,
    pub callsign_repeat_request: Option<CallsignRepeat>,
    pub caller_exchange_sent_once: bool,
}

pub enum CallsignRepeat {
    Required,       // caller sends their callsign again
    MayAcknowledge, // we sent it correctly: caller may send "R R" instead
}
```

Key fields:
- `current_caller`: The single caller we're currently working with
- `active_callers`: All callers responding (for pileup situations)
- `correction_in_progress`: Whether the station is correcting the user's callsign copy. Lasts until the right call is sent (Enter or F5) or the caller gives up correcting.
- `callsign_repeat_request`: A one-shot request, set by F5/F8, for the caller to repeat their callsign. The next station response takes it, whoever gives it, so it cannot carry over to a later transmission.
- `caller_exchange_sent_once`: Tracks whether the caller has already sent their exchange in this QSO; used to suppress random AGN requests after the first exchange.

The context is reset when a QSO is logged, when a TU ends with no tail-ender, and when CQ is sent, so a worked station is never left in play.

### Where Updates Happen in Code

- `process_audio_events()` in `src/app.rs`: Updates `sent_their_call` and `sent_our_exchange` on `UserSegmentComplete` for the current message.
- `handle_callsign_submit()` in `src/app.rs`: Selects the current caller and decides whether they will correct us.
- `handle_exchange_submit()` in `src/app.rs`: Logs the QSO and resets the context.
- `handle_f5_his_call()` / `handle_callsign_agn_request()` in `src/app.rs`: Set `callsign_repeat_request`.
- `handle_station_response()` in `src/app.rs`: Takes `callsign_repeat_request`, then uses `correction_in_progress` and `CallerResponse::from_progress()` to decide what the caller does next.
- `stop_user_transmission()` in `src/app.rs`: Escape; see below.

### ContestState - Minimal State Enum

```rust
pub enum ContestState {
    Idle,
    CallingCq,
    WaitingForCallers,
    StationsCalling,
    UserTransmitting { tx_type: UserTxType },
    WaitingForStation,
    StationTransmitting { tx_type: StationTxType },
    QsoComplete,
}
```

### UserTxType - What User is Sending

```rust
pub enum UserTxType {
    Cq,           // CQ call
    Exchange,     // Their call + our exchange (Enter in callsign field)
    CallsignOnly, // Just their callsign (F5)
    ExchangeOnly, // Just our exchange (F2)
    Agn,          // AGN/? request (F8)
    Tu,           // TU (F3 or after logging)
}
```

### StationTxType - What Station is Sending

```rust
pub enum StationTxType {
    CallingUs,      // Station(s) sending their callsign
    SendingExchange,// Station sending their exchange
    RequestingAgn,  // Station sending "AGN" or "?"
    Correction,     // Station correcting user's callsign copy
}
```

## Caller Response Logic

The `CallerResponse` enum determines how a caller responds based on `QsoProgress`, with a context override when needed:

| sent_their_call | sent_our_exchange | CallerResponse |
|-----------------|-------------------|----------------|
| false | false | Confused (resends call or "?") |
| false | true | Confused (unusual case) |
| true | false | RequestAgn (sends "AGN" or "?") |
| true | true | SendExchange (sends their exchange) |

This is implemented in `CallerResponse::from_progress()`.

**Order of decisions in `handle_station_response()`:**

1. **No caller selected** (pileup, nothing matched): the callers send their callsigns again, each with a freshly varied reaction time. Each one stays quiet with probability `repeat_sit_out_probability` (default 0.12); a caller who stays quiet is still there and comes back through the silence rule below
2. **`callsign_repeat_request` pending**: Caller repeats their callsign, or may send "R R" for `MayAcknowledge` (F5 with exact match)
3. **`correction_in_progress = true`**: Caller sends correction (75% once, 25% twice for emphasis); focus returns to the callsign field
4. **Otherwise**: Uses `CallerResponse::from_progress()` to determine response

## State Transitions

### States Overview

| State | Description |
|-------|-------------|
| `Idle` | Waiting for user to start |
| `CallingCq` | User is sending CQ message |
| `WaitingForCallers` | CQ finished, 200ms delay before stations respond (or nobody does: back to `Idle`) |
| `StationsCalling` | One or more stations have sent/are sending callsigns |
| `UserTransmitting { tx_type }` | User is transmitting (type specifies what) |
| `WaitingForStation` | Brief pause (250ms) before station responds |
| `StationTransmitting { tx_type }` | The selected station's turn (type specifies what). Kept after their audio ends, until the user acts |
| `QsoComplete` | QSO logged, TU being sent |

### Main Flow (Happy Path)

```
Idle
  │
  ├─[F1 or Enter (empty)]─► CallingCq
  │                              │
  │                              ▼ [UserMessageComplete]
  │                         WaitingForCallers
  │                              │
  │                              ▼ [300ms elapsed, callers respond]
  │                         StationsCalling
  │                              │
  │                              ▼ [Enter (callsign entered)]
  │                         UserTransmitting { Exchange }
  │                              │
  │                              ├─[UserSegmentComplete(TheirCallsign)]
  │                              │   └─► progress.sent_their_call = true
  │                              │
  │                              ├─[UserSegmentComplete(OurExchange)]
  │                              │   └─► progress.sent_our_exchange = true
  │                              │
  │                              ▼ [UserMessageComplete]
  │                         WaitingForStation
  │                              │
  │                              ▼ [250ms elapsed, CallerResponse::SendExchange]
  │                         StationTransmitting { SendingExchange }
  │                              │
  │                              ▼ [Enter in any exchange field]
  │                         QsoComplete
  │                              │
  │                              ▼ [UserMessageComplete: TU]
  │                         ┌────┴────┐
  │                         │         │
  │                    [no tail]  [tail-ender]
  │                         │         │
  │                         ▼         ▼
  │                       Idle   StationsCalling
  │                              (reaction_delay_ms applied in audio)
```

### F5 - Send His Call (Callsign Only)

F5 always sends only the callsign field contents. It works in any state with active callers.

```
Any state with active callers
  │
  └─[F5]─► (StopAll audio)
           (Select matching caller if found)
           (Exact match: ends any correction; request = MayAcknowledge,
            or none if our exchange was already sent)
           (Otherwise: request = Required)
               │
               ▼
           UserTransmitting { CallsignOnly }
               │
               ▼ [UserMessageComplete]
           WaitingForStation
               │
               ├─[repeat requested]─► StationsCalling (caller repeats their callsign or sends "R R")
               └─[exact match, exchange already sent]─► StationTransmitting { SendingExchange }
```

**Multiple AGN requests for callsign (e.g., user presses F5 three times):**

```
StationsCalling
  │
  └─[F5]─► UserTransmitting { CallsignOnly }
               ▼
           WaitingForStation
               ▼
           StationsCalling (caller repeats)
               │
               └─[F5]─► UserTransmitting { CallsignOnly }
                            ▼
                        WaitingForStation
                            ▼
                        StationsCalling (caller repeats again)
                            │
                            └─[F5]─► ... (can repeat indefinitely)
```

### F8 - Request AGN

F8 asks the station to repeat what they are on: their exchange once they have sent it, their callsign before that. Cursor position does not matter.

**Before the station has sent its exchange (`StationsCalling`, or after a correction / AGN request):**
```
StationsCalling
  │
  └─[F8]─► (StopAll audio)
           (Set callsign_repeat_request = Required)
               │
               ▼
           UserTransmitting { Agn }
               │
               ▼ [UserMessageComplete]
           WaitingForStation
               │
               ▼ [250ms, repeat requested]
           StationsCalling (caller repeats their callsign)
```

**Once the station has sent its exchange (`StationTransmitting { SendingExchange }` state):**
```
StationTransmitting { SendingExchange }
  │
  └─[F8]─► (StopAll audio)
               │
               ▼
           UserTransmitting { Agn }
               │
               ▼ [UserMessageComplete]
           WaitingForStation
               │
               ▼ [250ms, CallerResponse::SendExchange]
           StationTransmitting { SendingExchange } (caller resends exchange)
```

**Multiple AGN requests for exchange:**

```
StationTransmitting { SendingExchange }
  │
  └─[F8]─► UserTransmitting { Agn }
               ▼
           WaitingForStation
               ▼
           StationTransmitting { SendingExchange } (resends)
               │
               └─[F8]─► UserTransmitting { Agn }
                            ▼
                        WaitingForStation
                            ▼
                        StationTransmitting { SendingExchange } (resends again)
                            │
                            └─[F8]─► ... (can repeat indefinitely)
```

### F2 - Send Exchange Only

F2 always sends only the exchange. It works in any state with active callers.

```
Any state with active callers
  │
  └─[F2]─► (StopAll audio)
           (Select matching caller if found)
           (Focus moves to the exchange field)
               │
               ▼
           UserTransmitting { ExchangeOnly }
               │
               ├─[UserSegmentComplete(OurExchange)]
               │   └─► progress.sent_our_exchange = true
               │
               ▼ [UserMessageComplete]
           WaitingForStation
               │
               ▼ [250ms, based on CallerResponse]
           (next state depends on progress)
```

### Call Correction Flow

When user enters wrong callsign:

```
StationsCalling
  │
  └─[Enter (wrong call)]─► 
           (80% chance: correction_in_progress = true)
           (20% chance: no correction, busted call)
               │
               ▼
           UserTransmitting { Exchange }
               │
               ▼ [UserMessageComplete]
           WaitingForStation
               │
               ▼ [250ms, correction_in_progress = true]
           StationTransmitting { Correction }
               │  (Station sends callsign once (75%) or twice (25%))
               │  (Focus returns to the callsign field)
               │  (Status: "Station corrected callsign - fix and press Enter")
               │  (No need to wait for the station to finish)
               │
               ├─[Enter (correct)]─► correction ends, normal flow
               │
               ├─[Enter (still wrong, attempts < max)]─► repeat correction
               │
               ├─[Enter (attempts >= max)]─► correction ends, busted call
               │
               ├─[F5 (correct)]─► correction ends, station sends exchange
               │
               ├─[F5 (still wrong)]─► station repeats callsign
               │
               └─[F8]─► station repeats callsign
```

### Caller Requests AGN Flow

When the caller (station) needs our exchange repeated:

```
WaitingForStation
  │
  └─[~10% chance per CallerResponse::SendExchange (first exchange only)]
           │
           ▼
       StationTransmitting { RequestingAgn }
           │  (Station sends "AGN" or "?")
           │  (Status: "Station requests repeat - press F2")
           │
           └─[F2]─► UserTransmitting { ExchangeOnly }
                        │
                        ▼
                    WaitingForStation
                        │
                        ▼ [CallerResponse::SendExchange]
                    StationTransmitting { SendingExchange }
```

### CQ Restart (Persistent Callers)

When user presses F1 during active QSO:

```
StationsCalling (or any state with callers)
  │
  └─[F1]─► (StopAll audio)
           (CallerManager.on_cq_restart())
           (context.reset())
               │
               ▼
           CallingCq
               │
               ▼ [UserMessageComplete]
           WaitingForCallers
               │
               ▼ [300ms, some previous callers + new callers respond]
           StationsCalling
```

The `CallerManager` handles persistence:
1. Active callers have their attempt count incremented
2. Callers with remaining patience get a retry delay (200-1200ms)
3. Callers who exceeded patience are marked `GaveUp`
4. After CQ completes, surviving callers may respond again

### Escape - Stop Transmission

Escape stops only the user's transmission (stations keep sending) and leaves the state somewhere the user can carry on from:

| State when Escape is pressed | Result |
|------------------------------|--------|
| `CallingCq` | `Idle` |
| `UserTransmitting { Exchange / CallsignOnly / ExchangeOnly / Agn }` | `StationsCalling` (callers still waiting; Enter, F2, F5, F8 all work) |
| `UserTransmitting { Tu }` / `QsoComplete` | `Idle` (a cut-off TU draws no tail-enders) |
| Anything else | Unchanged |

`QsoProgress` keeps whatever segments had finished before the stop, so a caller who heard their call but not our exchange asks for a repeat rather than starting over.

## Key Bindings

| Key | Context | Action |
|-----|---------|--------|
| F1 | Any | Stop all, send CQ (callers may retry) |
| Enter | Callsign field (empty) | Same as F1 |
| Enter | Callsign field (text) | Submit callsign, send call + exchange |
| Enter | Any exchange field | Submit exchange, log QSO |
| F2 | Any (with active caller) | Send exchange only |
| F3 | Any | Send TU |
| F5 | Any (with active caller) | Send his call (callsign only) |
| F8 | Before station's exchange | Request callsign repeat |
| F8 | After station's exchange | Request exchange repeat |
| F12 | Any | Wipe (clear callsign + exchange fields) |
| Tab | Any | Move to next field (Shift+Tab moves to previous field) |
| Space | Any | Move to next field (Shift+Space moves to previous field) |
| Escape | Any | Stop our transmission (does not clear fields); see below |
| Up/Down | Any | Adjust user WPM |

**Focus note:** After entering a callsign, focus moves to the contest-preferred exchange field (first field with `focus_on_enter = true`), otherwise the first exchange field.

**Note on F2/F5:** These now work in any state with an active caller, stopping current audio if needed. This allows recovery from mistakes (e.g., typo the callsign, press Escape, press F5 to resend just the call, then F2 to resend just the exchange).

## Caller Manager

The `CallerManager` maintains a persistent queue of callers:

### PersistentCaller Properties
- `params: StationParams` - Callsign, exchange, WPM, frequency offset, amplitude
- `patience: u8` - How many attempts before giving up (2-5)
- `attempts: u8` - Current attempt count
- `state: CallerState` - Waiting, Calling, GaveUp, Worked
- `ready_at: Instant` - When caller is ready to try again

Note: `reaction_delay_ms` (100-800ms) is stored in `StationParams` and applied as an audio-level delay, creating staggered start times when multiple callers respond.

### CallerState
- `Waiting` - In queue, ready to call
- `Calling` - Currently transmitting
- `GaveUp` - Exceeded patience, left frequency
- `Worked` - Successfully completed QSO

### Key Methods
- `on_cq_complete()` - Select callers to respond to CQ (called once per CQ; may be nobody)
- `on_cq_restart()` - Handle F1 during active callers (increment attempts, set retry delay)
- `on_qso_complete(id)` - Mark caller as worked
- `on_tu_complete()` - After a TU: pileup losers call again, new stations may tail-end

- `on_silence(id)` - A waiting caller has heard nothing: call again (uses an attempt) or give up
- `reaction_delay(usual_ms)` - A caller's reaction time for one call: the usual time plus or minus `reaction_jitter_ms`
- `silence_wait()` - How long a caller listens to a silent frequency before acting
- `sits_out_repeat()` - Whether a caller in a pileup stays quiet when asked to repeat

### Repeat Timing

`reaction_delay_ms` in a caller's `StationParams` is their usual reaction time and never changes. Every time they answer a CQ, a TU or a "?", `ContestApp::caller_calls()` sends a copy with `reaction_delay()` applied (usual time ± `reaction_jitter_ms`, default 200 ms, never below 50 ms). A pileup that calls again therefore comes back in a slightly different order each time, with quick operators still usually first.

### Silence

Callers left waiting do not wait for ever. The audio thread reports `StationsQuiet` when the last station still sending finishes; the app also treats the frequency as quiet after `StopAll`. While the state is `StationsCalling` and the user is not transmitting, `check_caller_silence()` runs every frame:

1. When the frequency goes quiet, each waiting caller draws a deadline `silence_wait()` away (1.5-4 s by default).
2. At a caller's deadline, `on_silence(id)` decides: with attempts left they send their callsign again and use one up; otherwise they leave, and are removed from `active_callers` (and from `current_caller`).
3. When one caller calls again, the others still waiting bring their deadlines forward to 150-700 ms from then, so the pileup re-forms rather than calling one at a time.
4. When the last caller leaves, the context is reset and the state returns to `Idle`.

Any transmission by the user, and any state other than `StationsCalling`, clears the deadlines. Typing does not: callers cannot see it. Silence after a station has sent its exchange is not modelled yet; that station still waits indefinitely.

`StationsQuiet` carries the number of stations started so far. The app counts the transmissions it starts and ignores a report with a lower count, which was sent before its latest `StartStation` took effect.

### Arrivals

Stations find the frequency at random times (a Poisson process) at a rate of `station_probability * max_simultaneous_stations / 6` per second. Arrivals are added whenever a CQ or TU completes, for the time elapsed since the last check (capped at 10 seconds), up to a queue capacity of `ceil(max_simultaneous_stations * 2.5)`. Because the number depends on elapsed time rather than on how often the queue is checked, a quiet band produces unanswered CQs: the state goes back to `Idle` and the user calls again.

### After a TU

A TU is as good as a CQ to anyone listening. Callers left in `Calling` (they lost the pileup) return to `Waiting` and respond with their normal call probability, ahead of stations that have not called yet. Those tail-end with geometric decay (`call_probability * 0.5^slot`).

### Caller Selection and Retry Probability

When `on_cq_complete()` selects which callers respond, two factors determine if a caller participates:

1. **Retry Delay**: After `on_cq_restart()`, each caller gets a random delay (200-1200ms) before they're ready again.

2. **Call Probability**: Even when ready, callers have a probability-based chance to "sit out":
   ```
   call_probability = 0.5 + (patience - 1) * 0.1
   ```
   - Patience 2: 60% chance to call
   - Patience 3: 70% chance to call
   - Patience 5: 90% chance to call

### Call Correction Probability

When a user submits an incorrect callsign:

1. **Correction Decision**: 80% chance the station corrects, 20% just proceeds (busted call)
2. **Correction Format**: Station sends their callsign once (75%) or twice (25%)
3. **Max Attempts**: Station will try to correct up to 2 times before giving up

## Segmented Audio Messages

User messages that contain multiple logical parts (callsign + exchange) are sent as segmented messages:

```rust
let segments = vec![
    MessageSegment {
        content: their_call.to_string(),
        segment_type: MessageSegmentType::TheirCallsign,
    },
    MessageSegment {
        content: exchange,
        segment_type: MessageSegmentType::OurExchange,
    },
];
```

The audio engine tracks segment boundaries and emits `UserSegmentComplete` events as each segment finishes. This allows accurate `QsoProgress` updates even if the transmission is interrupted by Escape.

### MessageSegmentType
- `TheirCallsign` - The caller's callsign
- `OurExchange` - Our exchange info
- `Cq` - CQ message
- `Tu` - Thank you
- `Agn` - AGN request

## Configuration

### SimulationSettings

```toml
[simulation]
max_simultaneous_stations = 2
station_probability = 0.7
wpm_min = 28
wpm_max = 36
frequency_spread_hz = 400.0
amplitude_min = 0.4
amplitude_max = 1.0
agn_request_probability = 0.1
same_country_filter_enabled = false
same_country_probability = 0.1
```

### PileupSettings

```toml
[simulation.pileup]
min_patience = 2
max_patience = 5
retry_delay_min_ms = 200
retry_delay_max_ms = 1200
reaction_jitter_ms = 200            # +/- variation in a caller's reaction time per call
repeat_sit_out_probability = 0.12   # chance a pileup caller ignores a "?"
silence_recall_min_ms = 1500        # shortest wait before calling again unprompted
silence_recall_max_ms = 4000        # longest wait before calling again unprompted
```

The last four have no controls in the settings window; edit the settings file to tune them.

### CallCorrectionSettings

```toml
[simulation.call_correction]
correction_probability = 0.8
max_correction_attempts = 2
```

## Timing Constants

| Delay | Duration | Purpose |
|-------|----------|---------|
| Post-CQ delay | 200ms | Before callers start responding (app-level) |
| Post-user-TX delay | 250ms | Before station responds to user |
| Caller retry delay | 200-1200ms | Before persistent caller tries again |
| Caller reaction time | 100-800ms ± 200ms per call | Per-caller delay applied in audio layer |
| Silence before a caller calls again | 1.5-4s | Waiting callers re-call or leave when the user sends nothing |
| Jump-in after another caller re-calls | 150-700ms | Other waiting callers follow |

Note: Caller reaction time is now applied directly in the audio stream, creating realistic staggered pileup timing where faster operators respond before slower ones. The total minimum delay after CQ is 300ms (200ms app delay + 100ms minimum reaction time).

## Audio Commands

| Command | Description |
|---------|-------------|
| `PlayUserMessageSegmented { id, segments, wpm }` | Play segmented message with progress tracking |
| `StartStation(StationParams)` | Start a station sending CW |
| `StopAll` | Stop all audio (except noise) |
| `StopUser` | Stop the user's transmission only |
| `UpdateSettings(AudioSettings)` | Update audio configuration |

## Audio Events

| Event | Description |
|-------|-------------|
| `UserMessageComplete(id)` | User's transmission finished |
| `UserSegmentComplete(id, type)` | A segment of user message finished |
| `StationsQuiet { started }` | The last station still sending has finished; `started` is how many stations had been started by then |

## Future: 2BSIQ Readiness

This design prepares for 2BSIQ (two radios) by:

1. **Per-radio state**: Each radio gets its own `ContestState` + `QsoContext`
2. **Independent progress**: Each radio has its own `QsoProgress`
3. **Shared constraint**: Only one radio can be in `UserTransmitting` at a time
4. **Clean interruption**: Starting TX on radio B can interrupt radio A

Future 2BSIQ structure:
```rust
struct TwoBsiqApp {
    radio_a: RadioState,  // ContestState + QsoContext
    radio_b: RadioState,
    current_tx: Option<Radio>,
}
```
