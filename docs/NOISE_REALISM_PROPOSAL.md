# Proposal: Realistic Band Noise and Receiver Audio

- **Status:** Phase 1 (noise-generator fixes) with follow-ups, the listening-clip tool, Phase 2 (crackle and crash clusters) and Phase 3 (shared receiver filter) implemented on `improve-noise-realism`. Phase 2 tuning needs a second listen now that the filter is steeper (§4.7). Phases 4–6 are planned (see §5).
- **Delivery:** all phases land on `improve-noise-realism` and ship as one release. Nothing merges to `master` until the work is complete.
- **Last updated:** 2026-11-28 (first draft 2026-11-01)
- **Baseline:** `master` at `b490ffb` (v0.7.0)
- **Scope:** Phase 1 touched only `src/audio/noise.rs` and `src/audio/mixer.rs`. Later phases also touch `src/config.rs`, `src/ui/settings_panel.rs`, caller generation, and possibly station messages. All receiver processing must use the actual device sample rate.

**Listening tests:** see [`NOISE_LISTENING_TEST_PLAN.md`](NOISE_LISTENING_TEST_PLAN.md) for the current test plan, results template, and how to resume.

**Contents:** §1 Background · §2 Status at a glance · §3 Baseline findings · §4 Completed work · §5 Remaining work (in execution order) · §6 Validation plan · §7 Compatibility and migration · §8 Decisions needed · §9 Appendix: measurements

## 1. Background

Users have reported in person (not on GitHub) that the background noise "isn't realistic at all." This document explains why the original noise sounded wrong, records what has been fixed, and plans the remaining changes in phases.

This is one cohesive body of work. Phases are milestones on a single branch, each landing as one or more commits with its own tests, so that intermediate states are reviewable. They are not separate releases or PRs. Intermediate states (for example, Phase 1 without Phase 2's crackle) never reach users, so release notes and settings migration are written once, for the final result.

**Phase numbering changed on 2026-11-02.** Phases are now numbered in the order the work must happen. The shared receiver filter must exist before SNR calibration can be defined against it. Old → new mapping: old 1b crackle and 1d crash clusters → Phase 2; old 3a/3c → Phase 3; old Phase 2 → Phase 4; old 3b → Phase 5; old Phase 4 → Phase 6.

## 2. Status at a glance

| Phase | Work | Findings | Status |
|---|---|---|---|
| 1 | Fix noise generator defects | F1, F6, F7, F9 | **Done** (`9467a9b`) |
| 1-FU | Test robustness, threshold alignment, sample-rate normalization | §4.2 | **Done** (`089fea8`) |
| — | Listening clips tool | §4.5 | **Done** (`4fe0f6e`) |
| 2 | QRN character: crackle stream, clustered crashes | F1 (remainder), F8 | **Done** (`cf5a0cf`, `5fa58ab`); tuning awaits listening (D11) |
| 3 | Shared receiver filter for noise and callers; mixer restructure | F3, F4 | **Done** (§4.7); needs a listening pass |
| 4 | Calibrate SNR; caller strength in dB | F2 | Next; needs D2–D4, D8 |
| 5 | AGC | F5 | Planned |
| 6 | Background QRM (optional) | — | Needs D9 (in or out of this release) |

## 3. Baseline findings (before this branch)

File and line references in this section point to the baseline commit `b490ffb`. The measurements are historical, unseeded snapshots; they are context, not acceptance thresholds. Current seeded numbers are in §9.2.

### 3.1 Baseline audio path

```
NoiseGenerator::next_sample (src/audio/noise.rs:258)
  white -> PinkNoise -> (+ crash + pop) -> 2nd-order bandpass -> * level * floor_mod
                                                                         |
  qrn_sample() (sub-audio sines + UNFILTERED white) * level --------------+--> noise sample

Mixer::fill_buffer (src/audio/mixer.rs:371)
  buffer = noise
  buffer += each caller (pure sine, amplitude 0.4..1.0, NOT filtered)
  buffer += user sidetone
  buffer = soft_clip(buffer * master_volume + dither)
```

Relevant defaults (`src/config.rs:176-198`): `tone_frequency_hz = 600`, `noise_bandwidth = 350`, `noise_level = 0.25`, `master_volume = 0.7`, `crash_rate = 0.4`, `crash_intensity = 0.2`, `pop_rate = 0.6`, `pop_intensity = 0.73`, `qrn_intensity = 0.3`. Caller amplitude defaults are `amplitude_min = 0.4` and `amplitude_max = 1.0` (`src/config.rs:219-220`).

### 3.2 Historical measurements

Baseline `NoiseGenerator` output at 44.1 kHz with `level = 0.25` and the filter set to 600 Hz / 350 Hz. RMS used 20 s; the spectral probe used only the first 5 s.

| Signal | RMS |
|---|---|
| Filtered band noise only (all effects off) | 0.0063 |
| QRN component alone (`qrn_intensity = 0.3`) | 0.0276 |
| Band noise + QRN 0.3 | 0.0283 |
| Full defaults | 0.0283 |

Spectrum in dB (relative, Hann-windowed DFT averaged over 4096-sample frames):

| Freq (Hz) | Band noise only | Band noise + QRN | Full defaults |
|---:|---:|---:|---:|
| 20 | -13.4 | 4.5 | 4.5 |
| 100 | -8.5 | -4.4 | -4.6 |
| 300 | -0.3 | 0.1 | 1.0 |
| 600 | 3.6 | 4.3 | 4.7 |
| 1000 | -4.6 | -2.5 | -2.8 |
| 2000 | -14.9 | -7.1 | -8.9 |
| 5000 | -26.9 | -8.1 | -7.1 |
| 12000 | -42.5 | -9.3 | -9.1 |
| 18000 | -52.9 | -8.5 | -7.8 |

### 3.3 Findings

**F1. QRN added unfiltered broadband hiss and sub-audio wobble (highest impact).** *Fixed in Phase 1; distinctive QRN character remains for Phase 2.*
- `qrn_sample()` (`noise.rs:228-255`) was added **after** the bandpass filter (`:282-284`).
- It contained 0.3 Hz and 0.51 Hz sine waves (below hearing; they only shifted the waveform's DC level, peak 0.084), plus uniform white noise of ±0.3 that was never filtered, so it was flat to Nyquist.
- Total QRN RMS was about 13 dB above the filtered background, but much of that was inaudible sub-audio energy. The flat high-frequency spectrum independently shows the unfiltered hiss path.
- `mod_depth` used a third sine at 0.03 Hz (about 33 s per cycle), so the hiss swelled and faded over about half a minute. 100 ms RMS ranged from 0.0083 to 0.062.

**F2. Signal-to-noise ratio is unrealistically high.** *Open, Phase 4.*
- Callers are full-scale sine waves (`src/audio/morse.rs:75`) scaled by 0.4–1.0 (`mixer.rs:169`).
- Signal RMS is 0.28–0.71 against filtered noise of 0.0063: **about 33–41 dB SNR in the 350 Hz passband**. Even at the slider maximum `noise_level = 0.5` (`src/ui/settings_panel.rs:325`) it is about 27–35 dB.
- These are nominal key-down estimates without QSB. A weak-signal practice preset may want 0–15 dB reference SNR; defaults need listening review against an explicitly defined reference bandwidth.

**F3. The receiver filter is too gentle.** *Open, Phase 3.*
- A single RBJ 2nd-order bandpass (`noise.rs:42-63`), Q = 600/350 ≈ 1.7.
- From the actual coefficients at 44.1 kHz, relative to 600 Hz: about 8.8 dB down at 300 Hz, 6.4 dB at 1 kHz, 23.4 dB at 5 kHz.
- The `PinkNoise` stage (`:80-104`) makes almost no difference inside a passband this narrow.

**F4. Callers bypass the receiver filter.** *Open, Phase 3.*
- Only noise goes through the filter; callers are added unfiltered (`mixer.rs:395-408`). Narrowing `noise_bandwidth` changes only the noise, so it can't be used to pull one caller out of a pileup the way a real receiver filter can.

**F5. No AGC.** *Open, Phase 5.*
- Real receiver gain drops under strong signals and static crashes, then recovers according to threshold, attack, hang and release. Pronounced pumping between characters is not a universal realism requirement.
- The mixer sums sources at fixed levels with only a soft clipper at 0.8 (`mixer.rs:440-450`).

**F6. Noise-floor modulation was effectively zero.** *Fixed in Phase 1.*
- `noise.rs:274-277` picked a new random target **every sample** and smoothed it with a 0.3 Hz one-pole low-pass. The targets averaged out: peak `|noise_floor|` was 0.007, so `floor_mod` stayed within 1 ± 0.0008 at QRN 0.3.

**F7. Pops were square pulses, not impulses.** *Fixed in Phase 1.*
- `pop_sample()` (`noise.rs:217-226`) held a flat DC step for 1–5 ms and ramped down only over the last 5 samples. After the bandpass this sounded like two clicks, one at each edge. The doc comment ("sharp attack, quick decay") didn't match.

**F8. Crashes are uniform noise bursts.** *Open, Phase 2.*
- `maybe_start_crash()` / `crash_sample()` (`:169-214`) produce one burst of uniform white noise with exponential decay over 50–200 ms. A clustered impulsive model is a candidate for a more varied sound; its distribution, timing and level need listening comparison.

**F9. Configured filter was not applied at startup.** *Fixed in Phase 1.*
- `NoiseGenerator::new` hard-coded 600 Hz / 400 Hz (`noise.rs:138`), and the filter was only updated when an `AudioCommand::UpdateSettings` arrived. Users with a non-default tone or bandwidth heard the wrong filter until they changed a setting.

## 4. Completed work

### 4.1 Phase 1: noise generator fixes (`9467a9b`)

| Item | Finding | Change | Regression test (`src/audio/noise.rs`) |
|---|---|---|---|
| 1a | F9 | `NoiseGenerator::new(sample_rate, center_hz, bandwidth_hz)`; `Mixer::new` passes `tone_frequency_hz` and `noise_bandwidth`. | `noise_filter_uses_configured_passband_at_startup` |
| 1b | F1, F6 | Sine oscillators and the post-filter white term removed. QRN is now white excitation added to the band noise **before** the filter. Slow level drift is a gain envelope: a held random target (new target every 0.2–2 s) smoothed by the existing 0.3 Hz one-pole, giving up to ±`6 * qrn_intensity` dB. | `all_noise_effects_are_band_limited_at_supported_sample_rates`, `qrn_produces_slow_background_level_variation` |
| 1c | F7 | Pops are random-polarity exponential excitations, time constant 0.2–0.5 ms, tail of 8 time constants, timed in seconds so energy is comparable at 44.1/48 kHz. Filter ringing is expected. | `pops_decay_immediately_with_comparable_energy_across_sample_rates` |
| 1e | — | Test-only `NoiseGenerator::with_seed(...)` for deterministic tests and probes. | `seeded_noise_is_independent_of_buffer_boundaries` |
| — | — | Diagnostic spectrum report (ignored by default; see §9.2). | `report_noise_spectrum` |

No settings fields were added and saved values are retained.

### 4.2 Phase 1 follow-ups

Found in review on 2026-11-02 and fixed in `089fea8`.

| Item | Change | Regression test |
|---|---|---|
| 20 Hz test margin | Background-only renders measure about −19.3 to −19.7 dB at 20 Hz relative to 600 Hz: the 2nd-order filter's skirt acting on pink-tilted excitation. The old fixed 20 dB threshold passed only because the test used the heavy-effects render. The check now compares the heavy-effects render against a background-only render through the same filter and fails if effects add more than 3 dB of low-frequency energy. (In the §3.2 baseline, QRN raised 20 Hz by about 17 dB relative to band noise alone.) | `all_noise_effects_are_band_limited_at_supported_sample_rates` |
| 5 kHz threshold | The original proposal said "at least 15 dB" but the code asserted `center / 30` (14.8 dB). Thresholds are now written in dB; the check is a true 15 dB. | same |
| Sample-rate normalization | White excitation (background, QRN, crash bursts) is scaled by `sqrt(fs / 44100)` so noise power per Hz is constant. `PinkNoise` adapts its poles and gains to the device rate, keeping each stage's corner frequency and DC gain. Output at 44.1 kHz is bit-identical to `9467a9b` (verified by hashing 10 s of seeded samples with default effects). | `background_level_is_independent_of_sample_rate`, `crash_level_is_independent_of_sample_rate`, `pink_noise_response_is_independent_of_sample_rate` |

The size of the sample-rate error was smaller than first estimated for the background. The fixed pink coefficients made their 1/f components *louder* at higher rates, roughly cancelling the 1/fs loss of the white term. Measured background error before the fix was +0.06 dB at 48 kHz and +0.35 dB at 96 kHz. Pure-white sources had the full 1/fs dependence: crash-dominated renders were −0.24 dB at 48 kHz and −1.37 dB at 96 kHz. After the fix all of these are within ±0.11 dB. The pink-stage response matches the 44.1 kHz design within 0.1 dB up to 1.5 kHz, the highest passband edge the UI allows (it is about −0.1 dB at 3 kHz at 96 kHz).

Noise path after the Phase 1 follow-ups (`s = sqrt(fs / 44100)`; superseded by §4.6):

```
white * s -> PinkNoise(fs) --+
white * s * 0.3 * qrn -------+--> * floor_gain(qrn) --+
crash (white * s) ------------------------------------+--> 2nd-order bandpass -> * level
pop (exponential, timed in seconds) ------------------+
```

### 4.3 Phase 1 acceptance criteria as implemented

These are the thresholds the code actually asserts, measured at the generator output before mixer dither and clipping, after 1 s warm-up, at 44.1 and 48 kHz unless noted:

- All effects at maximum (crash 5/s, pop 10/s, all intensities 1.0), 600 Hz / 350 Hz: power at 5 kHz at least 15 dB below center. The 2nd-order filter alone gives about 23.4 dB of rejection there; a 30 dB target belongs with the Phase 3 filter.
- Same render: 20 Hz power relative to center no more than 3 dB above a background-only render's, and mean within 0.0001 of zero. This is a low-frequency leakage check, not a direct measurement of the 0.3 Hz drift.
- Background-only RMS at 48 and 96 kHz within 0.2 dB of 44.1 kHz; crash-dominated RMS within 0.75 dB; pink-stage magnitude response within 0.1 dB of the 44.1 kHz design from 100 Hz to 1.5 kHz.
- 1-second RMS coefficient of variation with `qrn_intensity = 1.0` is above 0.1 and more than 3× the value at `qrn_intensity = 0`.
- A pop decays from its first sample (no plateau), and its filtered energy at 44.1 vs 48 kHz is within a 0.9–1.1 ratio.
- A mixer constructed at 1 kHz / 100 Hz has more than 10× the noise power at 1 kHz than at 600 Hz, before any settings update.
- Seeded output is identical whether rendered in one buffer or in 137-sample chunks.

### 4.4 Known characteristics of the current state

These are expected for an intermediate state and are addressed by later phases.

1. ~~**QRN is nearly inert at its default.**~~ *Resolved by Phase 2 (§4.6).* After Phase 1, `qrn_intensity = 0.3` added only about +0.3 dB of RMS (0.006301 → 0.006718 at 44.1 kHz) plus up to ±1.8 dB of slow drift, and the QRN white term sounded the same as raising `noise_level`.
2. **Overall loudness dropped.** Total generator RMS at defaults fell from about 0.028 to about 0.007, but most of the removed energy was sub-audio or above 2 kHz. Passband noise is roughly unchanged, so caller SNR (F2) is essentially as before. The background sounds quieter and less hissy; final levels are set in Phase 4.
3. **Overlapping callers drive the soft clipper.** In the pileup listening clips, overlapping callers peak at about 0.92, above the 0.8 soft-clip knee. Spectrograms show broadband distortion streaks reaching above 1.5 kHz while callers overlap. Phase 4d (headroom) must address this.

### 4.5 Listening clips

`src/audio/clips.rs` (test-only) renders seeded 30 s scenarios at 48 kHz through the real `Mixer`, including master volume, dither and clipping, and writes 16-bit mono WAVs plus a `clips.txt` manifest (revision, all settings, measured peak/RMS, pileup script) to `target/listening-clips/`:

```sh
cargo test --locked listening_clips -- --ignored --nocapture
```

| Clip | Contents |
|---|---|
| `01-noise-defaults` | Band noise, default settings |
| `02-noise-background-only` | Band noise, all effects off |
| `03-noise-max-effects` | Band noise, every noise effect at its slider maximum |
| `04-pileup-defaults` | Scripted pileup (callers spanning amplitude 0.4–1.0 and ±140 Hz), defaults |
| `05-pileup-max-effects` | Pileup, every noise effect at maximum |
| `06-pileup-max-noise-level` | Pileup, `noise_level` at its maximum (0.5) |
| `07-pileup-narrow-200hz` | Pileup, 200 Hz bandwidth (callers currently unaffected; F4) |

Noise-only clips are quiet as rendered (about −46 dBFS RMS at defaults) because that is what the app plays; raise playback volume to judge noise character. A spectrogram is a useful companion, e.g. `ffmpeg -i clip.wav -lavfi showspectrumpic=s=1200x400:stop=3000 out.png`.

### 4.6 Phase 2: QRN character (F1 remainder, F8)

Crackle landed in `cf5a0cf`, crash clusters in `5fa58ab`. As planned: 2a was a capped, heavy-tailed impulse stream with rate scaling with `qrn_intensity`; 2b was 100–600 ms crashes with an attack under 5 ms, exponential decay, and 500–3000 impulses per second inside. Deviations from the plan are marked **(changed)**.

**Shared impulse model.** Crackle and crashes are single-sample impulses with random polarity and Pareto magnitudes (α = 3, capped at 10× the minimum), injected before the receiver filter, which rings each one into a short tick.
- **(changed)** The plan suggested reusing the pop excitation shape. A 0.2–0.3 ms exponential has its −3 dB corner at 530–800 Hz, inside the passband, so it would have colored the crackle. Single-sample impulses are flat in band.
- Each impulse is scaled by `fs / 44100` (linear, not square root), so its continuous-time area and filtered waveform are rate-independent.
- Random polarity keeps the stream zero-mean, so crash envelopes add no low-frequency energy.
- **Calibration:** a stream at `rate` per second with E[a²] has the in-band power of white noise of variance `rate · E[a²] / 44100`. Levels are therefore set in dB relative to the background (equivalent white variance 0.03 at 600 Hz, derived from the pink stage's response and matching the measured 0.0063 RMS), independent of impulse density. With α = 3 and cap 10, E[a²] = 2.8 × minimum².

**2a. Crackle (`cf5a0cf`).**
- Rate `150 · qrn_intensity` per second; in-band power equal to the background (0 dB) at `qrn_intensity = 1.0`, so about −5 dB at the default 0.3.
- **(changed)** The QRN white-noise term is removed. QRN now means crackle plus slow level drift, and the drift gain applies to both background and crackle (same propagation).
- At `qrn_intensity = 0` the generator draws no extra random numbers, so background-only output is bit-identical to before.

**2b. Crash clusters (`5fa58ab`).**
- Each crash draws a duration of 100–600 ms, an attack of 1–5 ms (linear rise), an impulse density of 500–3000/s, and a level of 0.5–1.0 × `crash_intensity`. The envelope decays exponentially to 0.05 (−26 dB) at the end.
- **(changed)** Loudness: the loudest crash at `crash_intensity = 1.0` peaks at **+20 dB** in-band relative to the background (`CRASH_LEVEL_DB`). The old white burst was only about +9 dB at intensity 1.0, and at the default 0.2 it was below the background, so the scale was not preserved. Amplitude is linear in intensity, so the default 0.2 peaks at about +6 dB.
- Loudness is calibrated per crash from its density, so density changes texture (rough grain vs smooth roar), not level.
- Crashes are not modulated by the QRN level drift.

All tuning values are named constants at the top of `src/audio/noise.rs` (`CRACKLE_*`, `CRASH_*`, `IMPULSE_*`).

Current noise path (`s = sqrt(fs / 44100)`, `r = fs / 44100`):

```
white * s -> PinkNoise(fs) ---------------+
crackle impulses * r (rate ∝ qrn) --------+--> * floor_gain(qrn) --+
crash impulses * r * envelope ------------------------------------+--> 2nd-order bandpass -> * level
pop (exponential, timed in seconds) ------------------------------+
```

| Acceptance criterion | Result | Test |
|---|---|---|
| Phase 1 band-limit, mean, partition, sample-rate tests still pass | Pass | (existing) |
| Impulse calibration matches its white-noise target at 44.1/48/96 kHz (±0.5 dB) | +0.11 / +0.11 / +0.14 dB | `impulse_streams_match_their_calibrated_white_noise_level` |
| Crash level independent of sample rate (±0.75 dB vs 44.1 kHz) | −0.22 dB at 48 kHz, +0.43 dB at 96 kHz | `crash_level_is_independent_of_sample_rate` |
| Kurtosis clearly above Gaussian at QRN 0.3 and 1.0 (> 6; background ≈ 3) | 14–38 (background 2.95) | `crackle_makes_qrn_impulsive` |
| Crash attack ≤ 5 ms, decays, ends on time | First vs last quarter: 19.7 dB | `crashes_attack_quickly_then_decay` |
| Worst-case peak stated and bounded | See below | `worst_case_peak_is_bounded` |

Both sample-rate tests were rechecked by temporarily removing the `fs / 44100` impulse factor; each failed (−0.63 dB and −0.89 dB at 48 kHz).

**Worst-case peak.** At the user-reachable maximum (every noise slider at maximum, `noise_level` 0.5, 1000 Hz tone, 1000 Hz bandwidth), generator output over 60 s peaks at 2.5–4.5 across seeds and 44.1/48/96 kHz, before master volume (0.7) and the soft clipper. At the default 350 Hz bandwidth it is 1.0–1.7, and at 100 Hz bandwidth 0.3–0.5; the peak of an impulse after the filter grows with bandwidth. Sparse, loud crashes dominate. The test asserts a bound of 8. This overloads the soft clipper by design until headroom (Phase 4d) and AGC (Phase 5) exist. At defaults, listening-clip peaks rose from 0.038 to about 0.17 (the largest crackle ticks, about +31 dB over background RMS, roughly one every 20 s).

**Listening review needed (D11).** Spectrograms and waveforms confirm the texture is impulsive, crashes have sharp onsets and decaying tails, and nothing runs away. Whether it *sounds* right needs ears. The main knobs are `CRACKLE_MAX_RATE`, `CRACKLE_LEVEL_DB`, `CRASH_LEVEL_DB`, `CRASH_IMPULSE_RATE`, `IMPULSE_PARETO_ALPHA` and `IMPULSE_MAGNITUDE_CAP`.

### 4.7 Phase 3: Shared receiver filter (F3, F4)

Implemented 2026-11-28 with D5 and D6 answered as proposed (callers filtered behind a setting, on by default; 20 dB target kept).

**What changed**
- New `src/audio/filter.rs`: `ReceiverFilter`, a Butterworth bandpass as cascaded second-order sections, coefficients and state in `f64`.
- `NoiseGenerator` no longer filters. It produces wideband noise and the mixer's filter shapes it, so noise is filtered once.
- `Mixer` path is now: noise + callers → receiver filter → RX mute gain → + sidetone → master volume → dither → soft clipper. AGC (Phase 5) goes between the filter and the mute gain.
- New setting `audio.filter_callers` (default `true`, serde default so old files load). When off, callers are added after the filter and only the noise is shaped.
- UI: "Noise Bandwidth" is relabelled "Receiver Bandwidth", with a "Receiver filter applies to callers" checkbox. The config key stays `noise_bandwidth`.

**Design decisions, including two departures from the plan in §5**
1. **Edges are centred on the tone in linear Hz** (`tone ± BW/2`), not geometrically as first planned. A receiver's CW filter sits symmetrically around the pitch, and geometric centring put the default −150 Hz caller exactly on the −3 dB edge (450–800 Hz for 600/350). With linear centring the default passband is 425–775 Hz.
2. **Edge limits instead of constrained controls.** The low edge is held at 50 Hz and the high edge at 0.45 × sample rate. A 400 Hz tone with 1000 Hz bandwidth becomes 50–900 Hz, which is how a wide filter behaves on a real receiver at a low pitch.
3. **Order is chosen per passband** to meet 20 dB one bandwidth above the tone (always the shallower side): 10th order at the default, up to 14th across the slider range, capped at 20th. No "filter shape" setting was added.
4. **Passband changes crossfade** over 50 ms between the old and new filter. A change requested mid-fade is applied when the fade ends, so dragging a slider is click-free and the last value wins.
5. **RX keeps running while muted.** Noise, callers and filter all advance during a transmission; muting is a 5 ms gain ramp after the filter rather than a hard cut. Caller completion and user segment events do not depend on muting.
6. **Scratch buffer** is reserved once (16,384 samples) and reused; device-sized buffers do not allocate in the callback.

**Measured response** (48 kHz, 600 Hz tone, `report_filter_response`)

| Offset from tone | 350 Hz (default) | 200 Hz | 500 Hz |
|---|---|---|---|
| −350 Hz | −48.4 dB | −76.0 dB | −27.4 dB |
| −250 Hz | −22.8 dB | −51.2 dB | −3.0 dB |
| −150 Hz | −0.5 dB | −21.5 dB | 0.0 dB |
| −100 Hz | 0.0 dB | −3.0 dB | 0.0 dB |
| 0 | 0.0 dB | 0.0 dB | 0.0 dB |
| +100 Hz | −0.1 dB | −3.0 dB | 0.0 dB |
| +150 Hz | −1.2 dB | −15.3 dB | −0.1 dB |
| +250 Hz | −12.4 dB | −34.1 dB | −3.0 dB |
| +350 Hz | −23.7 dB | −46.4 dB | −10.9 dB |

**Acceptance results**

| Criterion | Result | Test |
|---|---|---|
| ≥ 20 dB at ±BW for every slider setting, 44.1/48/96 kHz | Pass; default −23.7 dB at +BW, −48.4 dB at −BW | `rejects_at_least_20_db_one_bandwidth_from_the_tone` |
| Same, measured through the mixer before clipping | −23.5 dB at +350 Hz, −40.3 dB at −350 Hz (keyed signal, so sidebands limit the low side) | `off_frequency_callers_are_attenuated_by_the_receiver_filter` |
| Passband: no ripple, edges at −3.01 dB, middle half within 0.5 dB | Pass for every slider setting | `passband_is_flat_and_edges_are_at_minus_3_db` |
| Loss at the default caller spread edges (±150 Hz) | −0.5 dB at −150 Hz, −1.2 dB at +150 Hz | same mixer test |
| Stable with real signals at the narrowest passband and 96 kHz | Measured gain within 0.1 dB of design | `measured_tone_gain_matches_the_designed_response` |
| Filter changes do not click | Peak and sample-to-sample step stay at tone level during a sweep | `passband_change_does_not_click`, `last_requested_passband_wins` |
| Sidetone level and timing unaffected by the filter | Identical at 100 Hz and 1000 Hz bandwidth; peak 0.8 × master volume; no delay | `sidetone_is_not_filtered` |
| Segment order and buffer partitioning | Same events at 64/512/1024/4096-sample buffers | `user_events_do_not_depend_on_buffer_size` |
| Station completion during muted RX | Reported; nothing audible | `callers_keep_sending_and_complete_while_rx_is_muted` |
| TX/RX transitions | 5 ms ramp out, full level back afterwards | `rx_fades_out_for_tx_and_back_in_afterwards` |
| Configured passband from startup and after a change | Pass | `noise_follows_the_configured_passband_from_startup_and_after_changes` |
| No callback allocation for device-sized buffers | Pass | `render_scratch_does_not_grow_for_device_sized_buffers` |

**Side effects on the noise, which change what Phase 2 sounds like**

The old 2nd-order filter had wide skirts, so it let a lot of each impulse through. The new filter does not. At the same settings, through the listening clips (48 kHz, master volume 0.7):

| Clip | RMS before → after | Peak before → after |
|---|---|---|
| `01-noise-defaults` | 0.0055 → 0.0048 (−1.2 dB) | 0.173 → 0.062 (−8.9 dB) |
| `02-noise-background-only` | 0.0044 → 0.0039 (−1.0 dB) | 0.020 → 0.016 |
| `03-noise-max-effects` | 0.0126 → 0.0104 (−1.7 dB) | 0.469 → 0.137 (−10.7 dB) |
| `07-pileup-narrow-200hz` | 0.2086 → 0.1454 (−3.1 dB) | 0.917 → 0.807 |

- Background hiss is about 1 dB quieter because the filter's noise bandwidth is narrower.
- **Ticks, pops and crashes peak about 9–11 dB lower** and ring longer. Crackle kurtosis fell from 14–38 to about 5.5–12 (Gaussian is 3). The static is duller and less "ticky" than the Phase 2 sound reviewed before this change. This is what a steep narrow filter does to impulses, but the Phase 2 constants were tuned through the old filter, so D11 needs a second listen. `CRACKLE_LEVEL_DB`, `CRASH_LEVEL_DB` and the pop amplitude are the knobs.
- Worst-case noise peak (every slider at maximum, 1000 Hz / 1000 Hz, level 0.5) fell from 2.5–4.5 to about 1.7.
- In the 200 Hz clip, callers more than about 100 Hz off the tone are now attenuated, which is the intended behaviour.

## 5. Remaining work (in execution order)

### Phase 3: Shared receiver filter (F3, F4)

Done; see §4.7 for the design as built, the measurements and where it departs from the original plan.

### Phase 4: Calibrate signal-to-noise ratio (F2)

Depends on Phase 3 (the reference filter). Generator noise is already normalized to constant power per Hz across sample rates (§4.2); the Phase 3 filter must preserve that (Phase 2 impulses already do; §4.6).

**4a. Noise reference.** Define a fixed stationary-noise reference RMS in a specified receiver response (proposed: the Phase 3 filter at 500 Hz bandwidth). State its equivalent noise bandwidth rather than assuming the nominal bandwidth determines integrated noise. Measure caller reference strength during on-frequency key-down, before QSB, AGC, dither and clipping, with impulsive effects and drift disabled. Narrowing the actual receiver filter should reduce integrated noise without rescaling the caller.

**4b. Caller strength as SNR.** Add `snr_min_db` and `snr_max_db` to `SimulationSettings` with serde defaults. With reference noise RMS σ, sine peak amplitude is `sqrt(2) * σ * 10^(snr_db/20)`.
- Keep this amplitude independent of the live noise slider and the current bandwidth. Raising noise should lower actual SNR, and muting noise must not mute callers.
- Preserve each caller's selected strength across repeats.
- Legacy conversion needs explicit version or field-presence handling; see §7.

**4c. UI.** The noise slider covers a meaningful range (e.g. −20 to +10 dB around the reference), labeled in dB. Caller strength sliders are labeled as SNR in dB.

**4d. Headroom.** Check the five strongest simultaneous callers plus noise and capped impulsive events. Define a peak ceiling and allowed clipping before finalizing levels. AGC attack is finite and does not by itself prevent initial peak overload.

**Acceptance criteria:**
- With the reference filter and noise level, on-frequency key-down SNR measures within ±1 dB of the configured value before AGC, at 44.1, 48 and 96 kHz.
- At other bandwidths and noise settings, test the expected change in actual SNR rather than forcing it back to the configured value. Test noise-off behavior separately.
- At default settings, the weakest callers are clearly near the noise level when listening (§6).

### Phase 5: AGC (F5)

After the filter, specify detector type (peak or RMS), threshold, gain limits, initial gain and smoothing. Candidate timing: 2–5 ms attack, 150–400 ms release, with explicit hang behavior; validate by listening.
- Define behavior below threshold so ambient noise is not continuously boosted to the target. Define recovery after long TX or muted-RX periods. A bare `target / max(env, floor)` expression doesn't specify these.
- Setting `agc: { enabled, release_ms }` with serde defaults.
- Strong callers and crashes may reduce gain, followed by controlled recovery. Avoid audible gain steps, excessive noise breathing, and unstable gain during silence.

**Acceptance criteria:**
- Measured gain reduction for a strong caller and bounded recovery after it ends, against the chosen timing contract. Attack overshoot is tested separately from the release envelope.
- Pronounced recovery between every character is not required.

### Phase 6 (optional): Background QRM

The noise on a busy contest band is largely other signals: distant CQs, partial exchanges, stations near the filter edge.
- A QRM source of non-interactive CW stations started at random times. Each sends short CQ or exchange fragments at random offsets (inside and outside the passband) at low SNR (e.g. −5 to +10 dB), through the Phase 3 filter.
- Implement as `ActiveStation` instances flagged so their completion is not reported in `completed_stations`, leaving caller and QSO logic unchanged.
- Settings: `qrm: { enabled, density, snr_min_db, snr_max_db }`.

## 6. Validation plan

1. **Automated:** seeded generators; record all parameters; discard a specified warm-up; report the measured stage and the spectral normalization. Exercise 44.1/48 kHz (and 96 kHz for level and response checks), buffer boundaries, filter extremes, and mute/settings transitions. The §9.2 probe is diagnostic, not a listening-quality assertion.
2. **Listening review:** render the §4.5 clips at each phase, and add scenarios as phases introduce new behavior (for example, a strong caller and a crash for AGC). Have experienced CW contesters compare them, ideally next to real off-air recordings of a contest band through a 400–500 Hz filter (decision D10). Checklist:
   - Is the unfiltered high-frequency hiss gone without new audible transients? Some stopband energy remains. Mixer dither is uniform (not triangular as its code comment says), about ±0.0005, added after the filter, so it is flat broadband hiss. At low `noise_level` it dominates above ~2 kHz. Don't require mathematical silence above 2 kHz.
   - Does narrowing the bandwidth make the noise sound narrower and more hollow, with ringing?
   - Are weak callers genuinely hard to copy at the low end of the default SNR range?
   - Do crashes sound like lightning? Does the AGC pump and recover believably?
3. **Performance:** an 8th–10th-order filter plus AGC at 48 kHz is cheap, but confirm there are no audio dropouts on the slowest supported machine.

## 7. Compatibility and migration

Because everything ships in one release, migration runs once, from the v0.7.0 settings format straight to the final format. Intermediate phases don't need their own migration or release notes.

Settings whose meaning changes across the effort:

| Setting | Changed by | Change |
|---|---|---|
| `qrn_intensity` | Phase 1, Phase 2 (both done) | Crackle impulse rate (up to 150/s, 0 dB vs background at 1.0) plus slow level drift (±6 dB at 1.0) |
| `crash_intensity` | Phase 2 (done) | Clustered impulses instead of one noise burst; loudest crash peaks +20 dB vs background at 1.0 (was about +9 dB) |
| `noise_bandwidth` | Phase 3 (done) | Receiver bandwidth: a steep Butterworth bandpass that filters callers too (unless `filter_callers` is off) |
| `noise_level` | Phase 4 | Becomes a dB value relative to the reference |
| `amplitude_min` / `amplitude_max` | Phase 4 | Replaced by `snr_min_db` / `snr_max_db` |
| new: `filter_callers` | Phase 3 (done) | Added with a serde default of `true` |
| new: `agc`, (`qrm`) | Phases 5, (6) | Added with serde defaults |

- Old settings files must still load. Serde defaults alone can't decide whether legacy values need conversion, so use a single config version bump (or field-presence detection) and apply the D4/D8 policy once. Specify precedence if both amplitude and SNR settings exist, never overwrite an intentional new value, and keep the original file recoverable.
- One set of release notes describes the final result: the changed noise sound, filtered callers, SNR-based strength, AGC, and how to restore an "easy" setup. Difficulty will change noticeably.

## 8. Decisions needed

Grouped by what they block. A proposed default is given for each open decision; "defaults fine" is a valid answer.

**Resolved**
- **D1. Release scope.** *Decided 2026-11-02:* all phases stay on `improve-noise-realism` and ship together as one release; nothing merges until complete.
- **D7. AGC packaging.** *Resolved by D1:* AGC is its own milestone (one or more commits) on the same branch, after the receiver filter.
- **D5. Filtering callers.** *Decided 2026-11-28:* behind a setting (`filter_callers`), on by default.
- **D6. Filter spec.** *Decided 2026-11-28:* keep ≥ 20 dB at ±BW; Butterworth, order chosen numerically per passband (§4.7).

**Blocks Phase 4**
- **D2. Reference bandwidth.** Define SNR in a 500 Hz receiver response, and turn `noise_level` into a dB slider? *Proposed: yes to both.*
- **D3. Default SNR range.** 10–35 dB (easier) or 3–30 dB? Note that 3 dB in 500 Hz is still fairly easy copy for experienced operators. *Proposed: 10–35 dB default, with "contest" (3–30 dB) and "expert" (about 0–20 dB) presets.*
- **D4. Legacy `amplitude_min`/`amplitude_max`.** Convert to SNR automatically once, or deprecate them and switch to new defaults? *Proposed: deprecate and switch to new defaults, with a release note.*
- **D8. Settings migration for the noise section.** Reset once for existing users, or keep their values under the new meaning? *Proposed: one-time reset of the noise section via a config version bump.*

**Cross-cutting**
- **D9. QRM (Phase 6).** Part of this release, or a separate effort after it merges? Including it delays the release; leaving it out means the "realistic band" release still has no off-frequency signals. *Proposed: separate effort after this branch merges, unless listening reviews say the band sounds empty without it.*
- **D10. Reference recordings.** Do we have, or can we get, licensed off-air contest recordings as a listening benchmark?
- **D11. Phase 2 tuning.** After listening to the §4.5 clips: are crackle density and loudness, crash loudness and texture, and the size of the largest ticks right? Adjust the named constants listed in §4.6. *Proposed: keep current values unless they sound wrong; revisit loudness after Phase 4 calibration and Phase 5 AGC.* First impression on 2026-11-28, through the old filter, was that it sounds better. Phase 3 then lowered impulse peaks by about 9–11 dB (§4.7), so this needs a second listen.

## 9. Appendix: measurements

### 9.1 Running the probe

```sh
cargo test --locked audio::noise::tests::report_noise_spectrum -- --ignored --nocapture
```

Four cases: background only, background plus QRN at 0.3, full defaults, and heavy effects (crash rate 5/s, pop rate 10/s, all intensities 1.0). Every case uses seed 42, 600 Hz center, 350 Hz bandwidth, output level 0.25, at 44.1 and 48 kHz. Each render discards 1 s of warm-up, then measures 20 s of generator output, before mixer dither, clipping, sidetone or callers.

Total RMS and mean are time-domain measurements. Spectral values average Hann-windowed 4096-sample DFT power over all complete frames, in dB relative to the same render's 600 Hz power. These are output spectra, not dBFS, isolated component powers, or filter transfer functions. Total RMS is not audible-band RMS. Resolving sub-audio oscillations would need a separate, longer-window analysis.

### 9.2 Results after Phase 2

Background-only output is unchanged from §9.3 (QRN 0 draws no crackle). The QRN, defaults and heavy-effects cases changed with crackle and crash clusters.

Total RMS (mean is below 1e-6 in every case):

| Case | 44.1 kHz | 48 kHz |
|---|---:|---:|
| Background only | 0.006301 | 0.006303 |
| Background + QRN 0.3 | 0.006970 | 0.007337 |
| Defaults | 0.007216 | 0.007954 |
| Heavy effects | 0.019205 | 0.020576 |

Spectrum in dB relative to 600 Hz, 44.1 kHz / 48 kHz:

| Freq (Hz) | Background only | Background + QRN 0.3 | Defaults | Heavy effects |
|---:|---:|---:|---:|---:|
| 20 | -19.34 / -19.67 | -20.72 / -20.29 | -20.41 / -20.60 | -27.36 / -26.67 |
| 100 | -12.19 / -12.76 | -13.80 / -13.16 | -13.07 / -13.48 | -17.76 / -17.97 |
| 300 | -5.14 / -5.38 | -6.32 / -5.88 | -5.73 / -6.12 | -7.79 / -8.22 |
| 1000 | -8.78 / -9.67 | -8.90 / -8.02 | -7.52 / -8.31 | -7.42 / -7.19 |
| 5000 | -32.06 / -32.21 | -28.69 / -27.29 | -27.81 / -28.12 | -24.13 / -24.59 |
| 12000 | -46.03 / -46.31 | -39.38 / -38.63 | -39.01 / -38.22 | -34.69 / -33.70 |
| 18000 | -57.42 / -55.80 | -48.67 / -46.11 | -47.78 / -46.21 | -43.72 / -41.89 |

Impulses are flat (white) before the filter, while the background is pink-tilted, so cases with crackle or crashes have relatively more energy above the passband (5 kHz about −28 dB instead of −32 dB). All are still well within the 15 dB stopband check. RMS differences between rates in the impulsive cases reflect different random event sequences over 20 s (a few crashes dominate), not level differences; the calibration tests in §4.6 measure that directly.

### 9.3 Results after the Phase 1 follow-ups (historical)

44.1 kHz output is bit-identical to `9467a9b`. 48 kHz values changed with sample-rate normalization; the `9467a9b` 48 kHz RMS values are kept in the third column for comparison.

Total RMS (mean is below 1e-6 in every case):

| Case | 44.1 kHz | 48 kHz | 48 kHz at `9467a9b` |
|---|---:|---:|---:|
| Background only | 0.006301 | 0.006303 | 0.006344 |
| Background + QRN 0.3 | 0.006718 | 0.006675 | 0.006688 |
| Defaults | 0.006883 | 0.007005 | 0.007018 |
| Heavy effects | 0.012280 | 0.011921 | 0.011671 |

Spectrum in dB relative to 600 Hz, 44.1 kHz / 48 kHz:

| Freq (Hz) | Background only | Background + QRN 0.3 | Defaults | Heavy effects |
|---:|---:|---:|---:|---:|
| 20 | -19.34 / -19.67 | -19.99 / -19.35 | -19.63 / -20.01 | -23.29 / -23.70 |
| 100 | -12.19 / -12.76 | -13.04 / -12.54 | -12.50 / -13.07 | -15.68 / -15.66 |
| 300 | -5.14 / -5.38 | -5.52 / -5.38 | -4.85 / -6.27 | -6.87 / -6.72 |
| 1000 | -8.78 / -9.67 | -9.02 / -8.28 | -7.63 / -8.58 | -7.13 / -7.90 |
| 5000 | -32.06 / -32.21 | -30.61 / -30.18 | -30.53 / -30.31 | -25.98 / -25.87 |
| 12000 | -46.03 / -46.31 | -42.73 / -41.57 | -42.13 / -42.41 | -35.93 / -35.98 |
| 18000 | -57.42 / -55.80 | -51.81 / -49.86 | -51.41 / -50.41 | -45.57 / -43.43 |

Run-to-run differences between the two rates (different random sequences) are typically 0.3–1 dB per bin in these single-bin estimates; they are not response differences.

Compared with §3.2: at full defaults, 5 kHz went from −7.1 dB (measured relative to the 600 Hz bin's +4.7 dB, so about −11.8 dB relative) to about −30.5 dB relative. 12 and 18 kHz improved by a similar or larger margin. The unfiltered hiss path is gone. The 2nd-order filter's skirt now dominates the 20–100 Hz values (see §4.2).
