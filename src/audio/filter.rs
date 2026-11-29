//! Receiver CW filter: a Butterworth bandpass shared by everything the
//! receiver hears (band noise and callers), but not the user's sidetone.
//!
//! The passband is centred on the tone frequency in linear Hz, as a receiver's
//! IF filter is: edges at `tone ± bandwidth / 2`. The design is a Butterworth
//! bandpass realised as cascaded second-order sections, with coefficients and
//! state in `f64` so narrow passbands stay stable at high sample rates.

/// Rejection required one bandwidth away from the tone frequency.
const TARGET_REJECTION_DB: f64 = 20.0;
/// Lowest prototype order; the bandpass has twice this order.
const MIN_PROTOTYPE_ORDER: usize = 5;
/// Highest prototype order, used when the passband is wide relative to the tone.
const MAX_PROTOTYPE_ORDER: usize = 10;
/// Lowest passband edge, for bandwidths that would reach zero or below.
const MIN_LOW_EDGE_HZ: f64 = 50.0;
/// Narrowest passband the filter will realise.
const MIN_BANDWIDTH_HZ: f64 = 20.0;
/// Highest passband edge, as a fraction of the sample rate.
const MAX_HIGH_EDGE: f64 = 0.45;
/// Crossfade between the old and new filter when the passband changes.
const CROSSFADE_SECONDS: f64 = 0.05;

/// Passband edges in Hz for a tone frequency and bandwidth.
///
/// Edges are `center ± bandwidth / 2`, limited to `MIN_LOW_EDGE_HZ` below and
/// to `MAX_HIGH_EDGE` of the sample rate above, so every combination the
/// settings allow gives `0 < low < high < sample_rate / 2`.
pub fn passband_edges(sample_rate: u32, center: f32, bandwidth: f32) -> (f64, f64) {
    let fs = sample_rate as f64;
    let ceiling = MAX_HIGH_EDGE * fs;
    let center = (center as f64).clamp(MIN_LOW_EDGE_HZ, ceiling);
    let half = (bandwidth as f64).max(MIN_BANDWIDTH_HZ) / 2.0;
    let high = (center + half).min(ceiling);
    let low = (center - half)
        .max(MIN_LOW_EDGE_HZ)
        .min(high - MIN_BANDWIDTH_HZ);
    (low, high)
}

/// One second-order bandpass section, `b0 (1 - z^-2) / (1 + a1 z^-1 + a2 z^-2)`,
/// in transposed direct form II.
#[derive(Clone, Copy, Default)]
struct Section {
    b0: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Section {
    /// Bilinear transform of the analog section `s / (s^2 + c1 s + c0)`, with
    /// its gain set to 1 at the digital frequency `omega_center` (radians per
    /// sample). `k` is twice the sample rate.
    fn design(c1: f64, c0: f64, k: f64, omega_center: f64) -> Self {
        let a0 = k * k + c1 * k + c0;
        let mut section = Self {
            b0: 1.0,
            a1: (2.0 * c0 - 2.0 * k * k) / a0,
            a2: (k * k - c1 * k + c0) / a0,
            z1: 0.0,
            z2: 0.0,
        };
        section.b0 = 1.0 / section.gain(omega_center);
        section
    }

    /// Magnitude response at `omega` radians per sample.
    fn gain(&self, omega: f64) -> f64 {
        let (c1, s1) = (omega.cos(), omega.sin());
        let (c2, s2) = ((2.0 * omega).cos(), (2.0 * omega).sin());
        // Numerator b0 (1 - e^{-2jw}); denominator 1 + a1 e^{-jw} + a2 e^{-2jw}
        let (nr, ni) = (self.b0 * (1.0 - c2), self.b0 * s2);
        let (dr, di) = (
            1.0 + self.a1 * c1 + self.a2 * c2,
            -self.a1 * s1 - self.a2 * s2,
        );
        ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.z2 - self.a1 * y;
        self.z2 = -self.b0 * x - self.a2 * y;
        y
    }
}

/// A Butterworth bandpass as cascaded second-order sections.
#[derive(Clone)]
struct Cascade {
    sections: [Section; MAX_PROTOTYPE_ORDER],
    len: usize,
}

impl Cascade {
    fn design(sample_rate: u32, center: f32, bandwidth: f32) -> Self {
        let fs = sample_rate as f64;
        let k = 2.0 * fs;
        // Analog frequency that the bilinear transform maps to `hz`
        let warp = |hz: f64| k * (std::f64::consts::PI * hz / fs).tan();

        let (low, high) = passband_edges(sample_rate, center, bandwidth);
        let (w_low, w_high) = (warp(low), warp(high));
        let w0_squared = w_low * w_high;
        let width = w_high - w_low;
        let omega_center = 2.0 * (w0_squared.sqrt() / k).atan();

        // Prototype order that reaches the target rejection one bandwidth
        // above the tone, which is always the shallower side. A Butterworth
        // prototype of order n attenuates by 10 log10(1 + x^(2n)) at
        // normalised frequency x.
        let reject_hz = center as f64 + (high - low);
        let order = if reject_hz < 0.49 * fs {
            let w = warp(reject_hz);
            let x = (w * w - w0_squared) / (width * w);
            let needed = (10.0_f64.powf(TARGET_REJECTION_DB / 10.0) - 1.0).ln() / (2.0 * x.ln());
            if needed.is_finite() && needed > 0.0 {
                (needed.ceil() as usize).clamp(MIN_PROTOTYPE_ORDER, MAX_PROTOTYPE_ORDER)
            } else {
                MAX_PROTOTYPE_ORDER
            }
        } else {
            MIN_PROTOTYPE_ORDER
        };

        let mut sections = [Section::default(); MAX_PROTOTYPE_ORDER];
        let mut len = 0;
        let mut push = |c1: f64, c0: f64| {
            sections[len] = Section::design(c1, c0, k, omega_center);
            len += 1;
        };

        // Low-pass prototype poles on the unit circle's left half. Each maps
        // to the roots of s^2 - width * p * s + w0^2. Conjugate prototype
        // poles give conjugate roots, so only the upper half is visited.
        for index in 0..order {
            let theta = std::f64::consts::PI * (2 * index + order + 1) as f64 / (2 * order) as f64;
            let (pr, pi) = (theta.cos(), theta.sin());
            if pi.abs() < 1e-9 {
                // Real prototype pole (-1): one section, s^2 + width s + w0^2
                push(width, w0_squared);
            } else if pi > 0.0 {
                // discriminant = (width p)^2 - 4 w0^2
                let (br, bi) = (width * pr, width * pi);
                let (dr, di) = (br * br - bi * bi - 4.0 * w0_squared, 2.0 * br * bi);
                let magnitude = (dr * dr + di * di).sqrt();
                let root_r = ((magnitude + dr) / 2.0).max(0.0).sqrt();
                let root_i = ((magnitude - dr) / 2.0).max(0.0).sqrt().copysign(di);
                for sign in [1.0, -1.0] {
                    let (sr, si) = ((br + sign * root_r) / 2.0, (bi + sign * root_i) / 2.0);
                    // Section with poles s and conj(s)
                    push(-2.0 * sr, sr * sr + si * si);
                }
            }
        }

        Self { sections, len }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let mut y = x;
        for section in &mut self.sections[..self.len] {
            y = section.process(y);
        }
        y
    }

    /// Magnitude response at `hz`.
    #[cfg(test)]
    fn gain(&self, sample_rate: u32, hz: f64) -> f64 {
        let omega = std::f64::consts::TAU * hz / sample_rate as f64;
        self.sections[..self.len]
            .iter()
            .map(|section| section.gain(omega))
            .product()
    }
}

/// The receiver filter, with click-free passband changes.
pub struct ReceiverFilter {
    sample_rate: u32,
    /// Passband (tone, bandwidth) of `current`
    passband: (f32, f32),
    current: Cascade,
    /// Filter being faded out after a passband change
    previous: Option<Cascade>,
    fade_position: u32,
    fade_length: u32,
    /// Passband requested while a fade was running
    pending: Option<(f32, f32)>,
}

impl ReceiverFilter {
    pub fn new(sample_rate: u32, center: f32, bandwidth: f32) -> Self {
        Self {
            sample_rate,
            passband: (center, bandwidth),
            current: Cascade::design(sample_rate, center, bandwidth),
            previous: None,
            fade_position: 0,
            fade_length: ((CROSSFADE_SECONDS * sample_rate as f64) as u32).max(1),
            pending: None,
        }
    }

    /// Change the passband. The old and new filters are crossfaded, so moving
    /// a slider does not click. A change requested during a crossfade takes
    /// effect when that crossfade ends.
    pub fn set_passband(&mut self, center: f32, bandwidth: f32) {
        let requested = (center, bandwidth);
        if self.previous.is_some() {
            self.pending = (requested != self.passband).then_some(requested);
        } else if requested != self.passband {
            self.start_fade(requested);
        }
    }

    fn start_fade(&mut self, passband: (f32, f32)) {
        let next = Cascade::design(self.sample_rate, passband.0, passband.1);
        self.previous = Some(std::mem::replace(&mut self.current, next));
        self.passband = passband;
        self.fade_position = 0;
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let x = input as f64;
        let y = self.current.process(x);
        let Some(previous) = &mut self.previous else {
            return y as f32;
        };
        let old = previous.process(x);
        let mix = self.fade_position as f64 / self.fade_length as f64;
        self.fade_position += 1;
        if self.fade_position >= self.fade_length {
            self.previous = None;
            if let Some(pending) = self.pending.take() {
                self.start_fade(pending);
            }
        }
        (old + (y - old) * mix) as f32
    }

    pub fn process_buffer(&mut self, buffer: &mut [f32]) {
        for sample in buffer.iter_mut() {
            *sample = self.process(*sample);
        }
    }

    /// Steady-state magnitude response at `hz`, in dB.
    #[cfg(test)]
    pub fn response_db(&self, hz: f64) -> f64 {
        20.0 * self.current.gain(self.sample_rate, hz).log10()
    }

    #[cfg(test)]
    pub fn order(&self) -> usize {
        2 * self.current.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RATES: [u32; 3] = [44_100, 48_000, 96_000];

    /// Every tone/bandwidth pair the settings sliders can reach, coarsely.
    fn slider_grid() -> impl Iterator<Item = (f32, f32)> {
        (400..=1000).step_by(50).flat_map(|tone| {
            (100..=1000)
                .step_by(50)
                .map(move |bw| (tone as f32, bw as f32))
        })
    }

    #[test]
    fn edges_are_valid_for_every_slider_setting() {
        for sample_rate in SAMPLE_RATES {
            for (tone, bandwidth) in slider_grid() {
                let (low, high) = passband_edges(sample_rate, tone, bandwidth);
                assert!(
                    0.0 < low && low < high && high < sample_rate as f64 / 2.0,
                    "{tone}/{bandwidth} at {sample_rate}: {low}..{high}"
                );
            }
        }
        // Centred on the tone in linear Hz when nothing is limited
        assert_eq!(passband_edges(48_000, 600.0, 350.0), (425.0, 775.0));
        // A bandwidth that would reach below zero keeps its upper edge
        assert_eq!(passband_edges(48_000, 400.0, 1000.0), (50.0, 900.0));
    }

    #[test]
    fn passband_is_flat_and_edges_are_at_minus_3_db() {
        for sample_rate in SAMPLE_RATES {
            for (tone, bandwidth) in slider_grid() {
                let filter = ReceiverFilter::new(sample_rate, tone, bandwidth);
                let (low, high) = passband_edges(sample_rate, tone, bandwidth);
                for edge in [low, high] {
                    let db = filter.response_db(edge);
                    assert!(
                        (db + 3.01).abs() < 0.05,
                        "{tone}/{bandwidth} at {sample_rate}: edge {edge} Hz is {db:.2} dB"
                    );
                }
                // Butterworth: no ripple, so nothing in the passband exceeds
                // 0 dB and the middle half is within half a dB.
                let width = high - low;
                for step in 0..=20 {
                    let hz = low + width * step as f64 / 20.0;
                    let db = filter.response_db(hz);
                    assert!(db < 0.01, "{tone}/{bandwidth}: {db:.3} dB at {hz} Hz");
                    if (5..=15).contains(&step) {
                        assert!(db > -0.5, "{tone}/{bandwidth}: {db:.3} dB at {hz} Hz");
                    }
                }
            }
        }
    }

    #[test]
    fn rejects_at_least_20_db_one_bandwidth_from_the_tone() {
        let mut highest_order = 0;
        for sample_rate in SAMPLE_RATES {
            for (tone, bandwidth) in slider_grid() {
                let filter = ReceiverFilter::new(sample_rate, tone, bandwidth);
                highest_order = highest_order.max(filter.order());
                let (low, high) = passband_edges(sample_rate, tone, bandwidth);
                let width = high - low;
                for hz in [tone as f64 + width, tone as f64 - width] {
                    if hz <= 0.0 {
                        continue;
                    }
                    let db = filter.response_db(hz);
                    assert!(
                        db <= -TARGET_REJECTION_DB,
                        "{tone}/{bandwidth} at {sample_rate}: only {db:.1} dB at {hz} Hz (order {})",
                        filter.order()
                    );
                }
            }
        }
        println!("highest filter order used: {highest_order}");
        // The default passband uses the minimum order
        assert_eq!(ReceiverFilter::new(48_000, 600.0, 350.0).order(), 10);
    }

    #[test]
    fn measured_tone_gain_matches_the_designed_response() {
        // Run real sine waves through the filter, including the narrowest
        // passband at the highest sample rate, where a single-precision
        // filter would be at most risk.
        for (sample_rate, tone, bandwidth) in [
            (48_000, 600.0, 350.0),
            (96_000, 400.0, 100.0),
            (44_100, 1000.0, 1000.0),
        ] {
            for offset in [0.0, 0.4, 0.5, 1.0] {
                let hz = tone as f64 + offset * bandwidth as f64;
                let mut filter = ReceiverFilter::new(sample_rate, tone, bandwidth);
                let total = sample_rate as usize * 2;
                let mut power = 0.0;
                for index in 0..total {
                    let phase = std::f64::consts::TAU * hz * index as f64 / sample_rate as f64;
                    let output = filter.process(phase.sin() as f32);
                    assert!(output.is_finite());
                    // Skip the first second while the filter settles
                    if index >= total / 2 {
                        power += (output as f64).powi(2);
                    }
                }
                let measured = 10.0 * (power / (total / 2) as f64 / 0.5).log10();
                let designed = filter.response_db(hz);
                assert!(
                    (measured - designed).abs() < 0.1,
                    "{tone}/{bandwidth} at {sample_rate}, {hz} Hz: measured {measured:.2} dB, designed {designed:.2} dB"
                );
            }
        }
    }

    #[test]
    fn passband_change_does_not_click() {
        // A steady in-band tone while the bandwidth is swept, as when a
        // slider is dragged. Without crossfading, swapping coefficients under
        // a narrow high-order filter produces a burst well above the tone.
        let sample_rate = 48_000;
        let mut filter = ReceiverFilter::new(sample_rate, 600.0, 100.0);
        let mut peak = 0.0_f32;
        let mut largest_step = 0.0_f32;
        let mut last = 0.0_f32;
        for index in 0..sample_rate as usize * 3 {
            // A new bandwidth every 10 ms from one second in
            if index >= sample_rate as usize && index % 480 == 0 {
                let step = (index - sample_rate as usize) / 480;
                filter.set_passband(600.0, 100.0 + (step % 90) as f32 * 10.0);
            }
            let phase = std::f64::consts::TAU * 600.0 * index as f64 / sample_rate as f64;
            let output = filter.process(phase.sin() as f32);
            if index >= sample_rate as usize {
                peak = peak.max(output.abs());
                largest_step = largest_step.max((output - last).abs());
            }
            last = output;
        }
        // A unit 600 Hz sine moves at most 2 pi 600 / 48000 = 0.079 per sample
        assert!(peak < 1.05, "peak {peak}");
        assert!(largest_step < 0.1, "sample-to-sample step {largest_step}");
    }

    #[test]
    fn last_requested_passband_wins() {
        let mut filter = ReceiverFilter::new(48_000, 600.0, 350.0);
        filter.set_passband(600.0, 200.0);
        filter.set_passband(700.0, 500.0);
        filter.set_passband(800.0, 250.0);
        for _ in 0..48_000 {
            filter.process(0.0);
        }
        assert_eq!(filter.passband, (800.0, 250.0));
        assert!(filter.previous.is_none() && filter.pending.is_none());
        assert!((filter.response_db(675.0) + 3.01).abs() < 0.05);

        // Returning to the passband being faded in cancels a queued change
        filter.set_passband(600.0, 350.0);
        filter.set_passband(900.0, 100.0);
        filter.set_passband(600.0, 350.0);
        for _ in 0..48_000 {
            filter.process(0.0);
        }
        assert_eq!(filter.passband, (600.0, 350.0));
    }

    #[test]
    #[ignore = "diagnostic report; run explicitly with --ignored --nocapture"]
    fn report_filter_response() {
        for (tone, bandwidth) in [(600.0, 350.0), (600.0, 200.0), (600.0, 500.0)] {
            let filter = ReceiverFilter::new(48_000, tone, bandwidth);
            println!(
                "\n{tone} Hz tone, {bandwidth} Hz bandwidth, order {}",
                filter.order()
            );
            for offset in [
                -350, -250, -200, -150, -100, -50, 0, 50, 100, 150, 200, 250, 350,
            ] {
                let hz = tone as f64 + offset as f64;
                println!(
                    "  {offset:+5} Hz ({hz:5.0} Hz): {:7.2} dB",
                    filter.response_db(hz)
                );
            }
        }
    }
}
