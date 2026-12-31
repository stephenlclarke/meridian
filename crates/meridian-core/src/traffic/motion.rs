use super::{
    Actor, BeamSource, BerthReceipt, MAX_TRAFFIC_ACTORS, NpcPhase, State, StationMarkets, SystemId,
    TickContext, TrafficBeam, TrafficError, Vec3, add, length, pose, scale, segment_distance, sub,
    system_index, unit,
};
impl State {
    /// One local physical tick. Inactive systems and docked/paused player time do not simulate
    /// unobserved intersystem journeys. Completed/dead identities remain, with no respawn.
    #[cfg(test)]
    pub(crate) fn prepare_step(
        &self,
        context: TickContext<'_>,
        markets: &StationMarkets,
    ) -> Result<(Self, StationMarkets), TrafficError> {
        self.prepare_local_step(context, markets, &crate::FleetAccess::starting, false, true)
    }
    pub(crate) fn prepare_local_step(
        &self,
        context: TickContext<'_>,
        markets: &StationMarkets,
        access: &dyn Fn() -> crate::FleetAccess,
        external_offence: bool,
        allow_npc_fire: bool,
    ) -> Result<(Self, StationMarkets), TrafficError> {
        let TickContext {
            system,
            data,
            world_tick,
            protected,
            beam_clear,
            ..
        } = context;
        let mut next = self.clone();
        let mut market = markets.traffic_candidate();
        let Some(i) = system_index(system).filter(|_| self.enabled) else {
            return Ok((next, market));
        };
        if protected
            || (i == 2 && !external_offence && self.clocks[i] == 0 && !self.seed.is_multiple_of(2))
        {
            return Ok((next, market));
        }
        next.clocks[i] = next.clocks[i]
            .checked_add(1)
            .ok_or(TrafficError::SequenceExhausted)?;
        let response = next.dispatch(&context, i, access, external_offence)?;
        next.birth(&context, &mut market, access)?;
        let opening = *next.actors;
        for index in 0..MAX_TRAFFIC_ACTORS {
            let Some(actor) = opening[index].filter(|a| a.id.system == system && a.airborne())
            else {
                continue;
            };
            let actor = move_actor(
                actor,
                &opening,
                &context,
                &next.shots,
                next.clocks[i],
                if actor.id.police() {
                    response.player
                } else {
                    next.missile_hits.iter().any(|h| h.victim == actor.id)
                },
                response.pirate,
            )?;
            next.actors[index] = Some(actor);
        }
        resolve_peer_paths(&opening, &mut next.actors, system, data);
        for actor in
            next.actors.iter_mut().flatten().filter(|a| {
                a.id.system == system && a.phase == NpcPhase::Inbound && a.berth.is_some()
            })
        {
            State::finish_trade(actor, &mut market, world_tick)?;
        }
        if allow_npc_fire {
            next.fire_npc_beams(
                system,
                data,
                context.player_after,
                world_tick,
                beam_clear,
                (context.player_target, response),
            )?;
        }
        Ok((next, market))
    }
}
fn move_actor(
    mut actor: Actor,
    opening: &[Option<Actor>; MAX_TRAFFIC_ACTORS],
    context: &TickContext<'_>,
    shots: &[TrafficBeam],
    local_tick: u64,
    missile_aggression: bool,
    pirate_offence: bool,
) -> Result<Actor, TrafficError> {
    let opening_actor = actor;
    let TickContext {
        system,
        data,
        player_before,
        player_after,
        celestial_clear,
        ..
    } = *context;
    actor.resources.advance()?;
    actor.resource_clock = local_tick;
    if !actor.resources.emp_disabled()
        && actor.id.slot() == 1
        && (threat_position(
            actor,
            opening,
            player_after.position,
            shots,
            missile_aggression,
        )
        .is_some()
            || (actor.phase == NpcPhase::FinalAlign
                && length(sub(actor.position, Vec3::new(0.0, 0.0, 3500.0))) > 1.0))
    {
        actor.phase = NpcPhase::Approach;
    }
    let player_goal = context.player_target.and_then(|target| {
        State::player_goal_in(
            actor,
            opening,
            player_after.position,
            target,
            shots,
            missile_aggression,
        )
    });
    let mut destinations = *opening;
    if actor.id.police() && !pirate_offence {
        for peer in &mut destinations {
            if peer.is_some_and(|a| a.id.slot() == 2) {
                *peer = None;
            }
        }
    }
    let (goal, mut speed) = movement_goal(
        actor,
        &destinations,
        opening,
        context,
        shots,
        missile_aggression,
        player_goal,
    )?;
    let delta = sub(goal, actor.position);
    let desired = delta.x.atan2(delta.z);
    let error = wrapped_yaw(desired - actor.yaw);
    if error.abs() > 0.25 {
        speed = speed.min(8.0);
    }
    if !actor.resources.emp_disabled() && actor.id.slot() == 1 && actor.phase != NpcPhase::Inbound {
        speed = speed.min(length(delta) * 0.65 / (18.0 * 4.0));
    }
    let turn = if actor.resources.emp_disabled() {
        0.0
    } else {
        error.clamp(-0.65 / 60.0, 0.65 / 60.0)
    };
    let yaw = actor.yaw + turn;
    let yaw = wrapped_yaw(yaw);
    let rate = 9.1 / 60.0;
    let velocity = if actor.resources.emp_disabled() {
        actor.speed
    } else {
        (actor.speed + (speed - actor.speed).clamp(-rate, rate)).clamp(0.0, 34.3)
    };
    let after = pose(
        add(
            actor.position,
            scale(
                pose(actor.position, yaw).orientation.z,
                velocity * 18.0 / 60.0,
            ),
        ),
        yaw,
    );
    let before = actor.pose();
    let npc = actor.id.geometry(data).ok_or(TrafficError::InvalidState)?;
    let radius = npc.player_clearance_radius();
    let peers_clear = opening
        .iter()
        .flatten()
        .filter(|b| b.id != actor.id && b.id.system == system && b.solid())
        .all(|b| {
            segment_distance(before.position, after.position, b.position)
                > radius + b.id.radius(data) + 1.0
        });
    let relative_clear = segment_distance(
        sub(before.position, player_before.position),
        sub(after.position, player_after.position),
        Vec3::new(0.0, 0.0, 0.0),
    ) > radius + data.player_clearance_radius() + 1.0;
    let entry = actor.id.slot() == 1
        && actor.phase == NpcPhase::Inbound
        && npc.crosses_aperture(before, after);
    let station_clear = if entry {
        npc.entry_clear(before, after, velocity * 18.0, 0.0, turn.abs())
    } else {
        npc.motion_clear(before, after, turn.abs())
    };
    let arrival_clear = segment_distance(
        before.position,
        after.position,
        Vec3::new(0.0, 0.0, 16000.0),
    ) > radius * 2.0 + 64.0;
    if peers_clear
        && relative_clear
        && arrival_clear
        && ((actor.id.police()
            && missile_aggression
            && player_after.position.z >= player_before.position.z)
            || super::admission::lane_clear(before.position, after.position, context))
        && station_clear
        && celestial_clear(before.position, after.position, radius)
    {
        actor.position = after.position;
        actor.yaw = yaw;
        actor.speed = velocity;
        if entry {
            actor.berth = Some(BerthReceipt {
                before: before.position,
                yaw: opening_actor.yaw,
                speed: velocity,
                angular: turn.abs(),
            });
        }
    } else {
        // A patrol held at the lane boundary can still turn in place.
        if actor.id.police() && npc.motion_clear(before, pose(before.position, yaw), turn.abs()) {
            actor.yaw = yaw;
        }
        actor.speed = 0.0;
    }
    if !actor.resources.emp_disabled() {
        let depth = data.depth(actor.pose());
        advance_route(&mut actor, depth);
    }
    Ok(actor)
}
// Use the radial velocity to distinguish the outward leg from the next
// approach. Position and heading already survive Continue.
fn strafe(actor: Actor, centre: Vec3, aim: Vec3, lead: bool, wreck: bool) -> (Vec3, f64) {
    let to_ship = sub(centre, actor.position);
    let distance = to_ship.x.hypot(to_ship.z);
    let bearing = to_ship.x.atan2(to_ship.z);
    let forward = actor.pose().orientation.z;
    let wing = if lead { 1.0 } else { -1.0 };
    let (break_range, turnaround) = match (wreck, lead) {
        (true, true) => (1750.0, 2220.0),
        (true, false) => (1960.0, 2500.0),
        (false, true) => (320.0, 650.0),
        (false, false) => (385.0, 760.0),
    };
    if distance < break_range {
        // Bank past the hull, crossing the beam on opposite sides.
        let escape = pose(actor.position, bearing + wing * 2.1).orientation.z;
        return (add(actor.position, scale(escape, 500.0)), 8.0);
    }
    if distance < turnaround && forward.dot(to_ship) < 0.0 {
        return (add(actor.position, scale(forward, 500.0)), 10.0);
    }
    // Align the actual forward laser with a visible point on the hull.
    (aim, ((distance - break_range) / 65.0).clamp(11.0, 34.3))
}

fn movement_goal(
    actor: Actor,
    destinations: &[Option<Actor>; MAX_TRAFFIC_ACTORS],
    opening: &[Option<Actor>; MAX_TRAFFIC_ACTORS],
    context: &TickContext<'_>,
    shots: &[TrafficBeam],
    missile_aggression: bool,
    player_goal: Option<Vec3>,
) -> Result<(Vec3, f64), TrafficError> {
    let TickContext {
        data, player_after, ..
    } = *context;
    if actor.id.police() && actor.phase == NpcPhase::Departing && !actor.resources.emp_disabled() {
        let mut exit = data.port().center();
        exit.z += super::security::BAY_CLEAR;
        return Ok((exit, 16.0));
    }
    let (mut goal, mut speed) = if actor.resources.emp_disabled() {
        (
            add(actor.position, scale(actor.pose().orientation.z, 100000.0)),
            actor.speed,
        )
    } else {
        player_goal.map_or_else(
            || {
                intent(
                    actor,
                    destinations,
                    player_after.position,
                    shots,
                    missile_aggression,
                )
            },
            |goal| {
                (
                    goal,
                    if length(sub(goal, actor.position)) < 800.0 {
                        0.0
                    } else {
                        34.3
                    },
                )
            },
        )
    };
    let yielding = if actor.resources.emp_disabled()
        || (actor.id.police()
            && missile_aggression
            && player_after.position.z >= context.player_before.position.z)
    {
        None
    } else {
        super::admission::yield_goal(actor, goal, context)
    };
    if let Some(detour) = yielding {
        goal = detour;
        if actor.id.police() {
            speed = 24.0;
        }
        speed = speed.min(length(sub(goal, actor.position)) * 0.65 / (18.0 * 4.0));
    } else if !actor.resources.emp_disabled()
        && (actor.id.slot() == 2 || actor.id.police())
        && actor.resources.energy >= 9500
    {
        let target_pose = if player_goal.is_some() {
            Some((player_after, data))
        } else {
            target(actor, destinations)
                .and_then(|actor| Some((actor.pose(), actor.id.geometry(data)?)))
        };
        if let Some((target_pose, hull)) = target_pose
            && let Some(point) = hull
                .player_planar_aimpoint(target_pose, actor.position)
                .map_err(|_| TrafficError::InvalidState)?
        {
            goal = point;
        }
    }
    if actor.id.police()
        && !actor.resources.emp_disabled()
        && yielding.is_none()
        && actor.resources.energy >= super::PIRATE_RETREAT_ENERGY
        && (player_goal.is_some() || target(actor, destinations).is_some())
    {
        // Break off the axis only after clearing the port. Separate the two
        // attack lines so neither fighter sits behind the other or the trader.
        let depth = data.depth(actor.pose());
        let lead = actor.id.slot() == 3;
        let range = length(sub(goal, actor.position));
        if actor.resource_clock.saturating_sub(actor.birth_clock) < 240
            && (super::security::BAY_CLEAR..340.0).contains(&depth)
            && range > 600.0
            && goal.z > actor.position.z
        {
            goal.x = if lead { -320.0 } else { 320.0 };
            goal.z = data.port().center().z + 480.0;
            speed = 16.0;
        } else {
            if let Some(centre) = player_goal {
                // Allow room for the turn (at eight units the radius is 222 m).
                // A return pass must not fly back into the station's hull.
                if length(actor.position) < 540.0
                    && actor.position.dot(actor.pose().orientation.z) < 0.0
                {
                    return Ok((scale(actor.position, 2.0), 8.0));
                }
                // Turn out of a crossing path before the swept collision guard
                // stops both ships nose to nose. Include disabled hulls and wrecks.
                for peer in opening
                    .iter()
                    .flatten()
                    .filter(|p| p.id != actor.id && p.id.system == actor.id.system && p.solid())
                {
                    let away = sub(actor.position, peer.position);
                    let gap = length(away) - actor.id.radius(data) - peer.id.radius(data);
                    if gap < 95.0 {
                        return Ok((add(actor.position, away), 8.0));
                    }
                }
                // Leave a clear salvage area around a recent wreck.
                let wreck = opening.iter().flatten().any(|p| {
                    p.id.system == actor.id.system
                        && p.phase == NpcPhase::Destroyed
                        && length(sub(p.position, centre)) < 1500.0
                });
                return Ok(strafe(actor, centre, goal, lead, wreck));
            }
            // When covering a civilian, stay outside defensive EMP splash.
            let spacing = if lead { 3000.0 } else { 3500.0 };
            // Brake within the remaining gap, easing off over the final 1.5 seconds.
            let gap = (range - spacing).max(0.0);
            speed = (2.0 * 9.1 * gap / 18.0)
                .sqrt()
                .min(gap / (1.5 * 18.0))
                .min(34.3);
        }
    }
    Ok((goal, speed))
}
// A blocked patrol can still bank out. Reverting both headings as well
// as their translations would trap a pair nose to nose indefinitely.
fn blocked_translation(old: Actor, mut new: Actor, data: &super::OriginalStationData) -> Actor {
    new.phase = old.phase;
    new.berth = old.berth;
    new.position = old.position;
    new.speed = 0.0;
    if !old.id.police()
        || !old.id.geometry(data).is_some_and(|hull| {
            hull.motion_clear(old.pose(), new.pose(), wrapped_yaw(new.yaw - old.yaw).abs())
        })
    {
        new.yaw = old.yaw;
    }
    new
}
fn resolve_peer_paths(
    opening: &[Option<Actor>; MAX_TRAFFIC_ACTORS],
    actors: &mut [Option<Actor>; MAX_TRAFFIC_ACTORS],
    system: SystemId,
    data: &super::OriginalStationData,
) {
    // Proposed peer paths may cross even when both endpoints clear the opening bodies.
    for a in 0..MAX_TRAFFIC_ACTORS {
        for b in a + 1..MAX_TRAFFIC_ACTORS {
            if let (Some(oa), Some(ob), Some(na), Some(nb)) =
                (opening[a], opening[b], actors[a], actors[b])
                && oa.id.system == system
                && ob.id.system == system
                && oa.airborne()
                && ob.airborne()
                && na.airborne()
                && nb.airborne()
                && segment_distance(
                    sub(oa.position, ob.position),
                    sub(na.position, nb.position),
                    Vec3::new(0.0, 0.0, 0.0),
                ) <= oa.id.radius(data) + ob.id.radius(data) + 1.0
            {
                actors[a] = Some(blocked_translation(oa, na, data));
                actors[b] = Some(blocked_translation(ob, nb, data));
            }
        }
    }
}
fn intent(
    a: Actor,
    actors: &[Option<Actor>; MAX_TRAFFIC_ACTORS],
    player: Vec3,
    shots: &[TrafficBeam],
    missile_aggression: bool,
) -> (Vec3, f64) {
    if a.id.slot() == 1 {
        if let Some(threat) = threat_position(a, actors, player, shots, missile_aggression) {
            let away = unit(Vec3::new(
                a.position.x - threat.x,
                0.0,
                a.position.z - threat.z,
            ))
            .unwrap_or(Vec3::new(1.0, 0.0, 0.0));
            return (add(a.position, scale(away, 6000.0)), 34.3);
        }
        match a.phase {
            NpcPhase::Departing => (Vec3::new(0.0, 0.0, 3500.0), 24.0),
            NpcPhase::Outbound => (Vec3::new(2400.0, 0.0, 9000.0), 34.3),
            NpcPhase::ReturnAlign => (Vec3::new(0.0, 0.0, 9000.0), 24.0),
            NpcPhase::Approach => (Vec3::new(0.0, 0.0, 3500.0), 24.0),
            NpcPhase::FinalAlign => (add(a.position, Vec3::new(0.0, 0.0, -1000.0)), 0.0),
            NpcPhase::Inbound => (
                Vec3::new(0.0, 0.0, -300.0),
                if a.position.z < 3500.0 { 4.0 } else { 24.0 },
            ),
            _ => (a.position, 0.0),
        }
    } else if a.resources.energy < 9500 {
        let goal = Vec3::new(2400.0, 0.0, 16000.0);
        (
            goal,
            if length(sub(goal, a.position)) < 300.0 {
                0.0
            } else {
                34.3
            },
        )
    } else if let Some(target) = target(a, actors) {
        (
            target.position,
            if length(sub(target.position, a.position)) < 800.0 {
                0.0
            } else {
                34.3
            },
        )
    } else {
        let goal = Vec3::new(2400.0, 0.0, 16000.0);
        (
            goal,
            if length(sub(goal, a.position)) < 300.0 {
                0.0
            } else {
                24.0
            },
        )
    }
}
fn threat_position(
    a: Actor,
    actors: &[Option<Actor>; MAX_TRAFFIC_ACTORS],
    player: Vec3,
    shots: &[TrafficBeam],
    missile_aggression: bool,
) -> Option<Vec3> {
    if let Some(threat) = a.aggressor.and_then(|id| {
        actors.iter().flatten().find(|b| {
            b.id == id
                && b.airborne()
                && !b.resources.emp_disabled()
                && length(sub(b.position, a.position)) <= 6000.0
        })
    }) {
        return Some(threat.position);
    }
    if missile_aggression && length(sub(player, a.position)) <= 6000.0 {
        return Some(player);
    }
    shots
        .iter()
        .rfind(|s| s.victim == a.id)
        .filter(|s| {
            matches!(s.source, BeamSource::Player { .. })
                && length(sub(player, a.position)) <= 6000.0
        })
        .map(|_| player)
}
fn advance_route(a: &mut Actor, depth: f64) {
    if a.id.police() && a.phase == NpcPhase::Departing && depth < super::security::BAY_CLEAR {
        return;
    }
    if a.id.slot() != 1 {
        a.phase = if a.resources.energy < super::PIRATE_RETREAT_ENERGY {
            NpcPhase::Retreating
        } else {
            NpcPhase::Hunting
        };
        return;
    }
    a.phase = match a.phase {
        NpcPhase::Departing if a.position.z >= 3300.0 => NpcPhase::Outbound,
        NpcPhase::Outbound if length(sub(a.position, Vec3::new(2400.0, 0.0, 9000.0))) < 350.0 => {
            NpcPhase::ReturnAlign
        }
        NpcPhase::ReturnAlign if length(sub(a.position, Vec3::new(0.0, 0.0, 9000.0))) < 200.0 => {
            NpcPhase::Approach
        }
        NpcPhase::Approach if length(sub(a.position, Vec3::new(0.0, 0.0, 3500.0))) < 0.5 => {
            NpcPhase::FinalAlign
        }
        NpcPhase::FinalAlign if a.yaw.sin().abs() < 1e-6 && a.yaw.cos() < 0.0 && a.speed == 0.0 => {
            NpcPhase::Inbound
        }
        phase => phase,
    };
}
pub(super) fn target(a: Actor, actors: &[Option<Actor>; MAX_TRAFFIC_ACTORS]) -> Option<Actor> {
    actors
        .iter()
        .flatten()
        .filter(|b| {
            b.id != a.id
                && b.id.system == a.id.system
                && ((a.id.slot() == 2 && b.id.slot() == 1 && !b.sold && b.units > 0)
                    || (a.id.police() && b.id.slot() == 2))
                && b.airborne()
                && !b.resources.emp_disabled()
                && length(sub(b.position, a.position)) <= 12000.0
        })
        .min_by(|a, b| a.id.serial.cmp(&b.id.serial))
        .copied()
}

// Keep sine separate from cosine. On macOS an optimised sincos call can
// shift the NPC heading by a few bits and change a later saved missile ray.
#[inline(never)]
fn scalar_sine(angle: f64) -> f64 {
    angle.sin()
}
fn wrapped_yaw(angle: f64) -> f64 {
    scalar_sine(angle).atan2(angle.cos())
}
