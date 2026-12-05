//! Named on/off animations (hover expansions, drawers, folders…).
//!
//! Each animation is a `bool` easing between 0.0 (off) and 1.0 (on). The
//! app keeps `now` in sync from window frames while anything is moving.

use iced::Animation;
use iced::animation::Easing;
use iced::time::{Duration, Instant};
use std::collections::HashMap;

#[derive(Default)]
pub struct Anims {
    map: HashMap<String, Animation<bool>>,
}

fn new_animation(state: bool) -> Animation<bool> {
    Animation::new(state).duration(Duration::from_millis(190)).easing(Easing::EaseOutCubic)
}

impl Anims {
    /// Animates `key` towards `on`. A key seen for the first time starts
    /// from the opposite state, so it animates in.
    pub fn go(&mut self, key: impl Into<String>, on: bool, now: Instant) {
        let anim = self.map.entry(key.into()).or_insert_with(|| new_animation(!on));
        if anim.value() != on {
            anim.go_mut(on, now);
        }
    }

    /// Like [`go`](Self::go), but a new key starts from `from`.
    pub fn go_from(&mut self, key: impl Into<String>, from: bool, on: bool, now: Instant) {
        let anim = self.map.entry(key.into()).or_insert_with(|| new_animation(from));
        if anim.value() != on {
            anim.go_mut(on, now);
        }
    }

    /// Like [`go`](Self::go), with its own duration (for longer moves).
    pub fn go_for(&mut self, key: impl Into<String>, on: bool, now: Instant, millis: u64) {
        let key = key.into();
        let anim = self.map.remove(&key).unwrap_or_else(|| new_animation(!on));
        let mut anim = anim.duration(Duration::from_millis(millis));
        if anim.value() != on {
            anim.go_mut(on, now);
        }
        self.map.insert(key, anim);
    }

    /// Sets `key` without animating.
    pub fn snap(&mut self, key: impl Into<String>, on: bool) {
        self.map.insert(key.into(), new_animation(on));
    }

    /// Progress of `key` in `0.0..=1.0` (0 when unknown).
    pub fn get(&self, key: &str, now: Instant) -> f32 {
        self.get_or(key, now, false)
    }

    pub fn get_or(&self, key: &str, now: Instant, default: bool) -> f32 {
        match self.map.get(key) {
            Some(a) => a.interpolate(0.0, 1.0, now),
            None => f32::from(u8::from(default)),
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.map.values().any(|a| a.is_animating(now))
    }

    pub fn forget(&mut self, key: &str) {
        self.map.remove(key);
    }

    pub fn forget_prefix(&mut self, prefix: &str) {
        self.map.retain(|k, _| !k.starts_with(prefix));
    }
}

/// Smooth 0..1 → 0..1 used for derived motion (e.g. hiding siblings).
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
