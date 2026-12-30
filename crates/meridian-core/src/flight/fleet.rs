//! Shipyard visibility is derived from the commander's retained records.
//! A visible design grants neither a hull nor permission to exchange it.
use super::{PlayerHullKind, World};

const DEFAULT: &[u8] = &[25, 29, 31, 51, 54, 66, 91, 96, 105];
const GROUPS: &[(&str, &[u8])] = &[
    ("C01", &[24, 26, 167]),   // The Glass Meridian
    ("C02", &[124, 125]),      // A Choir Beneath the Static
    ("C03", &[15, 65, 72]),    // The Hollow Manifest
    ("C04", &[49, 73]),        // The Borrowed Voice
    ("C05", &[71, 142, 163]),  // The Shattered Wake
    ("C06", &[67, 100, 153]),  // The Tithe of Worlds
    ("C07", &[9, 10]),         // The Still Current
    ("C08", &[80, 134, 155]),  // Wayfarer Exchange
    ("C09", &[59, 165]),       // The Quiet Nursery
    ("C10", &[42, 145]),       // Borrowed Dawn
    ("C11", &[20, 53]),        // The Open Shadow
    ("C12", &[2, 3, 4]),       // Harbour Without Orders
    ("C13", &[37, 38, 39]),    // False Colours
    ("C14", &[130, 143]),      // The Rubble Covenant
    ("C15", &[75, 84]),        // A Garden in Transit
    ("C16", &[95, 140, 149]),  // The Warrant Ledger
    ("C17", &[86, 147]),       // The Measure of Care
    ("C18", &[36, 87]),        // The Long Return
    ("C19", &[83, 152]),       // The Unfinished Map
    ("C20", &[74, 133]),       // The Blue Reservoir
    ("C21", &[109, 154]),      // Mutual Shelter
    ("C22", &[114, 119, 120]), // The Listening Frontier
    ("C23", &[76, 77]),        // An Assembly of Orbits
    ("C24", &[58, 160]),       // Under Tow
    ("C25", &[32, 78]),        // The Memory Atlas
    ("C26", &[157, 158, 159]), // A Fleet of Neighbours
    ("C27", &[94, 110]),       // Uncounted Names
    ("C28", &[82, 111]),       // The Honest Circuit
    ("C29", &[169, 170]),      // Small Lights
    ("C30", &[7, 88]),         // The Passenger's Horizon
    ("C31", &[48, 56]),        // The Kind Distance
    ("C32", &[69, 70, 90]),    // Cold Reserve
    ("C33", &[118, 122]),      // The Magnetic Orchard
    ("C34", &[79, 168]),       // Open Measure
    ("C35", &[116, 117, 121]), // The Shared Pulse
    ("C36", &[139, 146, 148]), // The Witness Window
    ("C37", &[11, 144]),       // Public Record
    ("C38", &[63, 89]),        // Signed Passage
    ("C39", &[150, 151]),      // The Guiding Light
    ("G01", &[1, 52]),         // Sealed dispatch
    ("G02", &[5, 97, 128]),    // Consented freight supply
    ("G03", &[6, 13, 14]),     // Bonded freight passage
    ("G04", &[35, 106]),       // Consented cabin journey
    ("G05", &[19, 93]),        // Orbital outlook journey
    ("G06", &[23, 85, 103]),   // Verified hostile warrant
    ("G07", &[44, 45, 47]),    // Registered corridor defence
    ("G08", &[46, 166]),       // Consented custody rescue
    ("G09", &[55, 68]),        // Identified salvage return
    ("G10", &[8, 33]),         // Consented orbital survey
    ("G11", &[64, 104]),       // External isolation work
    ("G12", &[16, 17, 60]),    // Measured asteroid extraction
    ("G13", &[18, 92, 98]),    // Mutual relief contribution
    ("G14", &[12, 138]),       // Registered orbital evacuation
    ("G15", &[112, 113, 115]), // Designated hostile Larvaal defence
    ("T01", &[22, 101]),       // Flight and reception practice
    ("T02", &[57, 136]),       // Safe gunnery practice
    ("T03", &[30, 41]),        // Defensive flight practice
    ("T04", &[99, 126]),       // Navigation and trade practice
    ("W01", &[50, 62]),        // Cold-chain clinic service
    ("W02", &[131, 132]),      // Closed repair exchange
    ("W03", &[61, 135]),       // Seed-bank transfer
    ("W04", &[27, 127]),       // Remote utility relief
    ("W05", &[107, 108]),      // Crew record recovery
    ("W06", &[21, 129, 137]),  // Registered convoy watch
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FleetAccess([bool; 172]);

impl FleetAccess {
    pub(crate) fn starting() -> Self {
        let mut fleet = Self([false; 172]);
        fleet.add(DEFAULT);
        fleet
    }
    fn add(&mut self, group: &[u8]) {
        for &n in group {
            self.0[usize::from(n)] = true;
        }
    }
    pub fn contains(&self, id: &str) -> bool {
        id.strip_prefix("SH")
            .filter(|s| s.len() == 3 && s.bytes().all(|c| c.is_ascii_digit()))
            .and_then(|s| s.parse::<usize>().ok())
            .and_then(|i| self.0.get(i))
            .copied()
            .unwrap_or(false)
    }
}

impl World {
    pub fn fleet_access(&self) -> FleetAccess {
        let mut fleet = FleetAccess::starting();
        let modular = self.modular.fleet_records();
        for &(group, ships) in GROUPS {
            let obtained = match group {
                "T01" => self.flight_reception.occupancy().0 > 0,
                "T02" => self.practice.is_some() || !self.practice_history.is_empty(),
                "T03" => self.defensive.occupancy().0 > 0,
                "T04" => self.navigation_trade.occupancy().0 > 0,
                "G02" => self
                    .freight_session
                    .as_ref()
                    .is_some_and(|s| s.state.retained_mission_records() > 0),
                "G06" => self.warrant.occupancy().0 > 0,
                "G09" => self.pell_occupancy().0 > 0,
                "G10" => self.survey.is_some(),
                "G11" => self.isolation_occupancy().0 > 0,
                "G12" => self.extraction_occupancy().0 > 0,
                "G13" => self.contribution.count() > 0,
                "W01" => self.cold_chain.issued() > 0,
                "W02" => self.repair_loop.issued() > 0,
                "W03" => self.seeds.issued() > 0,
                "W04" => self.field_relief.issued() > 0,
                "W05" => self.record_recovery.issued() > 0,
                "C01" => self.glass_meridian_accepted(),
                "C02" | "C03" | "C04" | "C05" | "C06" | "C07" => self.campaign_obtained(group),
                "C08" => self.c08.commission.is_some(),
                // Other groups await their own signed acceptance. A free inquiry
                // with the same clue cannot stand in for a paid commission.
                _ => modular.contains(group),
            };
            if obtained {
                fleet.add(ships);
            }
        }
        // A previously issued Medusa remains inspectable. No Q01 receiving
        // producer exists yet. Do not infer a PLUGH receipt from clue count.
        if self.player_hull_kind() == PlayerHullKind::Medusa {
            fleet.add(&[171]);
        }
        fleet
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_designs_have_one_source_and_no_station_can_be_bought() {
        assert_eq!(GROUPS.len(), 64);
        let mut seen = std::collections::BTreeSet::new();
        let mut all = DEFAULT.to_vec();
        for &(id, ships) in GROUPS {
            assert!(seen.insert(id));
            assert!((2..=3).contains(&ships.len()));
            all.extend(ships);
        }
        assert_eq!(all.len(), 158);
        all.extend([171, 28, 34, 40, 43, 81, 102, 123, 141, 156, 161, 162, 164]);
        all.sort_unstable();
        assert_eq!(all, (1..=171).collect::<Vec<_>>());
        let fleet = World::new_commander(1327)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .fleet_access();
        assert_eq!(fleet, FleetAccess::starting());
        assert_eq!(fleet.0.iter().filter(|v| **v).count(), 9);
        assert!(fleet.contains("SH031"));
        for id in ["SH171", "SH040", "SH041", "SH028", "SH999", "SH31", "SH+31"] {
            assert!(!fleet.contains(id));
        }
    }
}
