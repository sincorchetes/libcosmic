use std::time::{Duration, Instant};

/// A simple linear interpolation calculation function.
/// p = `percent_complete` in decimal form
#[must_use]
pub fn lerp(start: f32, end: f32, p: f32) -> f32 {
    (1.0 - p) * start + p * end
}

/// A fast smooth interpolation calculation function.
/// p = `percent_complete` in decimal form
#[must_use]
pub fn slerp(start: f32, end: f32, p: f32) -> f32 {
    let t = smootherstep(p);
    (1.0 - t) * start + t * end
}

/// utility function which maps a value [0, 1] -> [0, 1] using the smootherstep function
pub fn smootherstep(t: f32) -> f32 {
    (6.0 * t.powi(5) - 15.0 * t.powi(4) + 10.0 * t.powi(3)).clamp(0.0, 1.0)
}

#[derive(Default, Debug)]
pub struct State {
    pub last_change: Option<Instant>,
}

impl State {
    pub fn changed(&mut self, dur: Duration) {
        let t = self.t(dur, false);
        let diff = dur.mul_f32(t.abs());
        let now = Instant::now();
        self.last_change = Some(now.checked_sub(diff).unwrap_or(now));
    }

    pub fn anim_done(&mut self, dur: Duration) {
        if self
            .last_change
            .is_some_and(|t| Instant::now().duration_since(t) > dur)
        {
            self.last_change = None;
        }
    }

    /// Compute normalized progress `t` using floating-point division for better
    /// precision (matching cosmic-comp's approach which avoids integer
    /// `as_millis()` division).
    pub fn t(&self, dur: Duration, forward: bool) -> f32 {
        let res = self.last_change.map_or(1., |t| {
            (Instant::now().duration_since(t).as_secs_f64() / dur.as_secs_f64()) as f32
        });
        if forward { res } else { 1. - res }
    }
}

/// Parameters for a spring-based animation model.
///
/// Inspired by cosmic-comp's spring physics system. Spring animations produce
/// smooth, physically-motivated transitions that handle interruptions naturally
/// — when reversed mid-flight the spring continues from its current velocity.
#[derive(Debug, Clone, Copy)]
pub struct SpringParams {
    /// Spring stiffness (force per unit displacement). Higher = snappier.
    pub stiffness: f64,
    /// Damping coefficient (force per unit velocity). Higher = less oscillation.
    pub damping: f64,
    /// Mass of the object attached to the spring. Higher = more sluggish.
    pub mass: f64,
}

impl SpringParams {
    /// Create spring parameters.
    ///
    /// # Panics
    /// Panics if `mass` is zero or negative.
    #[must_use]
    pub fn new(stiffness: f64, damping: f64, mass: f64) -> Self {
        assert!(mass > 0.0, "mass must be positive");
        Self {
            stiffness,
            damping,
            mass,
        }
    }

    /// A snappy preset suitable for UI element toggles like maximize/minimize.
    #[must_use]
    pub fn snappy() -> Self {
        Self::new(800.0, 50.0, 1.0)
    }

    /// A smooth preset suitable for workspace transitions and page animations.
    #[must_use]
    pub fn smooth() -> Self {
        Self::new(400.0, 35.0, 1.0)
    }

    /// A gentle preset suitable for subtle background transitions.
    #[must_use]
    pub fn gentle() -> Self {
        Self::new(200.0, 25.0, 1.0)
    }
}

impl Default for SpringParams {
    fn default() -> Self {
        Self::smooth()
    }
}

/// A spring-based animation that transitions between two values using
/// physically-modeled spring dynamics.
///
/// Based on the damped harmonic oscillator model used in cosmic-comp for
/// workspace gesture animations and window transitions. The duration is
/// pre-computed at construction time (via Newton's method) to avoid repeated
/// expensive calculations during rendering.
#[derive(Debug, Clone)]
pub struct Spring {
    from: f64,
    to: f64,
    initial_velocity: f64,
    params: SpringParams,
    /// Pre-computed at construction, matching cosmic-comp's pattern.
    cached_duration: Duration,
    /// Tracks when this spring was started.
    started: Option<Instant>,
}

impl Spring {
    /// Convergence threshold for considering the spring "at rest".
    const EPSILON: f64 = 0.001;

    /// Create a new spring animation from `from` to `to` with an initial velocity.
    #[must_use]
    pub fn new(from: f64, to: f64, initial_velocity: f64, params: SpringParams) -> Self {
        let mut spring = Self {
            from,
            to,
            initial_velocity,
            params,
            cached_duration: Duration::ZERO,
            started: None,
        };
        spring.cached_duration = spring.compute_duration();
        spring
    }

    /// Create and immediately start a spring animation.
    #[must_use]
    pub fn start(from: f64, to: f64, initial_velocity: f64, params: SpringParams) -> Self {
        let mut spring = Self::new(from, to, initial_velocity, params);
        spring.started = Some(Instant::now());
        spring
    }

    /// Start or restart this spring from the current moment.
    pub fn begin(&mut self) {
        self.started = Some(Instant::now());
    }

    /// Retarget the spring to a new destination, preserving current position
    /// and velocity for a smooth interruption.
    pub fn retarget(&mut self, new_to: f64) {
        if let Some(started) = self.started {
            let elapsed = Instant::now().duration_since(started).as_secs_f64();
            let current_pos = self.position_at(elapsed);
            let current_vel = self.velocity_at(elapsed);
            self.from = current_pos;
            self.to = new_to;
            self.initial_velocity = current_vel;
            self.cached_duration = self.compute_duration();
            self.started = Some(Instant::now());
        } else {
            self.to = new_to;
            self.cached_duration = self.compute_duration();
        }
    }

    /// The pre-computed total duration of the spring animation.
    #[must_use]
    #[inline]
    pub fn duration(&self) -> Duration {
        self.cached_duration
    }

    /// Whether the spring animation has completed.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.started
            .map_or(true, |s| Instant::now().duration_since(s) >= self.cached_duration)
    }

    /// Whether the spring is currently animating.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.started.is_some() && !self.is_done()
    }

    /// Current value of the spring at the present moment.
    /// Returns `to` if the animation is done or not started.
    #[must_use]
    pub fn value(&self) -> f64 {
        match self.started {
            Some(started) => {
                let elapsed = Instant::now().duration_since(started).as_secs_f64();
                if elapsed >= self.cached_duration.as_secs_f64() {
                    self.to
                } else {
                    self.position_at(elapsed)
                }
            }
            None => self.to,
        }
    }

    /// Current value as f32, convenient for UI calculations.
    #[must_use]
    #[inline]
    pub fn value_f32(&self) -> f32 {
        self.value() as f32
    }

    /// Normalized progress [0.0, 1.0] from `from` to `to`.
    #[must_use]
    pub fn progress(&self) -> f64 {
        let range = self.to - self.from;
        if range.abs() < Self::EPSILON {
            return 1.0;
        }
        ((self.value() - self.from) / range).clamp(0.0, 1.0)
    }

    /// Evaluate the spring position at a given elapsed time (seconds).
    fn position_at(&self, t: f64) -> f64 {
        let displacement = self.from - self.to;
        let omega_n = (self.params.stiffness / self.params.mass).sqrt();
        let zeta = self.params.damping / (2.0 * (self.params.stiffness * self.params.mass).sqrt());

        let pos = if zeta < 1.0 {
            // Underdamped
            let omega_d = omega_n * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta * omega_n * t).exp();
            let a = displacement;
            let b = (self.initial_velocity + zeta * omega_n * displacement) / omega_d;
            decay * (a * (omega_d * t).cos() + b * (omega_d * t).sin())
        } else if (zeta - 1.0).abs() < 1e-6 {
            // Critically damped
            let a = displacement;
            let b = self.initial_velocity + omega_n * displacement;
            (-omega_n * t).exp() * (a + b * t)
        } else {
            // Overdamped
            let s1 = -omega_n * (zeta - (zeta * zeta - 1.0).sqrt());
            let s2 = -omega_n * (zeta + (zeta * zeta - 1.0).sqrt());
            let a = (self.initial_velocity - s2 * displacement) / (s1 - s2);
            let b = displacement - a;
            a * (s1 * t).exp() + b * (s2 * t).exp()
        };

        self.to + pos
    }

    /// Evaluate the spring velocity at a given elapsed time (seconds).
    fn velocity_at(&self, t: f64) -> f64 {
        let displacement = self.from - self.to;
        let omega_n = (self.params.stiffness / self.params.mass).sqrt();
        let zeta = self.params.damping / (2.0 * (self.params.stiffness * self.params.mass).sqrt());

        if zeta < 1.0 {
            // Underdamped
            let omega_d = omega_n * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta * omega_n * t).exp();
            let a = displacement;
            let b = (self.initial_velocity + zeta * omega_n * displacement) / omega_d;
            let cos_wd = (omega_d * t).cos();
            let sin_wd = (omega_d * t).sin();
            decay * ((-zeta * omega_n) * (a * cos_wd + b * sin_wd)
                + omega_d * (-a * sin_wd + b * cos_wd))
        } else if (zeta - 1.0).abs() < 1e-6 {
            // Critically damped
            let a = displacement;
            let b = self.initial_velocity + omega_n * displacement;
            (-omega_n * t).exp() * (b - omega_n * (a + b * t))
        } else {
            // Overdamped
            let s1 = -omega_n * (zeta - (zeta * zeta - 1.0).sqrt());
            let s2 = -omega_n * (zeta + (zeta * zeta - 1.0).sqrt());
            let a = (self.initial_velocity - s2 * displacement) / (s1 - s2);
            let b = displacement - a;
            a * s1 * (s1 * t).exp() + b * s2 * (s2 * t).exp()
        }
    }

    /// Compute the total duration until the spring is within EPSILON of `to`.
    /// Uses iterative evaluation (matching cosmic-comp's cached approach).
    fn compute_duration(&self) -> Duration {
        let dt = 1.0 / 240.0; // 240 Hz sampling
        let max_time = 10.0; // 10 second hard limit
        let mut t = 0.0;
        let mut last_active = 0.0;

        while t < max_time {
            let pos = self.position_at(t);
            let vel = self.velocity_at(t);
            if (pos - self.to).abs() > Self::EPSILON || vel.abs() > Self::EPSILON {
                last_active = t;
            } else if t - last_active > 0.05 {
                // Settled for 50ms — done
                break;
            }
            t += dt;
        }

        Duration::from_secs_f64(last_active + 0.01)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_reaches_target() {
        let spring = Spring::new(0.0, 1.0, 0.0, SpringParams::snappy());
        let final_pos = spring.position_at(spring.duration().as_secs_f64());
        assert!(
            (final_pos - 1.0).abs() < Spring::EPSILON * 10.0,
            "Spring did not converge: final_pos={final_pos}"
        );
    }

    #[test]
    fn spring_duration_is_cached() {
        let spring = Spring::new(0.0, 100.0, 0.0, SpringParams::smooth());
        let d1 = spring.duration();
        let d2 = spring.duration();
        assert_eq!(d1, d2, "Duration should be cached and deterministic");
    }

    #[test]
    fn spring_retarget_preserves_continuity() {
        let mut spring = Spring::start(0.0, 1.0, 0.0, SpringParams::snappy());
        std::thread::sleep(Duration::from_millis(10));
        let val_before = spring.value();
        spring.retarget(2.0);
        let val_after = spring.value();
        // Values should be close (continuity)
        assert!(
            (val_before - val_after).abs() < 0.1,
            "Retarget broke continuity: {val_before} vs {val_after}"
        );
    }

    #[test]
    fn floating_point_progress_precision() {
        let state = State {
            last_change: Some(Instant::now()),
        };
        let dur = Duration::from_millis(300);
        let t = state.t(dur, true);
        // Should be a small value near 0
        assert!(t >= 0.0 && t < 0.1, "t should be near 0 at start: {t}");
    }
}
