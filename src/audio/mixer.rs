use super::filter::ReceiverFilter;
use super::morse::{text_to_morse, MorseElement, MorseTimer, ToneGenerator};
use super::noise::NoiseGenerator;
use crate::config::{AudioSettings, QsbSettings};
use crate::messages::{MessageId, MessageSegment, MessageSegmentType, StationId, StationParams};
use rand::Rng;

/// QSB (fading) oscillator that produces natural-sounding signal fading
/// Uses multiple layered sine waves with different periods for a non-repetitive pattern
pub struct QsbOscillator {
    /// Phase accumulators for each oscillator layer (in radians)
    phases: [f32; 3],
    /// Angular velocities for each layer (radians per sample)
    velocities: [f32; 3],
    /// Depth of fading (0.0 = none, 1.0 = full fade to silence)
    depth: f32,
    /// Whether QSB is enabled
    enabled: bool,
}

impl QsbOscillator {
    pub fn new(sample_rate: u32, settings: &QsbSettings) -> Self {
        let mut rng = rand::rng();

        // Convert cycles per minute to radians per sample
        // base_rate is cycles/minute, we need radians/sample
        // radians/sample = (cycles/minute) * (2π radians/cycle) * (1 minute/60 seconds) * (1 second/sample_rate samples)
        let base_angular_velocity =
            settings.rate * 2.0 * std::f32::consts::PI / 60.0 / sample_rate as f32;

        // Create three oscillators with different rates for natural variation
        // Rates are roughly 1x, 0.7x, and 1.3x the base rate, with some randomness
        let velocities = [
            base_angular_velocity * (0.9 + rng.random::<f32>() * 0.2),
            base_angular_velocity * (0.6 + rng.random::<f32>() * 0.2),
            base_angular_velocity * (1.2 + rng.random::<f32>() * 0.2),
        ];

        // Random starting phases so each station sounds different
        let phases = [
            rng.random::<f32>() * 2.0 * std::f32::consts::PI,
            rng.random::<f32>() * 2.0 * std::f32::consts::PI,
            rng.random::<f32>() * 2.0 * std::f32::consts::PI,
        ];

        Self {
            phases,
            velocities,
            depth: settings.depth,
            enabled: settings.enabled,
        }
    }

    /// Get the current QSB amplitude factor (0.0 to 1.0) and advance the oscillator
    pub fn next_factor(&mut self) -> f32 {
        if !self.enabled {
            return 1.0;
        }

        // Combine three sine waves with different weights
        // This creates a complex, non-repeating pattern
        let combined =
            0.5 * self.phases[0].sin() + 0.3 * self.phases[1].sin() + 0.2 * self.phases[2].sin();

        // combined ranges from -1.0 to 1.0, normalize to 0.0 to 1.0
        let normalized = (combined + 1.0) / 2.0;

        // Apply depth: at depth=0, always return 1.0; at depth=1, return full range
        let factor = 1.0 - self.depth + self.depth * normalized;

        // Advance all phases
        for i in 0..3 {
            self.phases[i] += self.velocities[i];
            // Keep phases in reasonable range to avoid floating point issues
            if self.phases[i] > 2.0 * std::f32::consts::PI {
                self.phases[i] -= 2.0 * std::f32::consts::PI;
            }
        }

        factor
    }

    /// Update settings (called when user changes QSB settings)
    pub fn update_settings(&mut self, settings: &QsbSettings) {
        self.depth = settings.depth;
        self.enabled = settings.enabled;
        // Note: we don't update velocities to avoid jarring changes mid-fade
    }
}

/// State for an active station being rendered
pub struct ActiveStation {
    pub id: StationId,
    pub elements: Vec<MorseElement>,
    pub current_element_idx: usize,
    pub samples_in_element: usize,
    pub samples_elapsed: usize,
    pub tone_generator: ToneGenerator,
    pub timer: MorseTimer,
    pub amplitude: f32,
    pub completed: bool,
    pub qsb: QsbOscillator,
    /// Samples remaining before this station starts transmitting (reaction delay)
    pub delay_samples_remaining: usize,
}

impl ActiveStation {
    pub fn new(
        params: &StationParams,
        message: &str,
        sample_rate: u32,
        center_freq: f32,
        qsb_settings: &QsbSettings,
    ) -> Self {
        let elements = text_to_morse(message);
        let timer = MorseTimer::new(sample_rate, params.wpm);
        let mut tone_generator =
            ToneGenerator::new(center_freq + params.frequency_offset_hz, sample_rate);
        tone_generator.reset_phase();

        let samples_in_element = if elements.is_empty() {
            0
        } else {
            timer.element_samples(elements[0])
        };

        // Calculate delay samples from reaction_delay_ms
        let delay_samples = (sample_rate as u64 * params.reaction_delay_ms as u64 / 1000) as usize;

        Self {
            id: params.id,
            elements,
            current_element_idx: 0,
            samples_in_element,
            samples_elapsed: 0,
            tone_generator,
            timer,
            amplitude: params.amplitude,
            completed: false,
            qsb: QsbOscillator::new(sample_rate, qsb_settings),
            delay_samples_remaining: delay_samples,
        }
    }

    /// Generate the next sample for this station
    /// Returns None if the station is done sending
    pub fn next_sample(&mut self) -> Option<f32> {
        if self.completed || self.current_element_idx >= self.elements.len() {
            self.completed = true;
            return None;
        }

        // If still in delay period, decrement and return silence
        if self.delay_samples_remaining > 0 {
            self.delay_samples_remaining -= 1;
            return Some(0.0);
        }

        let element = self.elements[self.current_element_idx];

        // Get QSB factor (always advances the oscillator to keep fading continuous)
        let qsb_factor = self.qsb.next_factor();

        let sample = if element.is_tone() {
            // Generate tone with envelope and QSB
            let raw = self.tone_generator.next_sample();
            let envelope = self
                .tone_generator
                .envelope(self.samples_elapsed, self.samples_in_element);
            raw * envelope * self.amplitude * qsb_factor
        } else {
            // Silence for gaps - but still advance the tone generator phase
            // to maintain phase continuity
            0.0
        };

        self.samples_elapsed += 1;

        // Check if we need to move to next element
        if self.samples_elapsed >= self.samples_in_element {
            self.current_element_idx += 1;
            self.samples_elapsed = 0;

            if self.current_element_idx < self.elements.len() {
                self.samples_in_element = self
                    .timer
                    .element_samples(self.elements[self.current_element_idx]);
            }
        }

        Some(sample)
    }

    pub fn is_completed(&self) -> bool {
        self.completed
    }
}

/// User station with segment tracking for element-level completion events
/// Each segment emits a completion event when finished
pub struct SegmentedUserStation {
    pub id: MessageId,
    pub elements: Vec<MorseElement>,
    pub current_element_idx: usize,
    pub samples_in_element: usize,
    pub samples_elapsed: usize,
    pub tone_generator: ToneGenerator,
    pub timer: MorseTimer,
    pub completed: bool,
    /// Segment boundaries: (element_index_end, segment_type)
    /// Each entry marks where a segment ends (exclusive)
    pub segment_boundaries: Vec<(usize, MessageSegmentType)>,
    /// Index into segment_boundaries for the next segment to complete
    pub current_segment_idx: usize,
}

impl SegmentedUserStation {
    pub fn new(
        id: MessageId,
        segments: &[MessageSegment],
        wpm: u8,
        sample_rate: u32,
        frequency_hz: f32,
    ) -> Self {
        let mut all_elements = Vec::new();
        let mut segment_boundaries = Vec::new();

        for (idx, segment) in segments.iter().enumerate() {
            // Add word gap between segments (except before the first)
            if idx > 0 && !all_elements.is_empty() {
                all_elements.push(MorseElement::WordGap);
            }
            let segment_elements = text_to_morse(&segment.content);
            all_elements.extend(segment_elements);
            // Mark where this segment ends
            segment_boundaries.push((all_elements.len(), segment.segment_type));
        }

        let timer = MorseTimer::new(sample_rate, wpm);
        let mut tone_generator = ToneGenerator::new(frequency_hz, sample_rate);
        tone_generator.reset_phase();

        let samples_in_element = if all_elements.is_empty() {
            0
        } else {
            timer.element_samples(all_elements[0])
        };

        Self {
            id,
            elements: all_elements,
            current_element_idx: 0,
            samples_in_element,
            samples_elapsed: 0,
            tone_generator,
            timer,
            completed: false,
            segment_boundaries,
            current_segment_idx: 0,
        }
    }

    /// Generate the next sample for this station
    /// Returns None if the station is done sending
    pub fn next_sample(&mut self) -> Option<f32> {
        if self.completed || self.current_element_idx >= self.elements.len() {
            self.completed = true;
            return None;
        }

        let element = self.elements[self.current_element_idx];

        let sample = if element.is_tone() {
            let raw = self.tone_generator.next_sample();
            let envelope = self
                .tone_generator
                .envelope(self.samples_elapsed, self.samples_in_element);
            raw * envelope * 0.8 // User's own signal at consistent level
        } else {
            0.0
        };

        self.samples_elapsed += 1;

        if self.samples_elapsed >= self.samples_in_element {
            self.current_element_idx += 1;
            self.samples_elapsed = 0;

            if self.current_element_idx < self.elements.len() {
                self.samples_in_element = self
                    .timer
                    .element_samples(self.elements[self.current_element_idx]);
            }
        }

        Some(sample)
    }

    /// Check if a segment just completed
    /// Returns the segment type if a segment boundary was just crossed
    pub fn check_segment_completion(&mut self) -> Option<MessageSegmentType> {
        if self.current_segment_idx >= self.segment_boundaries.len() {
            return None;
        }

        let (boundary_idx, segment_type) = self.segment_boundaries[self.current_segment_idx];

        // Segment is complete when we've moved past its boundary
        if self.current_element_idx >= boundary_idx {
            self.current_segment_idx += 1;
            return Some(segment_type);
        }

        None
    }

    pub fn is_completed(&self) -> bool {
        self.completed
    }
}

/// Time for received audio to fade out or in when RX muting changes.
const RX_MUTE_RAMP_SECONDS: f32 = 0.005;
/// Scratch capacity reserved up front, so typical device buffers never
/// allocate in the audio callback.
const RX_SCRATCH_CAPACITY: usize = 16_384;

/// Mixes multiple audio sources together.
///
/// Signal path: band noise and callers are summed into the received (RX)
/// signal and passed through the receiver filter; RX muting is a gain applied
/// after the filter; the user's sidetone is added unfiltered; then master
/// volume, dither and the soft clipper.
pub struct Mixer {
    pub stations: Vec<ActiveStation>,
    pub segmented_user_station: Option<SegmentedUserStation>,
    pub noise: NoiseGenerator,
    pub filter: ReceiverFilter,
    pub settings: AudioSettings,
    /// How many stations have been started since the mixer was created
    pub stations_started: u64,
    /// Received audio for the buffer being rendered
    rx: Vec<f32>,
    /// Current RX gain: 1.0 normally, ramping to 0.0 while RX is muted
    rx_gain: f32,
}

impl Mixer {
    pub fn new(sample_rate: u32, settings: AudioSettings) -> Self {
        Self {
            stations: Vec::new(),
            segmented_user_station: None,
            noise: NoiseGenerator::new(sample_rate),
            filter: ReceiverFilter::new(
                sample_rate,
                settings.tone_frequency_hz,
                settings.noise_bandwidth,
            ),
            // The sample rate is fixed by the output device, not by the config.
            settings: AudioSettings {
                sample_rate,
                ..settings
            },
            stations_started: 0,
            rx: Vec::with_capacity(RX_SCRATCH_CAPACITY),
            rx_gain: 1.0,
        }
    }

    /// Add a new calling station
    pub fn add_station(&mut self, params: &StationParams, message: &str) {
        let station = ActiveStation::new(
            params,
            message,
            self.settings.sample_rate,
            self.settings.tone_frequency_hz,
            &self.settings.qsb,
        );
        self.stations.push(station);
        self.stations_started += 1;
    }

    /// Start playing a segmented user message with element-level tracking
    pub fn play_user_message_segmented(
        &mut self,
        id: MessageId,
        segments: &[MessageSegment],
        wpm: u8,
    ) {
        self.segmented_user_station = Some(SegmentedUserStation::new(
            id,
            segments,
            wpm,
            self.settings.sample_rate,
            self.settings.tone_frequency_hz,
        ));
    }

    /// Update audio settings
    pub fn update_settings(&mut self, settings: AudioSettings) {
        // Update QSB settings on all active stations
        for station in &mut self.stations {
            station.qsb.update_settings(&settings.qsb);
        }
        // Retune the receiver filter to the tone frequency and bandwidth
        self.filter
            .set_passband(settings.tone_frequency_hz, settings.noise_bandwidth);
        // The sample rate is fixed by the output device, not by the saved config.
        let sample_rate = self.settings.sample_rate;
        self.settings = settings;
        self.settings.sample_rate = sample_rate;
    }

    /// Stop the user's transmission, leaving stations untouched
    pub fn stop_user(&mut self) {
        self.segmented_user_station = None;
    }

    /// Clear all stations
    pub fn clear_all(&mut self) {
        self.stations.clear();
        self.segmented_user_station = None;
    }

    /// Fill a buffer with mixed audio
    /// Returns: (completed_station_ids, completed_user_message, completed_segments)
    pub fn fill_buffer(
        &mut self,
        buffer: &mut [f32],
    ) -> (
        Vec<StationId>,
        Option<MessageId>,
        Vec<(MessageId, MessageSegmentType)>,
    ) {
        let mut completed_stations = Vec::new();
        let mut user_completed = None;
        let mut completed_segments = Vec::new();

        let user_tx_active = self.segmented_user_station.is_some();
        let mute_rx = self.settings.mute_rx_during_tx && user_tx_active;
        let mute_sidetone = self.settings.mute_sidetone_during_tx && user_tx_active;

        // Received audio is rendered whether or not RX is muted, so the band
        // noise, the callers and the filter all keep running through a
        // transmission and nothing restarts when it ends.
        let mut rx = std::mem::take(&mut self.rx);
        rx.clear();
        rx.resize(buffer.len(), 0.0);

        self.noise
            .fill_buffer(&mut rx, self.settings.noise_level, &self.settings.noise);

        // Callers join the noise ahead of the receiver filter, or after it
        // when the filter is set to shape the noise only.
        if !self.settings.filter_callers {
            self.filter.process_buffer(&mut rx);
        }
        for station in &mut self.stations {
            for sample in rx.iter_mut() {
                if let Some(station_sample) = station.next_sample() {
                    *sample += station_sample;
                } else {
                    break;
                }
            }
            if station.is_completed() {
                completed_stations.push(station.id);
            }
        }
        self.stations.retain(|s| !s.is_completed());
        if self.settings.filter_callers {
            self.filter.process_buffer(&mut rx);
        }

        // RX muting: a short ramp rather than a hard cut, applied after the
        // filter so the filter never sees the discontinuity.
        let target_gain = if mute_rx { 0.0 } else { 1.0 };
        let gain_step = 1.0 / (RX_MUTE_RAMP_SECONDS * self.settings.sample_rate as f32).max(1.0);
        for (out, &received) in buffer.iter_mut().zip(rx.iter()) {
            if self.rx_gain < target_gain {
                self.rx_gain = (self.rx_gain + gain_step).min(target_gain);
            } else if self.rx_gain > target_gain {
                self.rx_gain = (self.rx_gain - gain_step).max(target_gain);
            }
            *out = received * self.rx_gain;
        }
        self.rx = rx;

        // Mix segmented user station if active
        if let Some(ref mut user) = self.segmented_user_station {
            for sample in buffer.iter_mut() {
                if let Some(user_sample) = user.next_sample() {
                    if !mute_sidetone {
                        *sample += user_sample;
                    }
                } else {
                    break;
                }
                // Check for segment completion after each sample
                if let Some(segment_type) = user.check_segment_completion() {
                    completed_segments.push((user.id, segment_type));
                }
            }
            // Final check for any remaining segment completions
            while let Some(segment_type) = user.check_segment_completion() {
                completed_segments.push((user.id, segment_type));
            }
            if user.is_completed() {
                user_completed = Some(user.id);
                self.segmented_user_station = None;
            }
        }

        // Apply master volume, dither, and soft clipping
        let mut rng = rand::rng();
        for sample in buffer.iter_mut() {
            *sample *= self.settings.master_volume;
            // Add very small triangular dither to prevent audio artifacts
            let dither = (rng.random::<f32>() - 0.5) * 0.001;
            *sample += dither;
            // Soft clipping using tanh
            if sample.abs() > 0.8 {
                *sample = sample.signum() * (0.8 + 0.2 * ((*sample).abs() - 0.8).tanh());
            }
        }

        (completed_stations, user_completed, completed_segments)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NoiseSettings;
    use crate::contest::Exchange;

    const SAMPLE_RATE: u32 = 48_000;

    /// Default settings with the band noise switched off.
    fn silent_band() -> AudioSettings {
        AudioSettings {
            sample_rate: SAMPLE_RATE,
            noise_level: 0.0,
            ..AudioSettings::default()
        }
    }

    fn caller(id: u32, offset_hz: f32) -> StationParams {
        StationParams {
            id: StationId(id),
            callsign: "TEST".to_string(),
            exchange: Exchange::new(vec!["5NN".to_string()]),
            frequency_offset_hz: offset_hz,
            wpm: 20,
            amplitude: 0.5,
            reaction_delay_ms: 0,
        }
    }

    fn segment(content: &str, segment_type: MessageSegmentType) -> MessageSegment {
        MessageSegment {
            content: content.to_string(),
            segment_type,
        }
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    fn db(amplitude_ratio: f64) -> f64 {
        20.0 * amplitude_ratio.log10()
    }

    /// Render `seconds` of audio in device-sized blocks.
    fn render(mixer: &mut Mixer, seconds: f32) -> Vec<f32> {
        let mut output = vec![0.0; (seconds * SAMPLE_RATE as f32) as usize];
        for block in output.chunks_mut(512) {
            mixer.fill_buffer(block);
        }
        output
    }

    /// Level of a caller sending a string of dashes at `offset_hz`.
    fn caller_level(settings: &AudioSettings, offset_hz: f32) -> f64 {
        let mut mixer = Mixer::new(SAMPLE_RATE, settings.clone());
        mixer.add_station(&caller(1, offset_hz), "TTTTTTTT");
        rms(&render(&mut mixer, 2.0))
    }

    #[test]
    fn update_settings_keeps_device_sample_rate() {
        let device_settings = AudioSettings {
            sample_rate: 48000,
            ..AudioSettings::default()
        };
        let mut mixer = Mixer::new(48000, device_settings);

        // Saved config carries its own (stale) sample rate.
        let from_config = AudioSettings {
            sample_rate: 44100,
            master_volume: 0.3,
            ..AudioSettings::default()
        };
        mixer.update_settings(from_config);

        assert_eq!(mixer.settings.sample_rate, 48000);
        assert_eq!(mixer.settings.master_volume, 0.3);
    }

    #[test]
    fn off_frequency_callers_are_attenuated_by_the_receiver_filter() {
        // Measured through the whole mixer with the noise off; the levels are
        // far below the clipper's knee and far above the dither.
        let settings = silent_band();
        let bandwidth = settings.noise_bandwidth;
        let on_frequency = caller_level(&settings, 0.0);
        for offset in [bandwidth, -bandwidth] {
            let loss = db(caller_level(&settings, offset) / on_frequency);
            println!("caller at {offset:+.0} Hz: {loss:.1} dB");
            assert!(
                loss < -20.0,
                "caller at {offset:+} Hz only {loss:.1} dB down"
            );
        }
        // Default caller spread is +/-150 Hz: inside the passband, so the
        // loss at its edges is small.
        for offset in [150.0, -150.0] {
            let loss = db(caller_level(&settings, offset) / on_frequency);
            println!("caller at {offset:+.0} Hz: {loss:.1} dB");
            assert!(loss > -2.0, "caller at {offset:+} Hz lost {loss:.1} dB");
        }
    }

    #[test]
    fn callers_bypass_the_filter_when_it_is_set_to_noise_only() {
        let settings = AudioSettings {
            filter_callers: false,
            ..silent_band()
        };
        let on_frequency = caller_level(&settings, 0.0);
        let loss = db(caller_level(&settings, settings.noise_bandwidth) / on_frequency);
        assert!(
            loss.abs() < 0.5,
            "unfiltered caller changed by {loss:.1} dB"
        );
    }

    #[test]
    fn noise_follows_the_configured_passband_from_startup_and_after_changes() {
        fn tone_power(samples: &[f32], frequency: f64) -> f64 {
            let (mut re, mut im) = (0.0, 0.0);
            for (index, &sample) in samples.iter().enumerate() {
                let phase = std::f64::consts::TAU * frequency * index as f64 / SAMPLE_RATE as f64;
                re += sample as f64 * phase.cos();
                im += sample as f64 * phase.sin();
            }
            re * re + im * im
        }
        // Average over short frames so one random spectral null cannot decide
        fn band_power(samples: &[f32], frequency: f64) -> f64 {
            samples
                .as_chunks::<4800>()
                .0
                .iter()
                .map(|frame| tone_power(frame, frequency))
                .sum()
        }
        let quiet_effects = NoiseSettings {
            crash_rate: 0.0,
            crash_intensity: 0.0,
            pop_rate: 0.0,
            pop_intensity: 0.0,
            qrn_intensity: 0.0,
        };
        let narrow_high = AudioSettings {
            sample_rate: SAMPLE_RATE,
            tone_frequency_hz: 1000.0,
            noise_bandwidth: 100.0,
            noise: quiet_effects,
            ..AudioSettings::default()
        };
        let mut mixer = Mixer::new(SAMPLE_RATE, narrow_high.clone());
        let samples = render(&mut mixer, 4.0);
        assert!(band_power(&samples, 1000.0) > band_power(&samples, 600.0) * 100.0);

        mixer.update_settings(AudioSettings {
            tone_frequency_hz: 600.0,
            ..narrow_high
        });
        render(&mut mixer, 0.5);
        let samples = render(&mut mixer, 4.0);
        assert!(band_power(&samples, 600.0) > band_power(&samples, 1000.0) * 100.0);
    }

    #[test]
    fn sidetone_is_not_filtered() {
        // The same message through the narrowest and the widest receiver
        // filter, with the sidetone pitched outside the narrow one's reach.
        let render_sidetone = |bandwidth: f32| {
            let mut mixer = Mixer::new(
                SAMPLE_RATE,
                AudioSettings {
                    noise_bandwidth: bandwidth,
                    ..silent_band()
                },
            );
            mixer.play_user_message_segmented(
                MessageId(1),
                &[segment("TEST", MessageSegmentType::Cq)],
                25,
            );
            render(&mut mixer, 1.0)
        };
        let narrow = render_sidetone(100.0);
        let wide = render_sidetone(1000.0);
        let difference = narrow
            .iter()
            .zip(&wide)
            .fold(0.0_f32, |max, (a, b)| max.max((a - b).abs()));
        // Only the output dither (+/-0.0005) differs between the renders
        assert!(difference < 0.002, "sidetone changed by {difference}");

        // Sidetone level is 0.8 times master volume, and it starts at once
        let peak = narrow.iter().fold(0.0_f32, |max, &x| max.max(x.abs()));
        let expected = 0.8 * AudioSettings::default().master_volume;
        assert!((peak - expected).abs() < 0.01, "sidetone peak {peak}");
        let first_10_ms = &narrow[..SAMPLE_RATE as usize / 100];
        assert!(rms(first_10_ms) > 0.1, "sidetone was delayed");
    }

    #[test]
    fn user_events_do_not_depend_on_buffer_size() {
        // Segment completions arrive in order, each before the message
        // completes, at the same sample position whatever the device's
        // buffer size.
        let events_for = |block: usize| {
            let mut mixer = Mixer::new(SAMPLE_RATE, silent_band());
            mixer.play_user_message_segmented(
                MessageId(7),
                &[
                    segment("K1ABC", MessageSegmentType::TheirCallsign),
                    segment("5NN 05", MessageSegmentType::OurExchange),
                ],
                30,
            );
            let mut events = Vec::new();
            let mut buffer = vec![0.0; block];
            let mut position = 0;
            while position < SAMPLE_RATE as usize * 6 {
                let (_, completed, segments) = mixer.fill_buffer(&mut buffer);
                for (id, segment_type) in segments {
                    assert_eq!(id, MessageId(7));
                    events.push((format!("{segment_type:?}"), position / 4096));
                }
                if let Some(id) = completed {
                    assert_eq!(id, MessageId(7));
                    events.push(("complete".to_string(), position / 4096));
                }
                position += block;
            }
            events
        };
        let coarse = events_for(4096);
        assert_eq!(
            coarse
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["TheirCallsign", "OurExchange", "complete"]
        );
        // Smaller buffers report within the same 4096-sample window
        for block in [64, 512, 1024] {
            assert_eq!(events_for(block), coarse, "block size {block}");
        }
    }

    #[test]
    fn callers_keep_sending_and_complete_while_rx_is_muted() {
        let settings = AudioSettings {
            mute_sidetone_during_tx: true,
            ..silent_band()
        };
        assert!(settings.mute_rx_during_tx);
        let mut mixer = Mixer::new(SAMPLE_RATE, settings);
        // A long transmission by the user, and a short one by a caller
        mixer.play_user_message_segmented(
            MessageId(1),
            &[segment("CQ CQ CQ TEST", MessageSegmentType::Cq)],
            20,
        );
        mixer.add_station(&caller(9, 0.0), "E");

        let mut completed = Vec::new();
        let mut output = Vec::new();
        let mut buffer = vec![0.0; 512];
        for _ in 0..SAMPLE_RATE as usize / 512 {
            let (stations, user, _) = mixer.fill_buffer(&mut buffer);
            assert!(user.is_none(), "the user message should still be going");
            completed.extend(stations);
            output.extend_from_slice(&buffer);
        }
        assert_eq!(completed, [StationId(9)]);
        // Nothing but dither is heard: RX and sidetone are both muted
        let after_ramp = &output[SAMPLE_RATE as usize / 50..];
        let peak = after_ramp.iter().fold(0.0_f32, |max, &x| max.max(x.abs()));
        assert!(peak < 0.001, "heard {peak} while muted");
    }

    #[test]
    fn rx_fades_out_for_tx_and_back_in_afterwards() {
        let settings = AudioSettings {
            mute_sidetone_during_tx: true,
            ..silent_band()
        };
        let mut mixer = Mixer::new(SAMPLE_RATE, settings);
        // A caller holding a long string of dashes throughout
        mixer.add_station(&caller(1, 0.0), "TTTTTTTTTTTTTTTTTTTTTTTT");
        let before = render(&mut mixer, 0.5);
        mixer.play_user_message_segmented(
            MessageId(1),
            &[segment("E", MessageSegmentType::Cq)],
            20,
        );
        let mut during = vec![0.0; 2048];
        let (_, completed, _) = mixer.fill_buffer(&mut during);
        assert!(completed.is_none());
        // Run on until the user's message has finished, then listen again
        let mut buffer = vec![0.0; 512];
        while mixer.segmented_user_station.is_some() {
            mixer.fill_buffer(&mut buffer);
        }
        let after = render(&mut mixer, 0.5);

        // Muting is a ramp of about 5 ms, not a cut: still audible in the
        // first millisecond, silent after 10 ms.
        assert!(rms(&during[..48]) > 0.05, "RX was cut instantly");
        assert!(rms(&during[480..]) < 0.001, "RX was not muted");
        // A 600 Hz tone at the caller's level moves at most 0.03 per sample;
        // a hard cut at a peak would be ten times that.
        let largest_step = during
            .windows(2)
            .fold(0.0_f32, |max, pair| max.max((pair[1] - pair[0]).abs()));
        assert!(largest_step < 0.05, "mute stepped by {largest_step}");
        // The caller was sending all along and is heard again at full level
        let recovered = db(rms(&after[4800..]) / rms(&before[4800..]));
        assert!(recovered.abs() < 1.5, "RX came back {recovered:+.1} dB");
    }

    #[test]
    fn render_scratch_does_not_grow_for_device_sized_buffers() {
        let mut mixer = Mixer::new(SAMPLE_RATE, AudioSettings::default());
        let capacity = mixer.rx.capacity();
        for size in [64, 512, 4096, RX_SCRATCH_CAPACITY] {
            mixer.fill_buffer(&mut vec![0.0; size]);
            assert_eq!(mixer.rx.capacity(), capacity, "reallocated at {size}");
        }
    }
}
