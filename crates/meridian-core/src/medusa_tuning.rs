//! Gameplay tuning for the fully equipped player Medusa.
pub(crate) const SINGULARITY_TONNES: u16 = 60_000;
pub(crate) const ALIEN_SHIELD_HUNDREDTHS: u32 = 552_000;
pub(crate) const ALIEN_SHIELD_RECHARGE_MULTIPLIER: u64 = 2;
/// Speed, acceleration, pitch, yaw and roll in the existing flight units.
pub(crate) const IMPULSE_RATES: (f32, f32, f32, f32, f32) = (80.0, 24.0, 2.1, 2.0, 2.4);
pub(crate) const ALIEN_LASER_DAMAGE_HUNDREDTHS: u16 = 12_800;
pub(crate) const ALIEN_LASER_COOLDOWN_TICKS: u8 = 4;
pub(crate) const ALIEN_TARGET_LIMIT: usize = 4;
/// Cosine of the maximum 30° aim error from the active mount.
pub(crate) const ALIEN_TARGET_CONE_COSINE: f64 = 0.866_025_403_784_438_6;
