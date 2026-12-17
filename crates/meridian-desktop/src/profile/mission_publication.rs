//! Keeps the original Lua state alongside the exact native save in a single atomic host write.
use crate::storage::{SaveCommit, Store};
use meridian_core::{
    FlightReceptionAction, FlightReceptionReview, World, save::MAX_SAVE_FILE_BYTES,
};
use meridian_missions::{
    Error, Instance, MAX_FLIGHT_PUBLICATION_BYTES, Pack, prepare_flight_acceptance,
    serialize_flight_publication,
};
use std::io;

pub(super) struct ProfileStore {
    raw: Store,
    pub(super) script: Option<Instance>,
}

impl ProfileStore {
    pub(super) fn new(raw: Store) -> Self {
        Self { raw, script: None }
    }

    pub(super) fn set_preserving_previous_save(&self, preserve: bool) {
        self.raw.set_preserving_previous_save(preserve);
    }

    pub(super) fn preserving_previous_save(&self) -> bool {
        self.raw.preserving_previous_save()
    }

    pub(super) fn load(&self, limit: usize) -> io::Result<Option<Vec<u8>>> {
        self.raw.load(limit)
    }

    pub(super) fn save(&self, native: &[u8], native_limit: usize) -> io::Result<SaveCommit> {
        if native.len() > native_limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Encoded save exceeds its format limit",
            ));
        }
        if let Some(instance) = &self.script {
            let bytes = serialize_flight_publication(native, instance).map_err(io::Error::other)?;
            self.raw.save(&bytes, MAX_FLIGHT_PUBLICATION_BYTES)
        } else {
            self.raw.save(native, native_limit)
        }
    }

    pub(super) fn confirm_flight(
        &mut self,
        world: &mut World,
        review: FlightReceptionReview,
    ) -> Result<SaveCommit, String> {
        let tick = world.snapshot().tick;
        if review.action() == FlightReceptionAction::Accept && self.script.is_none() {
            let pack = Pack::bundled_flight_reception().map_err(|e| e.to_string())?;
            let mut instance = Instance::new(&pack);
            let published = prepare_flight_acceptance(world, &mut instance, &pack, review, tick)
                .and_then(|prepared| {
                    prepared.publish(|bytes| {
                        self.raw
                            .save(bytes, MAX_FLIGHT_PUBLICATION_BYTES)
                            .map_err(|error| Error::Publish(error.to_string()))
                    })
                })
                .map_err(|e| e.to_string())?;
            self.script = Some(instance);
            Ok(published)
        } else {
            let prepared = world
                .prepare_flight_reception(review, tick)
                .map_err(|e| e.to_string())?;
            let published = self
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| e.to_string())?;
            prepared.commit();
            Ok(published)
        }
    }
}
