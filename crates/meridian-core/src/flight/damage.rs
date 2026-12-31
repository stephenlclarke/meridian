//! Exact shared player pools. World alone seals spends, berth resets and incoming hits.
use super::shield::{ShieldGrade, ShieldPools};
use super::weapons::PulseResources;
use super::{FireError, FlightMode, OrdinaryTarget, StepError, World};
use crate::save::{Reader, SaveError, Writer};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
mod capacity;
pub(super) use capacity::StepCapacity;
const INVALID: SaveError = SaveError::InvalidState("player resource replay");
// A compact count for short journals and a full-width count for long
// engagements. Reserve the high bit for contact evidence as before.
const MAX_EVENTS: usize = 1 << 20;
// An away berth, ECM relaunch and home berth must still fit after firing.
const RETURN_ENTRIES: usize = 3;
const CONTACT_HISTORY: u16 = 1 << 15;
const EXTENDED_COUNT: u16 = CONTACT_HISTORY - 1;
// The original right Naval contact tag collided with the front Pulse tag.
const RIGHT_NAVAL_CONTACT: u8 = 142;
const ALIEN_DIRECTED: u8 = 152;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Berth,
    EcmCancelledBerth,
    EcmLocalFlight,
    Pulse,
    Laser(super::OrdinaryWeapon),
    FacingLaser(super::FlightView, super::OrdinaryWeapon),
    MountedContact(super::FlightView, super::OrdinaryWeapon, [u32; 7]),
    UtilityStrike(super::FlightView, super::OrdinaryWeapon),
    AlienDirected(super::FlightView, [u32; 7], bool),
    Mining(u8),
}
impl Kind {
    fn retains_pose(self) -> bool {
        matches!(self, Self::MountedContact(..) | Self::AlienDirected(..))
    }
    fn records_laser(self) -> bool {
        matches!(
            self,
            Self::Pulse
                | Self::Laser(_)
                | Self::FacingLaser(..)
                | Self::MountedContact(..)
                | Self::AlienDirected(..)
        )
    }
    fn is_berth(self) -> bool {
        matches!(self, Self::Berth | Self::EcmCancelledBerth)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Event {
    clock: u64,
    kind: Kind,
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct State {
    enabled: bool,
    events: Arc<Vec<Event>>,
    // Derived on decode. Refits must not scan the complete firing history per shot.
    berths: Arc<Vec<u64>>,
    legacy_contact_events: usize,
    contact_poses: usize,
    contact_history: bool,
    #[cfg(test)]
    pub(super) ordinary_padding: usize,
    #[cfg(test)]
    pub(super) combat_padding: usize,
}
struct LaserSpend {
    utility: bool,
    alien_salvo: Option<u64>,
    mounted_pose: Option<[u32; 7]>,
    legacy_contact: bool,
    facing: super::FlightView,
    emission: u64,
    clock: u64,
    weapon: super::OrdinaryWeapon,
    item: u64,
}

impl State {
    pub(super) fn fresh() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }
    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }
    fn append(&self, clock: u64, kind: Kind) -> Result<Self, ()> {
        if !self.enabled {
            return Ok(self.clone());
        }
        let reserve = match kind {
            Kind::Berth | Kind::EcmCancelledBerth => 0,
            Kind::EcmLocalFlight => 1,
            _ => RETURN_ENTRIES,
        };
        if self.events.len() >= MAX_EVENTS - reserve {
            return Err(());
        }
        let mut next = self.clone();
        if kind.is_berth() {
            Arc::make_mut(&mut next.berths).push(clock);
        }
        next.contact_poses += usize::from(kind.retains_pose());
        next.contact_history |= kind.records_laser();
        Arc::make_mut(&mut next.events).push(Event { clock, kind });
        Ok(next)
    }
    pub(super) fn pulse(&self, clock: u64) -> Result<Self, FireError> {
        self.append(clock, Kind::Pulse)
            .map_err(|()| FireError::SequenceExhausted)
    }
    pub(super) fn laser(
        &self,
        clock: u64,
        weapon: super::OrdinaryWeapon,
    ) -> Result<Self, FireError> {
        if weapon == super::OrdinaryWeapon::FrontPulseLaser {
            return self.pulse(clock);
        }
        if !self.enabled || !weapon.is_laser() {
            return Err(FireError::NoFittedFrontLaser);
        }
        self.append(clock, Kind::Laser(weapon))
            .map_err(|()| FireError::SequenceExhausted)
    }
    pub(super) fn facing_laser(
        &self,
        clock: u64,
        weapon: super::OrdinaryWeapon,
        facing: super::FlightView,
        utility: bool,
        contact_pose: Option<super::Snapshot>,
    ) -> Result<Self, FireError> {
        if utility {
            if !self.enabled || !weapon.is_laser() {
                return Err(FireError::InvalidGeometry);
            }
            return self
                .append(clock, Kind::UtilityStrike(facing, weapon))
                .map_err(|()| FireError::SequenceExhausted);
        }
        if facing == super::FlightView::Front && contact_pose.is_none() {
            return self.laser(clock, weapon);
        }
        if !self.enabled || !weapon.is_laser() {
            return Err(FireError::InvalidGeometry);
        }
        let kind = contact_pose.map_or(Kind::FacingLaser(facing, weapon), |pose| {
            Kind::MountedContact(facing, weapon, mounted_pose(pose))
        });
        self.append(clock, kind)
            .map_err(|()| FireError::SequenceExhausted)
    }
    pub(super) fn alien_directed(
        &self,
        clock: u64,
        facing: super::FlightView,
        pose: super::Snapshot,
        followup: bool,
    ) -> Result<Self, FireError> {
        if !self.enabled {
            return Err(FireError::NoFittedFrontLaser);
        }
        self.append(
            clock,
            Kind::AlienDirected(facing, mounted_pose(pose), followup),
        )
        .map_err(|()| FireError::SequenceExhausted)
    }
    pub(super) fn has_rapid_spend(&self) -> bool {
        self.events.iter().any(|event| {
            matches!(event.kind, Kind::Laser(weapon) | Kind::FacingLaser(_, weapon) | Kind::MountedContact(_, weapon, _) | Kind::UtilityStrike(_, weapon) if weapon.cooldown_ticks() < super::weapons::PULSE_COOLDOWN_TICKS)
                || matches!(event.kind, Kind::AlienDirected(..))
        })
    }
    pub(super) fn alien_emission_allowance(&self) -> (bool, u64) {
        let mut alien = false;
        let mut followups = 0;
        for event in self.events.iter() {
            match event.kind {
                Kind::AlienDirected(_, _, followup) => {
                    alien = true;
                    followups += u64::from(followup);
                }
                Kind::Laser(super::OrdinaryWeapon::AlienLaser)
                | Kind::FacingLaser(_, super::OrdinaryWeapon::AlienLaser)
                | Kind::MountedContact(_, super::OrdinaryWeapon::AlienLaser, _)
                | Kind::UtilityStrike(_, super::OrdinaryWeapon::AlienLaser) => alien = true,
                _ => {}
            }
        }
        (alien, followups)
    }
    pub(super) fn quiet_since(&self, tick: u64, anchor: u64, physical: u64) -> bool {
        let Some(elapsed) = tick.checked_sub(anchor) else {
            return false;
        };
        let Some(through) = physical.checked_sub(elapsed) else {
            return false;
        };
        self.events.iter().all(|event| {
            event.kind.is_berth() || event.kind == Kind::EcmLocalFlight || event.clock <= through
        })
    }
    pub(super) fn berth_clock(&self, sequence: u64) -> Option<u64> {
        if !self.enabled {
            return None;
        }
        if sequence == 1 {
            return Some(0);
        }
        self.berths
            .get(usize::try_from(sequence.checked_sub(2)?).ok()?)
            .copied()
    }
    pub(super) fn cancelled_ecm_berths(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.events
            .iter()
            .filter(|e| e.kind.is_berth())
            .enumerate()
            .filter(|(_, e)| e.kind == Kind::EcmCancelledBerth)
            .map(|(index, e)| (index as u64 + 2, e.clock))
    }
    pub(super) fn ecm_launch_clocks(&self) -> impl Iterator<Item = u64> + '_ {
        self.events
            .iter()
            .filter(|e| e.kind == Kind::EcmLocalFlight)
            .map(|e| e.clock)
    }
    pub(super) fn mining(&self, clock: u64, body: u8) -> Result<Self, FireError> {
        if usize::from(body) >= crate::mining::BELT_BODY_COUNT || !self.enabled {
            return Err(FireError::InvalidGeometry);
        }
        self.append(clock, Kind::Mining(body))
            .map_err(|()| FireError::SequenceExhausted)
    }
    #[cfg(test)]
    pub(super) fn remove_mining_spend_for_test(&mut self, clock: u64, body: u8) -> bool {
        let Some(index) = self
            .events
            .iter()
            .position(|event| event.clock == clock && event.kind == Kind::Mining(body))
        else {
            return false;
        };
        Arc::make_mut(&mut self.events).remove(index);
        true
    }
    pub(super) fn step(
        &self,
        opening: FlightMode,
        next: FlightMode,
        clock: u64,
        cancelled_ecm_jump: bool,
        ecm_launch_admitted: bool,
    ) -> Result<Self, StepError> {
        if opening != FlightMode::Docked && next == FlightMode::Docked {
            self.append(
                clock,
                if cancelled_ecm_jump {
                    Kind::EcmCancelledBerth
                } else {
                    Kind::Berth
                },
            )
            .map_err(|()| StepError::TickOverflow)
        } else if ecm_launch_admitted {
            self.append(clock, Kind::EcmLocalFlight)
                .map_err(|()| StepError::TickOverflow)
        } else {
            Ok(self.clone())
        }
    }
    pub(super) fn encode(&self, w: &mut Writer) {
        w.bool(self.enabled);
        let flag = if self.contact_history {
            CONTACT_HISTORY
        } else {
            0
        };
        if self.events.len() >= usize::from(EXTENDED_COUNT) {
            w.u16(EXTENDED_COUNT | flag);
            w.u32(self.events.len() as u32);
        } else {
            w.u16(self.events.len() as u16 | flag);
        }
        if self.contact_history {
            w.u16(self.legacy_contact_events as u16);
        }
        for event in self.events.iter() {
            w.u64(event.clock);
            w.u8(match event.kind {
                Kind::Berth => 0,
                Kind::EcmCancelledBerth => 7,
                Kind::EcmLocalFlight => 8,
                Kind::Pulse => 1,
                Kind::UtilityStrike(view, super::OrdinaryWeapon::AlienLaser) => {
                    if view == super::FlightView::Front {
                        148
                    } else {
                        view.integral_tag(149)
                    }
                }
                Kind::UtilityStrike(view, weapon) => {
                    96 + 4 * weapon.tag()
                        + if view == super::FlightView::Front {
                            0
                        } else {
                            view.integral_tag(1)
                        }
                }
                Kind::Laser(super::OrdinaryWeapon::AlienLaser) => 9,
                Kind::Laser(weapon) => weapon.tag() + 1,
                // Keep the original three Naval tags for saves from the first hull issue.
                Kind::FacingLaser(view, super::OrdinaryWeapon::FrontNavalLaser) => {
                    view.integral_tag(64)
                }
                Kind::FacingLaser(view, weapon) => view.integral_tag(67 + 3 * weapon.tag()),
                Kind::AlienDirected(view, _, followup) => {
                    let base = ALIEN_DIRECTED + 4 * u8::from(followup);
                    if view == super::FlightView::Front {
                        base
                    } else {
                        view.integral_tag(base + 1)
                    }
                }
                Kind::MountedContact(view, super::OrdinaryWeapon::AlienLaser, _) => {
                    if view == super::FlightView::Front {
                        144
                    } else {
                        view.integral_tag(145)
                    }
                }
                Kind::MountedContact(
                    super::FlightView::Right,
                    super::OrdinaryWeapon::FrontNavalLaser,
                    _,
                ) => RIGHT_NAVAL_CONTACT,
                Kind::MountedContact(super::FlightView::Front, weapon, _) => 136 + weapon.tag(),
                Kind::MountedContact(view, weapon, _) => view.integral_tag(120 + 3 * weapon.tag()),
                Kind::Mining(body) => 32 + body,
            });
            if let Kind::MountedContact(_, _, bits) | Kind::AlienDirected(_, bits, _) = event.kind {
                for word in bits {
                    w.u32(word);
                }
            }
        }
    }
    pub(super) fn decode(r: &mut Reader<'_>, version: u16) -> Result<Self, SaveError> {
        let enabled = r.bool()?;
        let encoded_count = r.u16()?;
        let contact_history = version >= 17 && encoded_count & CONTACT_HISTORY != 0;
        let count = usize::from(if contact_history {
            encoded_count & !CONTACT_HISTORY
        } else {
            encoded_count
        });
        let count = if count == usize::from(EXTENDED_COUNT) {
            let extended = r.u32()? as usize;
            if extended < count {
                return Err(INVALID);
            }
            extended
        } else {
            count
        };
        let mut legacy_contact_events = if contact_history {
            usize::from(r.u16()?)
        } else {
            0
        };
        if legacy_contact_events > count {
            return Err(INVALID);
        }
        if count > MAX_EVENTS {
            return Err(INVALID);
        }
        let mut berths = Vec::new();
        let mut events = Vec::with_capacity(count.min(1024));
        for index in 0..count {
            let clock = r.u64()?;
            let kind = match r.u8()? {
                0 => Kind::Berth,
                1 => Kind::Pulse,
                7 if version >= 17 => Kind::EcmCancelledBerth,
                8 if version >= 17 => Kind::EcmLocalFlight,
                9 if version >= 17 => Kind::Laser(super::OrdinaryWeapon::AlienLaser),
                tag @ 3..=6 if version >= 16 => {
                    Kind::Laser(super::OrdinaryWeapon::from_tag(tag - 1)?)
                }
                tag @ 64..=66 if version >= 17 => Kind::FacingLaser(
                    super::medusa_lasers::INTEGRAL[usize::from(tag - 64)],
                    super::OrdinaryWeapon::FrontNavalLaser,
                ),
                tag @ (67..=69 | 73..=81 | 85..=87) if version >= 17 => {
                    let offset = tag - 67;
                    Kind::FacingLaser(
                        super::medusa_lasers::INTEGRAL[usize::from(offset % 3)],
                        super::OrdinaryWeapon::from_tag(offset / 3)?,
                    )
                }
                tag @ (96..=99 | 104..=119) if version >= 17 => {
                    let n = tag - 96;
                    let facing = match n % 4 {
                        0 => super::FlightView::Front,
                        i => super::medusa_lasers::INTEGRAL[usize::from(i - 1)],
                    };
                    Kind::UtilityStrike(facing, super::OrdinaryWeapon::from_tag(n / 4)?)
                }
                tag @ (120..=122 | 126..=142)
                    if contact_history && index >= legacy_contact_events =>
                {
                    let (facing, weapon) = match tag {
                        137 => (
                            super::FlightView::Rear,
                            super::OrdinaryWeapon::FrontNavalLaser.tag(),
                        ),
                        RIGHT_NAVAL_CONTACT => (
                            super::FlightView::Right,
                            super::OrdinaryWeapon::FrontNavalLaser.tag(),
                        ),
                        136..=141 => (super::FlightView::Front, tag - 136),
                        _ => {
                            let offset = tag - 120;
                            (
                                super::medusa_lasers::INTEGRAL[usize::from(offset % 3)],
                                offset / 3,
                            )
                        }
                    };
                    Kind::MountedContact(
                        facing,
                        super::OrdinaryWeapon::from_tag(weapon)?,
                        r.array(|r| r.u32())?,
                    )
                }
                tag @ 144..=159
                    if version >= 17
                        && ((148..=151).contains(&tag)
                            || contact_history && index >= legacy_contact_events) =>
                {
                    let face = match tag % 4 {
                        0 => super::FlightView::Front,
                        i => super::medusa_lasers::INTEGRAL[usize::from(i - 1)],
                    };
                    match tag {
                        144..=147 => Kind::MountedContact(
                            face,
                            super::OrdinaryWeapon::AlienLaser,
                            r.array(|r| r.u32())?,
                        ),
                        148..=151 => Kind::UtilityStrike(face, super::OrdinaryWeapon::AlienLaser),
                        _ => Kind::AlienDirected(face, r.array(|r| r.u32())?, tag >= 156),
                    }
                }
                tag @ 32..=43 if version >= 16 => Kind::Mining(tag - 32),
                _ => return Err(INVALID),
            };
            if !contact_history && kind.records_laser() {
                legacy_contact_events = index + 1;
            }
            if kind.is_berth() {
                berths.push(clock);
            }
            events.push(Event { clock, kind });
        }
        Ok(Self {
            enabled,
            berths: Arc::new(berths),
            contact_poses: events.iter().filter(|e| e.kind.retains_pose()).count(),
            events: Arc::new(events),
            #[cfg(test)]
            combat_padding: 0,
            legacy_contact_events,
            contact_history,
            #[cfg(test)]
            ordinary_padding: 0,
        })
    }
    /// Recover a right Naval contact written with the old front Pulse tag.
    /// Only a retained contact for the same emission and exact right ray can
    /// disambiguate it. The regular replay still verifies the fitted weapon,
    /// receipts and resource pools.
    pub(super) fn restore_legacy_right_naval(
        &mut self,
        traffic: &crate::traffic::State,
        missiles: &super::missiles::State,
    ) -> Result<(), SaveError> {
        use super::{FlightView, OrdinaryWeapon};
        use crate::traffic::BeamSource;

        if !self.events.iter().any(|event| {
            matches!(
                event.kind,
                Kind::MountedContact(FlightView::Front, OrdinaryWeapon::FrontPulseLaser, _)
            )
        }) {
            return Ok(());
        }
        let beams: BTreeMap<_, _> = traffic
            .beam_receipts()
            .iter()
            .filter_map(|beam| {
                let BeamSource::Player { emission, .. } = beam.source else {
                    return None;
                };
                (beam.weapon == OrdinaryWeapon::FrontNavalLaser)
                    .then_some((emission, (beam.mounted_pose, beam.origin, beam.direction)))
            })
            .collect();
        let interceptions: BTreeMap<_, _> = missiles
            .laser_interceptions()
            .map(|(emission, shot, pose)| (emission, (pose, shot.origin, shot.direction)))
            .collect();
        if beams.is_empty() && interceptions.is_empty() {
            return Ok(());
        }
        let mut missile_spends: Vec<_> = missiles.resource_emissions().collect();
        missile_spends.sort_unstable_by_key(|&(emission, _)| emission);
        let mut spends = missile_spends.into_iter().peekable();
        let mut emission = 1;
        for event in Arc::make_mut(&mut self.events) {
            if event.kind.is_berth() || event.kind == Kind::EcmLocalFlight {
                continue;
            }
            emission = merge_missile_emissions(&mut spends, emission, event.clock)?;
            if let Kind::MountedContact(FlightView::Front, OrdinaryWeapon::FrontPulseLaser, bits) =
                event.kind
                && let Some(&(Some(pose), origin, direction)) = beams
                    .get(&emission)
                    .or_else(|| interceptions.get(&emission))
                && pose == bits
            {
                let [x, y, z, qx, qy, qz, qw] = bits.map(f32::from_bits);
                if super::flight_pose([x, y, z], [qx, qy, qz, qw]).is_some_and(|body| {
                    let ray = FlightView::Right.laser_ray(body);
                    (ray.position, ray.orientation.z) == (origin, direction)
                }) {
                    event.kind = Kind::MountedContact(
                        FlightView::Right,
                        OrdinaryWeapon::FrontNavalLaser,
                        bits,
                    );
                }
            }
            emission += 1;
        }
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn write_legacy_right_naval_tag_for_test(&mut self) {
        use super::{FlightView, OrdinaryWeapon};
        let event = Arc::make_mut(&mut self.events)
            .iter_mut()
            .find(|event| {
                matches!(
                    event.kind,
                    Kind::MountedContact(FlightView::Right, OrdinaryWeapon::FrontNavalLaser, _)
                )
            })
            .unwrap_or_else(|| panic!("missing actual right Naval contact"));
        let Kind::MountedContact(_, _, pose) = event.kind else {
            unreachable!()
        };
        event.kind = Kind::MountedContact(FlightView::Front, OrdinaryWeapon::FrontPulseLaser, pose);
    }
    fn sealed_spends(
        &self,
        world: &World,
        dock_sequence: u64,
        end: u64,
    ) -> Result<Vec<ResourceEvent>, SaveError> {
        let mut missile_spends: Vec<_> = world.missiles.resource_emissions().collect();
        missile_spends.sort_unstable_by_key(|&(emission, _)| emission);
        let mut missiles = missile_spends.into_iter().peekable();
        let mut next_emission = 1;
        let mut prior = 0;
        let mut previous_launch = false;
        let mut volley = None;
        let mut mining_count = 0_usize;
        let mut berths = 1_u64;
        let mut events = Vec::with_capacity(self.events.len() + 128);
        let mut lasers = Vec::new();
        for (index, event) in self.events.iter().enumerate() {
            let followup = matches!(event.kind, Kind::AlienDirected(_, _, true));
            if let Kind::AlienDirected(facing, pose, continued) = event.kind {
                let count = match (continued, volley) {
                    (false, _) => 1,
                    (true, Some((at, opening_facing, opening_pose, count)))
                        if (at, opening_facing, opening_pose) == (event.clock, facing, pose)
                            && count < crate::medusa_tuning::ALIEN_TARGET_LIMIT =>
                    {
                        count + 1
                    }
                    _ => return Err(INVALID),
                };
                volley = Some((event.clock, facing, pose, count));
            } else {
                volley = None;
            }
            if event.clock < prior
                || event.clock == 0
                || event.clock > end
                || (event.clock == prior
                    && !followup
                    && (!previous_launch
                        || event.kind.is_berth()
                        || event.kind == Kind::EcmLocalFlight))
            {
                return Err(INVALID);
            }
            prior = event.clock;
            previous_launch = event.kind == Kind::EcmLocalFlight;
            if previous_launch {
                continue;
            }
            if event.kind.is_berth() {
                berths += 1;
                events.push((event.clock, 0, 0, Effect::Berth));
                continue;
            }
            let emission = merge_missile_emissions(&mut missiles, next_emission, event.clock)?;
            if followup && emission != next_emission {
                return Err(INVALID);
            }
            next_emission = emission;
            let effect = match event.kind {
                Kind::Mining(body) => {
                    let hit = world.mining.strokes().get(mining_count).ok_or(INVALID)?;
                    if hit.physical_tick != event.clock
                        || hit.contact.asteroid.ordinal() != body
                        || hit.emission != next_emission
                    {
                        return Err(INVALID);
                    }
                    mining_count += 1;
                    Effect::Mining
                }
                kind => {
                    let (facing, weapon) = match kind {
                        Kind::Pulse => (
                            super::FlightView::Front,
                            super::OrdinaryWeapon::FrontPulseLaser,
                        ),
                        Kind::Laser(weapon) => (super::FlightView::Front, weapon),
                        Kind::FacingLaser(facing, weapon)
                        | Kind::MountedContact(facing, weapon, _)
                        | Kind::UtilityStrike(facing, weapon) => (facing, weapon),
                        Kind::AlienDirected(facing, _, _) => {
                            (facing, super::OrdinaryWeapon::AlienLaser)
                        }
                        _ => return Err(INVALID),
                    };
                    let fitted = world
                        .modular
                        .laser_at_physical(world, facing, event.clock, next_emission)
                        .ok_or(INVALID)?;
                    if super::OrdinaryWeapon::from_module(fitted.kind) != Some(weapon) {
                        return Err(INVALID);
                    }
                    let alien_salvo = if matches!(kind, Kind::AlienDirected(..)) {
                        if !world.modular.alien_targeting_at_clock(
                            world,
                            event.clock,
                            next_emission,
                        ) {
                            return Err(INVALID);
                        }
                        let (_, _, _, count) = volley.ok_or(INVALID)?;
                        Some(
                            next_emission
                                .checked_sub((count - 1) as u64)
                                .ok_or(INVALID)?,
                        )
                    } else {
                        None
                    };
                    let mounted_pose = match kind {
                        Kind::MountedContact(_, _, bits) | Kind::AlienDirected(_, bits, _) => {
                            Some(bits)
                        }
                        _ => None,
                    };
                    lasers.push(LaserSpend {
                        utility: matches!(kind, Kind::UtilityStrike(..)),
                        alien_salvo,
                        mounted_pose,
                        legacy_contact: index < self.legacy_contact_events,
                        facing,
                        emission: next_emission,
                        clock: event.clock,
                        weapon,
                        item: fitted.id,
                    });
                    if followup {
                        Effect::AlienFollowup
                    } else {
                        Effect::Laser(weapon)
                    }
                }
            };
            next_emission += 1;
            events.push((event.clock, 3, 0, effect));
        }
        for (emission, _) in missiles {
            if emission != next_emission {
                return Err(INVALID);
            }
            next_emission += 1;
        }
        if mining_count != world.mining.strokes().len()
            || berths != dock_sequence
            || next_emission - 1 != world.combat.emissions
        {
            return Err(INVALID);
        }
        validate_laser_receipts(world, end, &lasers)?;
        Ok(events)
    }
    /// Cross-check field command boundaries against the independent ordinary
    /// emission sequence. The electrical replay remains independently testable.
    pub(super) fn validate_ecm_emissions(&self, world: &World) -> Result<(), SaveError> {
        let mut spends: Vec<_> = world.missiles.resource_emissions().collect();
        for &(emission, clock) in &spends {
            world.ecm.validate_emission(clock, emission)?;
        }
        spends.sort_unstable_by_key(|&(emission, _)| emission);
        let mut missiles = spends.into_iter().peekable();
        let mut next = 1;
        for event in self
            .events
            .iter()
            .filter(|event| !event.kind.is_berth() && event.kind != Kind::EcmLocalFlight)
        {
            next = merge_missile_emissions(&mut missiles, next, event.clock)?;
            world.ecm.validate_emission(event.clock, next)?;
            next += 1;
        }
        Ok(())
    }
    pub(super) fn emp_berths(&self) -> Vec<u64> {
        self.events
            .iter()
            .filter(|event| event.kind.is_berth())
            .map(|event| event.clock)
            .collect()
    }
    pub(super) fn emp_ready_at(&self, world: &World, clock: u64) -> Result<bool, SaveError> {
        let dock = world.navigation.ok_or(INVALID)?.dock_sequence();
        let mut events = self.resource_events(world, dock)?;
        events.retain(|&(at, _, _, _)| at <= clock);
        Ok(replay(&events, clock)?
            .pulse
            .prepare_emp_discharge()
            .is_ok())
    }
    /// EMP transfer/release happens inside the accepted physical step, before solar heat.
    pub(super) fn alive_before_emp_step(&self, world: &World) -> Result<bool, SaveError> {
        let dock = world.navigation.ok_or(INVALID)?.dock_sequence();
        let end = world.combat.physical_tick();
        let mut events = self.resource_events(world, dock)?;
        events.retain(|&(clock, phase, _, _)| clock < end || phase < 3);
        Ok(replay(&events, end)?.pulse.alive())
    }
    fn resource_events(
        &self,
        world: &World,
        dock_sequence: u64,
    ) -> Result<Vec<ResourceEvent>, SaveError> {
        let end = world.combat.physical_tick();
        let mut events = self.sealed_spends(world, dock_sequence, end)?;
        for hit in world.missiles.player_resource_hits() {
            let OrdinaryTarget::Player { front } = hit.target else {
                return Err(INVALID);
            };
            events.push((
                hit.physical_tick,
                1,
                hit.incident,
                Effect::Hit {
                    front,
                    damage: 16000,
                },
            ));
        }
        let identity = world.combat_identity().ok_or(INVALID)?;
        for (index, hit) in world.traffic.player_hits().iter().enumerate() {
            if hit.visit > identity.visit || hit.physical_tick > end {
                return Err(INVALID);
            }
            events.push((
                hit.physical_tick,
                2,
                index as u64,
                Effect::Hit {
                    front: hit.front,
                    damage: 1500,
                },
            ));
        }
        for (sequence, (clock, change)) in world
            .modular
            .resource_fit_changes(world)?
            .into_iter()
            .enumerate()
        {
            if clock > end {
                return Err(INVALID);
            }
            let effect = match change {
                super::modular::ResourceFitChange::Energy(rate) => Effect::Recharge(rate),
                super::modular::ResourceFitChange::Shield(grade) => Effect::ShieldFit(grade),
            };
            events.push((clock, 0, sequence as u64 + 1, effect));
        }
        for (sequence, (clock, contact)) in world.emp.resource_effects().into_iter().enumerate() {
            if clock > end {
                return Err(INVALID);
            }
            events.push((clock, 3, sequence as u64, Effect::Emp { contact }));
        }
        for activation in world.ecm.activations() {
            // Manual activation belongs after the completed step. There is no
            // supported incoming NPC projectile producer or automatic receipt yet.
            events.push((activation.physical_tick, 5, u64::MAX, Effect::Ecm));
        }
        if let Some(clock) = world.solar.fatal_clock() {
            if clock != end
                || events.iter().any(|&(at, _, _, effect)| {
                    at == clock
                        && matches!(
                            effect,
                            Effect::Laser(_) | Effect::AlienFollowup | Effect::Mining
                        )
                })
            {
                return Err(INVALID);
            }
            events.push((clock, 4, 0, Effect::SolarFatal));
        }
        if let Some((dock, _, _)) = world.xyzzy_medusa_issue() {
            let clock = self.berth_clock(dock.sequence()).ok_or(INVALID)?;
            events.push((clock, 0, u64::MAX, Effect::MedusaIssue));
        }
        events.sort_by_key(|&(clock, phase, sequence, _)| (clock, phase, sequence));
        Ok(events)
    }
    /// Check the current pools on restore.
    pub(super) fn validate_resources(
        &self,
        world: &World,
        dock_sequence: u64,
    ) -> Result<(), SaveError> {
        if !self.enabled {
            return if self.events.is_empty()
                && world.traffic.player_hits().is_empty()
                && world.mining.strokes().is_empty()
                && world.emp.resource_effects().is_empty()
                && world.ecm.is_empty()
                && world.solar.fatal_clock().is_none()
            {
                Ok(())
            } else {
                Err(INVALID)
            };
        }
        let end = world.combat.physical_tick();
        if world.state.mode == FlightMode::Docked && self.berth_clock(dock_sequence) != Some(end) {
            return Err(INVALID);
        }
        let events = self.resource_events(world, dock_sequence)?;
        let pools = replay(&events, end)?;
        if pools.pulse != world.pulse || pools.shields != world.combat.shields() {
            return Err(INVALID);
        }
        Ok(())
    }
    /// Negative save fixtures can balance the shared pools independently before
    /// testing another owner. This does not grant a production command.
    #[cfg(test)]
    pub(super) fn replayed_pulse_for_test(world: &World) -> Result<PulseResources, SaveError> {
        let end = world.combat.physical_tick();
        let dock = world.navigation.ok_or(INVALID)?.dock_sequence();
        let events = world.damage.resource_events(world, dock)?;
        Ok(replay(&events, end)?.pulse)
    }
}
fn merge_missile_emissions(
    missiles: &mut std::iter::Peekable<impl Iterator<Item = (u64, u64)>>,
    mut next_emission: u64,
    event_clock: u64,
) -> Result<u64, SaveError> {
    while let Some(&(emission, clock)) = missiles.peek() {
        if emission < next_emission {
            return Err(INVALID);
        }
        if emission != next_emission {
            if clock < event_clock {
                return Err(INVALID);
            }
            break;
        }
        if clock > event_clock {
            return Err(INVALID);
        }
        let _ = missiles.next();
        next_emission += 1;
    }
    Ok(next_emission)
}

fn validate_laser_receipts(
    world: &World,
    end: u64,
    lasers: &[LaserSpend],
) -> Result<(), SaveError> {
    let replay = LaserReceipts { world, end, lasers };
    validate_exclusive_laser_targets(
        replay.ordinary_hits(),
        replay.player_beams().map(|(_, _, emission)| emission),
    )?;
    let mission = replay.mission_emissions()?;
    let recovery = replay.recovery_emissions(&mission)?;
    let mut mounted = BTreeSet::new();
    replay.missile_contacts(&mut mounted)?;
    replay.mining_contacts(&mission, &recovery, &mut mounted)?;
    replay.scripted_contacts(&mission, &recovery)?;
    replay.ordinary_contacts()?;
    replay.traffic_contacts(&mut mounted)
}

struct LaserReceipts<'a> {
    world: &'a World,
    end: u64,
    lasers: &'a [LaserSpend],
}

impl LaserReceipts<'_> {
    fn spend(&self, emission: u64) -> Result<&LaserSpend, SaveError> {
        self.lasers
            .binary_search_by_key(&emission, |shot| shot.emission)
            .ok()
            .and_then(|index| self.lasers.get(index))
            .ok_or(INVALID)
    }

    fn ordinary_hits(&self) -> impl Iterator<Item = super::OrdinaryImpact> + '_ {
        self.world.combat.last_impact().into_iter().chain(
            self.world
                .practice
                .iter()
                .chain(self.world.practice_history.iter())
                .filter_map(|practice| practice.ordinary_hit),
        )
    }

    fn player_beams(&self) -> impl Iterator<Item = (&crate::traffic::TrafficBeam, u64, u64)> + '_ {
        self.world
            .traffic
            .beam_receipts()
            .iter()
            .filter_map(|beam| {
                if let crate::traffic::BeamSource::Player { item, emission, .. } = beam.source {
                    Some((beam, item, emission))
                } else {
                    None
                }
            })
    }

    fn ordinary_contact(&self, emission: u64) -> bool {
        self.ordinary_hits().any(|hit| hit.emission == emission)
            || self.player_beams().any(|(_, _, other)| other == emission)
    }

    fn combat_contact(&self, emission: u64) -> bool {
        self.ordinary_contact(emission)
            || self
                .world
                .missiles
                .laser_interceptions()
                .any(|(other, _, _)| other == emission)
    }

    fn mission_emissions(&self) -> Result<BTreeSet<u64>, SaveError> {
        let mut mission_emissions = BTreeSet::new();
        for hit in self.world.glass_hits.iter() {
            if self.spend(hit.emission)?.clock != hit.physical() {
                return Err(INVALID);
            }
        }
        let practice_hits = self
            .world
            .practice
            .iter()
            .chain(&self.world.practice_history)
            .flat_map(|p| p.integral_hits())
            .map(|(tick, facing, emission)| (tick, facing, emission, None));
        let mission_hits = self
            .world
            .outlook_laser_receipts()
            .chain(self.world.survey_laser_receipts())
            .chain(self.world.rescue_laser_receipts())
            .chain(self.world.induction_laser_receipts())
            .chain(self.world.glass_case.laser_receipts())
            .chain(
                self.world
                    .glass_hits
                    .iter()
                    .map(|h| (h.tick(), h.facing, h.emission, h.weapon)),
            )
            .map(|(tick, facing, emission, weapon)| (tick, facing, emission, Some(weapon)));
        for (tick, facing, emission, expected_weapon) in practice_hits.chain(mission_hits) {
            let shot = self.spend(emission)?;
            if self.world.laser_fit_at_tick(facing, tick, emission)
                != Some((shot.item, shot.weapon))
                || expected_weapon.is_some_and(|weapon| weapon != shot.weapon)
                || shot.clock > tick
                || self.end.checked_sub(shot.clock).ok_or(INVALID)?
                    > self.world.state.tick.checked_sub(tick).ok_or(INVALID)?
                || !mission_emissions.insert(emission)
                || self.combat_contact(emission)
            {
                return Err(INVALID);
            }
        }
        Ok(mission_emissions)
    }

    fn recovery_emissions(
        &self,
        mission_emissions: &BTreeSet<u64>,
    ) -> Result<BTreeSet<u64>, SaveError> {
        let mut recovery_emissions = BTreeSet::new();
        for (emission, clock, facing, weapon, item) in self
            .world
            .pell
            .iter()
            .flat_map(super::identified_salvage::State::laser_contacts)
            .chain(
                self.world
                    .isolation
                    .iter()
                    .flat_map(super::isolation::State::laser_contacts),
            )
        {
            let shot = self.spend(emission)?;
            if !recovery_emissions.insert(emission)
                || (shot.clock, shot.facing, shot.weapon, shot.item)
                    != (clock, facing, weapon, item)
                || mission_emissions.contains(&emission)
                || self.combat_contact(emission)
            {
                return Err(INVALID);
            }
        }
        Ok(recovery_emissions)
    }

    fn missile_contacts(&self, mounted_contacts: &mut BTreeSet<u64>) -> Result<(), SaveError> {
        for (emission, receipt, pose) in self.world.missiles.laser_interceptions() {
            let shot = self.spend(emission)?;
            if shot.item != receipt.fitted_item_id
                || shot.alien_salvo.is_some()
                || !checked_mounted_ray(shot, pose, receipt.origin, receipt.direction)
                || shot.clock > receipt.tick
                || self.end.checked_sub(shot.clock).ok_or(INVALID)?
                    > self
                        .world
                        .state
                        .tick
                        .checked_sub(receipt.tick)
                        .ok_or(INVALID)?
            {
                return Err(INVALID);
            }
            if let Some(pose) = shot.mounted_pose
                && (self.world.missiles.laser_interception_clock(emission) != Some(shot.clock)
                    || (receipt.tick == self.world.state.tick
                        && pose != mounted_pose(self.world.state))
                    || !mounted_contacts.insert(emission))
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn mining_contacts(
        &self,
        mission_emissions: &BTreeSet<u64>,
        recovery_emissions: &BTreeSet<u64>,
        mounted_contacts: &mut BTreeSet<u64>,
    ) -> Result<(), SaveError> {
        for hit in self.world.mining.ore_strikes() {
            let shot = self.spend(hit.emission)?;
            let ray = hit.ray().ok_or(INVALID)?;
            if (shot.clock, shot.facing, shot.weapon, shot.item)
                != (hit.clock, hit.facing, hit.weapon, hit.item)
                || !checked_mounted_ray(shot, Some(hit.pose), ray.position, ray.orientation.z)
                || mission_emissions.contains(&hit.emission)
                || recovery_emissions.contains(&hit.emission)
                || self.ordinary_contact(hit.emission)
                || !mounted_contacts.insert(hit.emission)
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }

    fn scripted_contacts(
        &self,
        mission_emissions: &BTreeSet<u64>,
        recovery_emissions: &BTreeSet<u64>,
    ) -> Result<(), SaveError> {
        if self.lasers.iter().filter(|shot| shot.utility).count()
            != self.world.utility_condition.strikes().len()
                + self.world.record_recovery.strikes().len()
        {
            return Err(INVALID);
        }
        let mut used_emissions = BTreeSet::new();
        let mut scripted_facing = |emission, clock, weapon| {
            let shot = self.spend(emission)?;
            if !used_emissions.insert(emission)
                || !shot.utility
                || (shot.clock, shot.weapon) != (clock, weapon)
                || mission_emissions.contains(&emission)
                || recovery_emissions.contains(&emission)
                || self.combat_contact(emission)
            {
                return Err(INVALID);
            }
            Ok(shot.facing)
        };
        for strike in self.world.utility_condition.strikes() {
            strike.validate_ray(
                self.world,
                scripted_facing(strike.emission, strike.clock, strike.weapon)?,
            )?;
        }
        for strike in self.world.record_recovery.strikes() {
            strike.validate_ray(
                self.world,
                scripted_facing(strike.emission, strike.clock, strike.weapon)?,
            )?;
        }
        Ok(())
    }

    fn ordinary_contacts(&self) -> Result<(), SaveError> {
        for hit in self.ordinary_hits() {
            if hit.weapon.is_laser() {
                let shot = self.spend(hit.emission)?;
                if shot.alien_salvo.is_some()
                    || (shot.clock, shot.weapon, shot.item)
                        != (hit.physical_tick, hit.weapon, hit.item)
                {
                    return Err(INVALID);
                }
            }
        }
        Ok(())
    }

    fn traffic_contacts(&self, mounted_contacts: &mut BTreeSet<u64>) -> Result<(), SaveError> {
        let mut salvos = BTreeMap::new();
        for (beam, item, emission) in self.player_beams() {
            let shot = self.spend(emission)?;
            let elapsed = self
                .world
                .state
                .tick
                .checked_sub(beam.world_tick)
                .ok_or(INVALID)?;
            let since_shot = self.end.checked_sub(shot.clock).ok_or(INVALID)?;
            if let Some(salvo) = shot.alien_salvo {
                let (tick, targets) = salvos
                    .entry(salvo)
                    .or_insert_with(|| (beam.world_tick, Vec::new()));
                self.world
                    .traffic
                    .validate_directed_fire_target(beam, emission)?;
                if *tick != beam.world_tick || targets.contains(&beam.victim) {
                    return Err(INVALID);
                }
                targets.push(beam.victim);
            }
            if (shot.weapon, shot.item) != (beam.weapon, item)
                || !checked_mounted_ray(shot, beam.mounted_pose, beam.origin, beam.direction)
                || shot.clock > beam.world_tick
                || since_shot > elapsed
            {
                return Err(INVALID);
            }
            if shot.mounted_pose.is_some() && !mounted_contacts.insert(emission) {
                return Err(INVALID);
            }
        }
        if salvos
            .values()
            .map(|(_, targets)| targets.len())
            .sum::<usize>()
            != self
                .lasers
                .iter()
                .filter(|shot| shot.alien_salvo.is_some())
                .count()
            || mounted_contacts.len()
                != self
                    .lasers
                    .iter()
                    .filter(|shot| shot.mounted_pose.is_some())
                    .count()
        {
            return Err(INVALID);
        }
        Ok(())
    }
}

fn checked_mounted_ray(
    spend: &LaserSpend,
    receipt_pose: Option<[u32; 7]>,
    origin: crate::docking::Vec3,
    direction: crate::docking::Vec3,
) -> bool {
    match (spend.mounted_pose, receipt_pose) {
        (Some(spend_pose), Some(receipt_pose)) if spend_pose == receipt_pose => {
            let [x, y, z, qx, qy, qz, qw] = spend_pose.map(f32::from_bits);
            super::flight_pose([x, y, z], [qx, qy, qz, qw]).is_some_and(|body| {
                let ray = spend.facing.laser_ray(body);
                ray.position == origin
                    && if spend.alien_salvo.is_some() {
                        super::alien_weapons::within_sight(ray.orientation.z, direction)
                    } else {
                        ray.orientation.z == direction
                    }
            })
        }
        (None, None) => spend.legacy_contact,
        _ => false,
    }
}

// The active combat slot and a practice record may mirror the same station impact.
// A single discharge cannot also produce a player-to-NPC hit.
fn validate_exclusive_laser_targets(
    ordinary: impl IntoIterator<Item = super::OrdinaryImpact>,
    npc_emissions: impl IntoIterator<Item = u64>,
) -> Result<(), SaveError> {
    let mut station = BTreeMap::new();
    for hit in ordinary.into_iter().filter(|hit| hit.weapon.is_laser()) {
        if station
            .insert(hit.emission, hit)
            .is_some_and(|record| record != hit)
        {
            return Err(INVALID);
        }
    }
    if npc_emissions
        .into_iter()
        .any(|emission| station.contains_key(&emission))
    {
        return Err(INVALID);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum Effect {
    MedusaIssue,
    Berth,
    ShieldFit(ShieldGrade),
    Laser(super::OrdinaryWeapon),
    AlienFollowup,
    Recharge(u16),
    Mining,
    Hit { front: bool, damage: u16 },
    Emp { contact: Option<(bool, u16, u16)> },
    Ecm,
    SolarFatal,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Pools {
    pulse: PulseResources,
    shields: ShieldPools,
}
type ResourceEvent = (u64, u8, u64, Effect);
fn replay(events: &[ResourceEvent], end: u64) -> Result<Pools, SaveError> {
    let mut pools = Pools {
        pulse: PulseResources::default(),
        shields: ShieldPools::default(),
    };
    let mut clock = 0;
    let mut recharge = 7;
    let mut capacity = super::weapons::ENERGY_CAPACITY_HUNDREDTHS;
    let mut volley = None;
    for &(at, phase, _, effect) in events {
        advance_with_rate(
            &mut pools,
            clock,
            at.checked_sub(clock).ok_or(INVALID)?,
            recharge,
            capacity,
        )?;
        match effect {
            Effect::Berth => {
                pools.pulse.replay_berth(capacity);
                pools.shields.fill();
            }
            Effect::MedusaIssue => {
                capacity = super::weapons::MEDUSA_ENERGY;
                pools.pulse.replay_berth(capacity);
            }
            Effect::ShieldFit(grade) => pools.shields.refit(grade),
            Effect::Laser(weapon) => {
                pools.pulse = pools
                    .pulse
                    .prepare_laser_discharge(weapon)
                    .map_err(|_| INVALID)?;
            }
            Effect::AlienFollowup => {}
            Effect::Recharge(rate) => recharge = rate,
            Effect::Mining => {
                pools.pulse = pools
                    .pulse
                    .prepare_mining_discharge()
                    .map_err(|_| INVALID)?;
            }
            Effect::Emp { contact } => {
                pools.pulse = pools.pulse.prepare_emp_discharge().map_err(|_| INVALID)?;
                if let Some((front, power, expected)) = contact {
                    let absorbed = pools.shields.absorb(front, power);
                    if absorbed != expected {
                        return Err(INVALID);
                    }
                }
            }
            Effect::Ecm => {
                pools.pulse = pools.pulse.prepare_ecm_discharge().map_err(|_| INVALID)?
            }
            Effect::Hit { front, damage } => {
                // All shooters acquire the live player together, after missile damage.
                if phase == 2 && volley != Some(at) {
                    if !pools.pulse.alive() {
                        return Err(INVALID);
                    }
                    volley = Some(at);
                }
                let absorbed = pools.shields.absorb(front, damage);
                pools.pulse.damage_energy(damage - absorbed);
            }
            Effect::SolarFatal => {
                if !pools.pulse.alive() {
                    return Err(INVALID);
                }
                pools.pulse.damage_energy(u16::MAX);
            }
        }
        clock = at;
    }
    advance_with_rate(
        &mut pools,
        clock,
        end.checked_sub(clock).ok_or(INVALID)?,
        recharge,
        capacity,
    )?;
    Ok(pools)
}
fn advance_with_rate(
    pools: &mut Pools,
    start: u64,
    elapsed: u64,
    recharge: u16,
    capacity: u16,
) -> Result<(), SaveError> {
    if elapsed != 0 && !pools.pulse.alive() {
        return Err(INVALID);
    }
    pools
        .pulse
        .replay_advance_with_rate(start, elapsed, recharge, capacity);
    pools
        .shields
        .advance_for_hull(start, elapsed, capacity == super::weapons::MEDUSA_ENERGY);
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;

#[test]
fn mounted_contact_tags_keep_every_laser_and_facing_distinct() {
    use super::{FlightView, OrdinaryWeapon};

    for facing in [
        FlightView::Front,
        FlightView::Left,
        FlightView::Right,
        FlightView::Rear,
    ] {
        for weapon in [
            OrdinaryWeapon::FrontPulseLaser,
            OrdinaryWeapon::FrontMiningLaser,
            OrdinaryWeapon::FrontBeamLaser,
            OrdinaryWeapon::FrontMilitaryLaser,
            OrdinaryWeapon::FrontNavalLaser,
        ] {
            let expected = State::fresh()
                .append(1, Kind::MountedContact(facing, weapon, [0; 7]))
                .unwrap_or_else(|()| panic!("one mounted contact fits"));
            let mut writer = Writer::new();
            expected.encode(&mut writer);
            let mut reader = Reader::new(&writer.bytes);
            assert_eq!(
                State::decode(&mut reader, crate::save::SAVE_VERSION),
                Ok(expected)
            );
            assert!(reader.finished());
        }
    }
}

#[test]
fn directed_fire_requires_a_traffic_receipt_even_when_the_mounted_contact_is_counted() {
    let world = World::new_commander(14408).unwrap_or_else(|error| panic!("{error:?}"));
    let mut shot = LaserSpend {
        utility: false,
        alien_salvo: None,
        mounted_pose: Some([0; 7]),
        legacy_contact: false,
        facing: super::FlightView::Front,
        emission: 1,
        clock: 1,
        weapon: super::OrdinaryWeapon::AlienLaser,
        item: 2,
    };
    let mut mounted = BTreeSet::from([shot.emission]);
    for (salvo, expected) in [(None, Ok(())), (Some(1), Err(INVALID))] {
        shot.alien_salvo = salvo;
        let replay = LaserReceipts {
            world: &world,
            end: 1,
            lasers: std::slice::from_ref(&shot),
        };
        assert_eq!(replay.traffic_contacts(&mut mounted), expected);
    }
}

#[cfg(test)]
fn advance(pools: &mut Pools, elapsed: u64) {
    assert_eq!(
        advance_with_rate(
            pools,
            0,
            elapsed,
            7,
            super::weapons::ENERGY_CAPACITY_HUNDREDTHS
        ),
        Ok(())
    );
}

#[cfg(test)]
mod rapid_energy_tests;

pub(super) fn mounted_pose(pose: super::Snapshot) -> [u32; 7] {
    let [x, y, z] = pose.position;
    let [qx, qy, qz, qw] = pose.orientation;
    [x, y, z, qx, qy, qz, qw].map(f32::to_bits)
}
