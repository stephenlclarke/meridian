//! Permanent wire identities. 1 and 2 retain their original SH025 meaning,
//! 16..144 belong to warrants and 254/255 to the scripted Mule.
use super::{NpcId, NpcSnapshot, OriginalStationData, Population};
use crate::station::traffic_model::Model;
use std::sync::OnceLock;

struct Entry {
    wire: u8,
    slot: u8,
    hull: &'static str,
    name: &'static str,
    scale: f64,
    source: &'static [u8],
    model: OnceLock<Option<Model>>,
}
macro_rules! models {
    ($(($wire:literal,$slot:literal,$id:literal,$name:literal,$dir:literal,$scale:expr)),* $(,)?) => {
        static MODELS:[Entry;[$($wire),*].len()]=[$(Entry{
            wire:$wire,slot:$slot,hull:$id,name:$name,scale:$scale,
            source:include_bytes!(concat!("../../../../assets/fleet/",$dir,"/native-export.json")),
            model:OnceLock::new(),
        }),*];
    }
}
// Do not renumber. Slots 1–4 are merchant, raider, police and reinforcement.
// Slots 5–7 are mining, bounty and civilian patrol contacts.
models! {
    (144, 3, "SH031", "Kite Interceptor", "sh031", 1.0),
    (145, 4, "SH030", "Sparrowhawk", "sh030", 1.0),
    (146, 4, "SH041", "Serval Fighter", "sh041", 1.0),
    (147, 1, "SH029", "Okapi", "sh029", 1.0),
    (148, 2, "SH051", "Jackal", "sh051", 10000.0 / 959.0),
    (149, 1, "SH096", "Wisent", "sh096", 152.0 / 9.0),
    (150, 1, "SH105", "Tapir Shuttle", "sh105", 1900.0 / 61.0),
    (151, 1, "SH018", "Onager", "sh018", 1.0),
    (152, 1, "SH027", "Ibex", "sh027", 1.0),
    (153, 1, "SH050", "Yak", "sh050", 400.0 / 41.0),
    (154, 1, "SH052", "Banteng", "sh052", 20000.0 / 1661.0),
    (155, 2, "SH055", "Condor", "sh055", 1.0),
    (156, 1, "SH061", "Saiga", "sh061", 20.0 / 1.0),
    (157, 1, "SH062", "Moose Clipper", "sh062", 1.0),
    (158, 1, "SH064", "Arna Cutter", "sh064", 1.0),
    (159, 1, "SH080", "Carabao Highliner", "sh080", 1.0),
    (160, 1, "SH086", "Alpaca", "sh086", 2000.0 / 147.0),
    (161, 1, "SH092", "Aurochs", "sh092", 40000.0 / 4221.0),
    (162, 1, "SH097", "Wisent Mk II", "sh097", 30400.0 / 1863.0),
    (163, 1, "SH098", "Anoa", "sh098", 190.0 / 9.0),
    (164, 1, "SH099", "Ox", "sh099", 27500.0 / 997.0),
    (165, 1, "SH104", "Wildebeest", "sh104", 10000.0 / 667.0),
    (166, 1, "SH106", "Tapir Mk II", "sh106", 7600000.0 / 252127.0),
    (167, 2, "SH107", "Magpie", "sh107", 1875.0 / 152.0),
    (168, 1, "SH126", "Mangalica", "sh126", 1.0),
    (169, 1, "SH127", "Gaur Trader", "sh127", 625.0 / 69.0),
    (170, 1, "SH128", "Boar Transport", "sh128", 19000.0 / 697.0),
    (171, 1, "SH131", "Warthog Light", "sh131", 1.0),
    (172, 1, "SH132", "Warthog Freighter", "sh132", 1.0),
    (173, 1, "SH134", "Warthog Heavy", "sh134", 1.0),
    (174, 1, "SH135", "Javelina", "sh135", 1.0),
    (175, 1, "SH166", "Camel Rescue", "sh166", 9500.0 / 341.0),
    (176, 5, "SH091", "Gopher", "sh091", 1.0),
    (177, 5, "SH016", "Mole Miner", "sh016", 11500.0 / 687.0),
    (178, 5, "SH068", "Badger", "sh068", 1.0),
    (179, 6, "SH085", "Laggar", "sh085", 1.0),
    (180, 6, "SH103", "Redtail Mk III", "sh103", 1.0),
    (181, 7, "SH066", "Rabbit Explorer", "sh066", 30000000.0 / 2547773.0),
    (182, 7, "SH054", "Hobby Fighter", "sh054", 1.0),
    (183, 7, "SH167", "Secretarybird Survey", "sh167", 12500.0 / 1587.0),
    (184, 1, "SH023", "Peregrine Mk III", "sh023", 250000.0 / 19057.0),
    (185, 2, "SH020", "Crow Prototype", "sh020", 20000.0 / 2533.0),
    (186, 2, "SH037", "Vulture Mk I", "sh037", 6000.0 / 611.0),
    (187, 2, "SH038", "Vulture Mk II", "sh038", 6000.0 / 611.0),
    (188, 2, "SH039", "Vulture Mk III", "sh039", 6000.0 / 611.0),
    (189, 2, "SH049", "Hyena", "sh049", 20000.0 / 1737.0),
    (190, 2, "SH065", "Vulture Raider", "sh065", 1.0),
    (191, 2, "SH071", "Griffon", "sh071", 60000.0 / 6221.0),
    (192, 2, "SH072", "Griffon Mk II", "sh072", 30000000.0 / 3215237.0),
    (193, 2, "SH073", "Griffon Spectre", "sh073", 1200000.0 / 132799.0),
    (194, 2, "SH163", "Lammergeier", "sh163", 300.0 / 43.0),
    (195, 4, "SH031", "Kite Interceptor", "sh031", 1.0),
}
impl Entry {
    fn load(&self) -> Option<&Model> {
        self.model
            .get_or_init(|| Model::decode(self.source, self.hull, self.scale))
            .as_ref()
    }
}

impl NpcId {
    fn entry(self) -> Option<&'static Entry> {
        MODELS
            .get(usize::from(self.serial.checked_sub(144)?))
            .filter(|m| m.wire == self.serial)
    }
    pub(super) fn slot(self) -> u8 {
        self.entry().map_or(self.serial, |m| m.slot)
    }
    pub(crate) fn hull(self) -> &'static str {
        self.entry().map_or(super::SH025_ID, |m| m.hull)
    }
    pub(crate) fn fleet_triangles(
        self,
    ) -> Option<&'static [crate::station::traffic_model::Triangle]> {
        Some(&self.entry()?.load()?.triangles)
    }
    pub(crate) fn model_name(self) -> Option<&'static str> {
        self.entry().map(|m| m.name)
    }
    pub(crate) fn geometry(self, data: &OriginalStationData) -> Option<&OriginalStationData> {
        match self.entry() {
            Some(entry) => Some(&entry.load()?.geometry),
            None if matches!(self.serial, 1 | 2) => Some(data.npc_geometry()),
            _ => None,
        }
    }
    pub(super) fn extra_radius(self) -> f64 {
        static REFERENCE: OnceLock<f64> = OnceLock::new();
        self.entry().and_then(Entry::load).map_or(0.0, |model| {
            let reference = REFERENCE.get_or_init(|| {
                OriginalStationData::bundled().map_or(0.0, |data| data.player_clearance_radius())
            });
            model.geometry.player_clearance_radius() - reference
        })
    }
    pub(super) fn entry_is_new(self) -> bool {
        self.entry().is_some()
    }
    pub(super) fn radius(self, data: &OriginalStationData) -> f64 {
        self.geometry(data)
            .map_or(f64::INFINITY, OriginalStationData::player_clearance_radius)
    }
    pub(super) fn valid(self) -> bool {
        matches!(self.serial, 1 | 2) || self.entry().is_some_and(|m| m.load().is_some())
    }
    pub(super) fn population(self) -> Population {
        match self.slot() {
            1 | 7 => Population::Trader,
            2 => Population::Pirate,
            3 | 4 => Population::Police,
            5 => Population::Miner,
            _ => Population::BountyHunter,
        }
    }
    pub(super) fn pick(
        profile: u64,
        system: super::SystemId,
        slot: u8,
        access: &crate::FleetAccess,
    ) -> Option<Self> {
        let mut chosen = None;
        let mut count = 0;
        let start = crate::FleetAccess::starting();
        let mut mission = false;
        for entry in MODELS
            .iter()
            .filter(|e| e.slot == slot && access.contains(e.hull))
        {
            if !start.contains(entry.hull) && !mission {
                mission = true;
                count = 0;
            }
            if mission && start.contains(entry.hull) {
                continue;
            }
            count += 1;
            if super::mix(profile ^ u64::from(system.system) ^ u64::from(entry.wire))
                .is_multiple_of(count)
            {
                chosen = Some(entry.wire);
            }
        }
        // Keep a real Peregrine on at least one trading circuit for the
        // identification lesson. Preserve the established paired raid routes.
        let original_pair = !profile.is_multiple_of(2) && super::pirate_present(profile, system);
        let original_trader = slot == 1
            && if profile.is_multiple_of(2) {
                system == super::SystemId::RENAS
            } else {
                system == super::SystemId::AVENOR
            };
        let serial = if (slot <= 2 && original_pair) || original_trader {
            slot
        } else {
            chosen?
        };
        Some(Self {
            profile,
            system,
            serial,
        })
    }
}
impl NpcSnapshot {
    pub fn admitted_traffic(&self) -> bool {
        self.id.valid() && self.hull_id == self.id.hull() && self.population == self.id.population()
    }
    pub fn traffic_triangles(&self) -> Option<&'static [crate::station::traffic_model::Triangle]> {
        self.id.fleet_triangles()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_ambient_model_has_its_own_launchable_native_geometry() {
        for (i, entry) in MODELS.iter().enumerate() {
            assert_eq!(usize::from(entry.wire), 144 + i);
        }
        let failed: Vec<_> = MODELS
            .iter()
            .filter(|m| m.load().is_none())
            .map(|m| m.hull)
            .collect();
        assert!(failed.is_empty(), "{failed:?}");
    }
}
