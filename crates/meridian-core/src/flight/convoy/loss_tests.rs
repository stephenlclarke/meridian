use super::{
    Carrier, ConvoyEscort, ConvoyTransport, FlightInput, FormationStatus, OriginalNavigation,
    OriginalStationData, SystemId, Vec3, World,
};

#[test]
fn partial_depot_custody_survives_the_other_carriers_fatal_solar_approach() -> Result<(), String> {
    let world = World::new_commander(19429).map_err(|e| e.to_string())?;
    let station = OriginalStationData::bundled().map_err(|e| e.to_string())?;
    let chart = OriginalNavigation::bundled().map_err(|e| e.to_string())?;
    let mut convoy = ConvoyTransport::source_replay(&world)?;
    let original = Carrier::BOTH.map(|r| convoy.on_board(r));
    let coast = [FlightInput::default(); 2];
    convoy.launch(Carrier::Lead, &station)?;
    for _ in 0..100 {
        convoy.step(&station, coast)?;
    }
    convoy.begin_transit(Carrier::Lead, &chart)?;
    for _ in 0..10000 {
        let speed = convoy.vessels[0].frame.ok_or("Missing lead")?.speed;
        let input = FlightInput {
            throttle: ((7. - speed)
                / (super::super::ACCELERATION * super::super::FIXED_DELTA_SECONDS))
                .clamp(-1., 1.),
            ..Default::default()
        };
        convoy.step(&station, [input, FlightInput::default()])?;
        if convoy.delivery(Carrier::Lead).is_some() {
            break;
        }
    }
    let lead = convoy
        .delivery(Carrier::Lead)
        .ok_or("No partial depot receipt")?;
    assert_eq!(Some(lead.units), original[0]);
    convoy.launch(Carrier::Trail, &station)?;
    for _ in 0..100 {
        convoy.step(&station, coast)?;
    }
    convoy.begin_transit(Carrier::Trail, &chart)?;
    for _ in 0..1000 {
        convoy.step(&station, coast)?;
        if convoy.system(Carrier::Trail) == SystemId::NAVIDOR {
            break;
        }
    }
    let ship = Carrier::Trail;
    let site = chart.system(SystemId::NAVIDOR).map_err(|e| e.to_string())?;
    let sun =
        crate::celestial::scene(site, 3, convoy.tick, station.station_pose().pose.position).sun;
    let next = |flight: &mut ConvoyTransport, input| {
        flight.step(&station, [FlightInput::default(), input])
    };
    while convoy.vessels[1]
        .frame
        .ok_or("Missing trailing carrier")?
        .speed
        > 0.
    {
        next(
            &mut convoy,
            FlightInput {
                brake: true,
                ..Default::default()
            },
        )?;
    }
    for pitch in [false, true] {
        let ship_pose = convoy.pose(ship).ok_or("No trailing ship pose")?;
        let local = ship_pose.orientation.inverse_coordinates(Vec3::new(
            sun.position.x - ship_pose.position.x,
            sun.position.y - ship_pose.position.y,
            sun.position.z - ship_pose.position.z,
        ));
        let (angle, rate) = if pitch {
            (
                local.y.atan2(local.x.hypot(local.z)),
                super::super::PITCH_RATE,
            )
        } else {
            (local.x.atan2(local.z), super::super::YAW_RATE)
        };
        let ticks = (angle.abs() as f32 / (rate * super::super::FIXED_DELTA_SECONDS)).ceil() as u16;
        for _ in 0..ticks {
            let axis = (angle as f32
                / (f32::from(ticks) * rate * super::super::FIXED_DELTA_SECONDS))
                .clamp(-1., 1.);
            next(
                &mut convoy,
                FlightInput {
                    pitch: if pitch { axis } else { 0. },
                    yaw: if pitch { 0. } else { axis },
                    ..Default::default()
                },
            )?;
        }
    }
    for _ in 0..6000 {
        next(
            &mut convoy,
            FlightInput {
                throttle: 1.,
                ..Default::default()
            },
        )?;
        if convoy.loss(ship).is_some() {
            break;
        }
    }
    let loss = convoy.loss(ship).ok_or("Thermal loss did not occur")?;
    assert_eq!(loss.sun, sun.id);
    assert_eq!(Some(loss.units), original[1]);
    assert_eq!(loss.pilot, convoy.pilot(ship));
    assert!(convoy.delivery(ship).is_none() && convoy.on_board(ship).is_none());
    assert_eq!(convoy.delivery(Carrier::Lead), Some(lead));
    assert!(convoy.begin_transit(ship, &chart).is_err());
    convoy.step(&station, coast)?;
    let mut commander = World::new_commander(19429).map_err(|e| e.to_string())?;
    let mut escort = ConvoyEscort::new(&convoy);
    let restored =
        ConvoyTransport::replay_observed(&world, &convoy.checkpoint(), convoy.tick, |t| {
            commander
                .step(FlightInput::default())
                .map_err(|_| "Commander clock did not advance")?;
            let status = escort.observe(&commander, t)?;
            if t.loss(ship).is_some() {
                assert_eq!(status, FormationStatus::Separated);
                assert_eq!(escort.last_change().map(|c| c.tick), Some(loss.tick));
            }
            Ok(())
        })?;
    assert_eq!(restored, convoy);
    eprintln!(
        "Lead delivered at {}, trail lost both original units in Navidor at {}. Cold depot receipt and exact loss restored.",
        lead.berth.tick, loss.tick
    );
    Ok(())
}
