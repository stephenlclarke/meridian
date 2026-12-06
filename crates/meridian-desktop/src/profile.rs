//! Actual title, profile and save lifecycle used by the window shell and headless process tests.
use crate::{
    session::{Action, PracticeSelection, Session},
    storage::{SaveCommit, Store},
};
use meridian_core::{
    World,
    save::{MAX_SAVE_FILE_BYTES, MAX_SOLAR_HISTORY_BYTES},
};
use std::{io, path::PathBuf};

pub struct Profile {
    pub world: World,
    pub session: Session,
    store: Option<Store>,
    playing: bool,
    has_save: bool,
    new_armed: bool,
}

impl Profile {
    pub(crate) fn open_medusa_preview(
        directory: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let store = Store::open_medusa_preview(directory)?;
        let saved = store.load(MAX_SAVE_FILE_BYTES)?;
        let world = match &saved {
            Some(bytes) => World::from_medusa_preview_save(bytes)?,
            None => World::new_medusa_preview()?,
        };
        Ok(Self {
            world,
            session: Session::default(),
            store: Some(store),
            playing: true,
            has_save: saved.is_some(),
            new_armed: false,
        })
    }

    pub(crate) fn is_medusa_preview(&self) -> bool {
        self.world.medusa_preview_fit().is_some()
    }

    pub(crate) fn medusa_preview_fit(
        &mut self,
        fit: meridian_core::MedusaPreviewFit,
    ) -> Result<String, String> {
        let current = self
            .world
            .medusa_preview_save_bytes()
            .map_err(|error| error.to_string())?;
        let mut candidate =
            World::from_medusa_preview_save(&current).map_err(|error| error.to_string())?;
        candidate
            .set_medusa_preview_fit(fit)
            .map_err(|error| error.to_string())?;
        let bytes = candidate
            .medusa_preview_save_bytes()
            .map_err(|error| error.to_string())?;
        let published = self
            .store
            .as_ref()
            .ok_or("Preview storage unavailable")?
            .save(&bytes, MAX_SAVE_FILE_BYTES)
            .map_err(|error| error.to_string())?;
        self.world = candidate;
        self.has_save = true;
        publication_message(
            published,
            "Medusa preview fit saved; no ordinary equipment granted.".into(),
        )
    }

    pub fn open(directory: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        let store = Store::open(directory)?;
        let has_save = !matches!(store.load(MAX_SAVE_FILE_BYTES), Ok(None));
        Self::with_store(store, has_save)
    }

    fn with_store(store: Store, has_save: bool) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            world: World::at_original_station()?,
            session: Session::default(),
            store: Some(store),
            playing: false,
            has_save,
            new_armed: false,
        })
    }

    pub(crate) fn open_startup(
        directory: PathBuf,
        seed: u64,
    ) -> Result<(Self, Option<String>), Box<dyn std::error::Error>> {
        let store = Store::open(directory)?;
        let slot = store.load(MAX_SAVE_FILE_BYTES);
        let mut profile = Self::with_store(store, !matches!(&slot, Ok(None)))?;
        let result = match slot {
            Ok(None) => profile.new_commander(seed).map(|_| ()),
            Ok(Some(bytes)) => profile.accept_save(&bytes),
            Err(error) => Err(error.to_string()),
        };
        let notice = result
            .err()
            .map(|error| format!("Commander startup refused: {error}"));
        Ok((profile, notice))
    }

    /// A fresh World-owned source scenario has no Store, directory resolution or profile lease.
    pub(crate) fn mule_validation(world: World) -> Result<Self, String> {
        let frame = world
            .mule_actor_snapshot()
            .ok_or("Missing actual Mule World scenario")?;
        if world.mule_observer_pose(&frame).is_none()
            || world.commander_id().is_some()
            || world.player_ship_id().is_some()
            || world.traffic_snapshot().is_some()
            || world.save_bytes().is_ok()
        {
            return Err("Internal Mule scenario must have no commander, ordinary population or save authority".into());
        }
        Ok(Self {
            world,
            session: Session::default(),
            store: None,
            playing: true,
            has_save: false,
            new_armed: false,
        })
    }
    pub(crate) fn is_internal_validation(&self) -> bool {
        self.store.is_none()
    }
    fn require_profile(&self) -> Result<(), String> {
        if self.is_internal_validation() {
            return Err(
                "Internal Mule validation has no commander/profile/save or gameplay commands"
                    .into(),
            );
        }
        Ok(())
    }
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Publish the exact prospective secret transaction before replacing the live commander.
    pub fn xyzzy(&mut self, action: meridian_core::XyzzyAction) -> Result<String, String> {
        self.require_profile()?;
        if !self.playing {
            return Err("Start or continue a commander before opening XYZZY".into());
        }
        let tick = self.world.snapshot().tick;
        let review = self
            .world
            .review_xyzzy(action, tick)
            .map_err(|e| e.to_string())?;
        let prepared = self
            .world
            .prepare_xyzzy(review, tick)
            .map_err(|e| e.to_string())?;
        let published = self
            .store
            .as_ref()
            .ok_or("Internal validation has no profile storage")?
            .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
            .map_err(|e| format!("XYZZY change could not be saved: {e}"))?;
        prepared.commit();
        self.has_save = true;
        self.session = Session::from_world(&self.world);
        // A directory-sync warning follows publication, so the host must refresh its authorities.
        Ok(publication_message(
            published,
            match action {
                meridian_core::XyzzyAction::ActivateMedusa => {
                    "SH171 Medusa test outfit fitted and saved."
                }
                meridian_core::XyzzyAction::Enter => {
                    "CLARKE active. Maximum outfit fitted and saved."
                }
                meridian_core::XyzzyAction::MaximumSupportedHardware
                | meridian_core::XyzzyAction::RestoreStarter => {
                    "Outfit refitted, refilled and saved."
                }
                meridian_core::XyzzyAction::ToggleUnlimitedFuel => "Fuel setting saved.",
                meridian_core::XyzzyAction::FitShield(_) => "Selected shield test fit saved.",
                meridian_core::XyzzyAction::FitFuelScoops => "Fuel Scoops-only test fit saved.",
                meridian_core::XyzzyAction::FitEcm => "E.C.M.-only test fit saved.",
                meridian_core::XyzzyAction::ToggleAutoEcm => "Automatic E.C.M. setting saved.",
                meridian_core::XyzzyAction::MaximumFuelStorage => {
                    "TEST MAX: four fuel tanks fitted, filled and saved."
                }
            }
            .into(),
        )
        .unwrap_or_else(|warning| warning))
    }

    fn emp_equipment(
        &mut self,
        command: meridian_core::EmpEquipmentAction,
    ) -> Result<String, String> {
        let tick = self.world.snapshot().tick;
        let review = self
            .world
            .review_emp_equipment(command, tick)
            .map_err(|e| e.to_string())?;
        let prepared = self
            .world
            .prepare_emp_equipment(review, tick)
            .map_err(|e| e.to_string())?;
        let published = self
            .store
            .as_ref()
            .ok_or("Internal validation has no profile storage")?
            .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
            .map_err(|e| format!("EMP change could not be saved: {e}"))?;
        prepared.commit();
        self.has_save = true;
        self.session.invalidate();
        publication_message(
            published,
            "EMP property change saved; charge is conserved, not refilled.".into(),
        )
    }

    pub fn new_commander(&mut self, seed: u64) -> Result<bool, String> {
        self.require_profile()?;
        if self.is_medusa_preview() {
            return Err("Ordinary commander creation is unavailable in Medusa preview".into());
        }
        if self.playing
            && !self
                .world
                .combat_snapshot()
                .is_some_and(|combat| combat.player.destroyed)
        {
            return Err("Start a new commander from the title screen".into());
        }
        if self.has_save && !self.new_armed {
            self.new_armed = true;
            return Ok(false);
        }
        let world = World::new_commander(seed).map_err(|e| e.to_string())?;
        self.world = world;
        self.session = Session::default();
        self.playing = true;
        self.new_armed = false;
        Ok(true)
    }

    pub fn continue_saved(&mut self) -> Result<(), String> {
        self.require_profile()?;
        let missing = if self.is_medusa_preview() {
            "No saved Medusa preview exists in this slot"
        } else {
            "No saved commander exists in this save slot"
        };
        let bytes = self
            .store
            .as_ref()
            .ok_or("Internal validation has no profile storage")?
            .load(MAX_SAVE_FILE_BYTES)
            .map_err(|e| e.to_string())?
            .ok_or(missing)?;
        self.accept_save(&bytes)
    }

    fn accept_save(&mut self, bytes: &[u8]) -> Result<(), String> {
        if self.is_medusa_preview() {
            self.world = World::from_medusa_preview_save(bytes).map_err(|e| e.to_string())?;
        } else if self.playing {
            self.world.restore_bytes(bytes).map_err(|e| e.to_string())?;
        } else {
            let world = World::from_save_bytes(bytes).map_err(|e| e.to_string())?;
            self.world = world;
        }
        self.session = Session::from_world(&self.world);
        self.playing = true;
        self.has_save = true;
        self.new_armed = false;
        Ok(())
    }

    pub(crate) fn clinic(&mut self, review: meridian_core::ClinicReview) -> Result<String, String> {
        if review.is_seed_transfer() {
            let result = match review.action {
                meridian_core::ClinicAction::Collect => {
                    "Lysa Verin released the seed lot. Fly to Cedamar."
                }
                meridian_core::ClinicAction::VerifyArrival(_) => {
                    "Arrival verified. Review Oren Hale's acceptance."
                }
                meridian_core::ClinicAction::Receive(_) => {
                    "Oren Hale received the original seed lot and paid 605 CR."
                }
            };
            return self.publish_wayfarer(|world| world.prepare_clinic(review), result);
        }
        let result = match review.action {
            meridian_core::ClinicAction::Collect => {
                "Sample collected. Fly to Celalen with its seal intact."
            }
            meridian_core::ClinicAction::VerifyArrival(_) => {
                "Arrival verified. Review the clinic handoff to settle."
            }
            meridian_core::ClinicAction::Receive(_) => {
                "Clinic received the sample and paid 405 CR."
            }
        };
        self.publish_wayfarer(|world| world.prepare_clinic(review), result)
    }

    pub(crate) fn recorder(
        &mut self,
        review: meridian_core::RecorderReview,
    ) -> Result<String, String> {
        let result = match review.action {
            meridian_core::RecorderAction::Permit => {
                "SENN authorised one original recorder at Celalen."
            }
            meridian_core::RecorderAction::Cancel => "SENN closed the permit without payment.",
            meridian_core::RecorderAction::Receive => "SENN received CDR-001 and paid 650 CR.",
        };
        self.publish_wayfarer(|w| w.prepare_recorder(review), result)
    }
    pub(crate) fn publish_recorder_observation(&mut self) -> Result<String, String> {
        let message = if self.world.recorder_identified() {
            "CDR-001 aboard. Return to SENN at Cedamar."
        } else {
            "CDR-001 identified. Approach the scoop below the nose at 15 m/s or less."
        };
        self.publish_wayfarer(World::prepare_recorder_observation, message)
    }
    pub(crate) fn field_relief(
        &mut self,
        review: meridian_core::ReliefReview,
    ) -> Result<String, String> {
        use meridian_core::ReliefAction;
        let message = match review.action {
            ReliefAction::Collect => "Four original tonnes loaded for Dhole Haven.".into(),
            ReliefAction::Return => "Avenor received the original materials back.".into(),
            ReliefAction::Install => {
                "Regulator installed. Return to the desk for engineer inspection.".into()
            }
            ReliefAction::Receive => format!(
                "Engineer received the installation. Paid {} CR.",
                review.payment_tenths / 10
            ),
        };
        self.publish_wayfarer(|world| world.prepare_field_relief(review), &message)
    }
    pub(crate) fn repair_loan(
        &mut self,
        review: meridian_core::RepairReview,
    ) -> Result<String, String> {
        let result = match review.action {
            meridian_core::RepairAction::Collect => {
                "Original failed scoop controller loaded for transport."
            }
            meridian_core::RepairAction::Restore(_) => {
                "Celalen workshop restored relay continuity. Return the original unit to Cedamar."
            }
            meridian_core::RepairAction::Return(_) => {
                "The owner received the serviced controller and paid 610 CR."
            }
        };
        self.publish_wayfarer(|world| world.prepare_repair(review), result)
    }

    fn publish_wayfarer(
        &mut self,
        prepare: impl for<'a> FnOnce(
            &'a mut World,
        ) -> Result<meridian_core::PreparedClinic<'a>, &'static str>,
        result: &str,
    ) -> Result<String, String> {
        self.require_profile()?;
        if !self.playing || self.is_medusa_preview() {
            return Err("Open an ordinary commander to use this service".into());
        }
        let prepared = prepare(&mut self.world)?;
        let published = self
            .store
            .as_ref()
            .ok_or("Service needs profile storage")?
            .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
            .map_err(|e| format!("Service confirmation could not be saved: {e}"))?;
        prepared.commit();
        self.has_save = true;
        self.session.invalidate();
        publication_message(published, result.into())
    }

    pub fn command(&mut self, action: Action) -> Result<String, String> {
        self.require_profile()?;
        if self.is_medusa_preview() {
            return match action {
                Action::Launch | Action::SetFlightView(_) => {
                    self.session.command(&mut self.world, action)
                }
                _ => Err("Only preview flight and the checked preview fit are available".into()),
            };
        }
        if !self.playing {
            return Err("N starts a new commander; C continues the existing save".into());
        }
        if matches!(action, Action::ActivateEcm) {
            let tick = self.world.snapshot().tick;
            let prepared = self
                .world
                .prepare_ecm(tick)
                .map_err(|error| error.to_string())?;
            let terminated = prepared.terminated();
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|error| format!("E.C.M. activation could not be saved: {error}"))?;
            prepared.commit();
            self.has_save = true;
            self.session.invalidate();
            return publication_message(
                published,
                format!(
                    "E.C.M. field active; {terminated} standard missiles terminated. Change saved."
                ),
            );
        }
        if let Action::Emp(command) = action {
            return self.emp_equipment(command);
        }
        if let Action::Module(command) = action {
            let tick = self.world.snapshot().tick;
            let review = self
                .world
                .review_module(command, tick)
                .map_err(|e| e.to_string())?;
            let prepared = self
                .world
                .prepare_module(review, tick)
                .map_err(|e| e.to_string())?;
            let message = match command {
                meridian_core::ModuleAction::PurchaseMiningLaser => {
                    "Mining Laser purchased and fitted."
                }
                meridian_core::ModuleAction::PurchaseFuelScoops => {
                    "Fuel Scoops purchased and fitted for physical ore collection."
                }
                meridian_core::ModuleAction::GrantStoredMiningLaser
                | meridian_core::ModuleAction::FlightLaserExchange { .. } => {
                    "Automatic equipment action."
                }
                meridian_core::ModuleAction::PurchaseLaser { .. } => {
                    "Laser purchased and fitted to the selected mount."
                }
                meridian_core::ModuleAction::Purchase { .. } => {
                    "Owned module purchased and fitted."
                }
                meridian_core::ModuleAction::GrantStoredSalvageCutter => {
                    "Salvage Cutter grant is available only through the explicit test outfit."
                }
                meridian_core::ModuleAction::FlightSalvageExchange { .. } => {
                    "Temporary salvage fit is controlled by the selected lawful recovery."
                }
                meridian_core::ModuleAction::Store { .. } => "Owned module stored.",
                meridian_core::ModuleAction::InstallLaser { .. } => {
                    "Owned laser fitted to the selected mount."
                }
                meridian_core::ModuleAction::Install { .. } => "Owned module fitted.",
                meridian_core::ModuleAction::Passenger(action) => match action {
                    meridian_core::PassengerAction::RequestReplies => {
                        "Mira Talen and Oren Vey have replied. Review their current passage status."
                    }
                    meridian_core::PassengerAction::Board => {
                        "Both consenting original people are aboard in separate private cabins."
                    }
                    meridian_core::PassengerAction::Receive => {
                        "Both original people received at Renas. 610 CR and trusted clue awarded."
                    }
                    meridian_core::PassengerAction::Cancel => {
                        "Both original people released to Avenor. No payment."
                    }
                },
            };
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Module change could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            self.session.invalidate();
            return publication_message(published, format!("{message} Change saved."));
        }
        let cargo = match action {
            Action::CargoEquipment(command) => Some(command),
            Action::PurchaseCargoBay => Some(meridian_core::equipment::Command::PurchaseCargoBay),
            Action::FitCargoBay | Action::UnfitCargoBay => {
                let item = self
                    .world
                    .equipment_snapshot()
                    .and_then(|s| s.owned)
                    .ok_or("No owned cargo bay")?
                    .id;
                Some(if matches!(action, Action::FitCargoBay) {
                    meridian_core::equipment::Command::FitCargoBay(item)
                } else {
                    meridian_core::equipment::Command::UnfitCargoBay(item)
                })
            }
            _ => None,
        };
        if let Some(command) = cargo {
            let tick = self.world.snapshot().tick;
            let prepared = self
                .world
                .prepare_equipment(command, tick)
                .map_err(|e| e.to_string())?;
            let event = prepared.event();
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Cargo equipment change could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            self.session.invalidate();
            return publication_message(
                published,
                match event {
                    meridian_core::equipment::Event::Purchased { paid_tenths, .. } => format!(
                        "Cargo bay purchased and fitted for {}.{} CR. Change saved.",
                        paid_tenths / 10,
                        paid_tenths % 10
                    ),
                    meridian_core::equipment::Event::Fitted { .. } => {
                        "Owned cargo bay fitted. Change saved.".into()
                    }
                    meridian_core::equipment::Event::Stored { .. } => {
                        "Owned cargo bay stored. Change saved.".into()
                    }
                },
            );
        }
        if let Action::CommodityTrade(trade) = action {
            let tick = self.world.snapshot().tick;
            let prepared = self
                .world
                .prepare_commodity_trade(trade, tick)
                .map_err(|e| e.to_string())?;
            let message = crate::market::commodity_trade_message(prepared.event())?;
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Market change could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            self.session.invalidate();
            return publication_message(published, message);
        }
        if let Action::StationService(command) = action {
            let tick = self.world.snapshot().tick;
            let prepared = self
                .world
                .prepare_station_service(command, tick)
                .map_err(|e| e.to_string())?;
            let message = crate::market::service_message(prepared.event())?;
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Market change could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            self.session.invalidate();
            return publication_message(published, message);
        }
        if let Action::Ammunition(command) = action {
            let tick = self.world.snapshot().tick;
            let review = self
                .world
                .review_ammunition(command, tick)
                .map_err(|e| e.to_string())?;
            let prepared = self
                .world
                .prepare_ammunition(review, tick)
                .map_err(|e| e.to_string())?;
            let message = match command {
                meridian_core::AmmunitionAction::Purchase => "Missile purchased and fitted.",
                meridian_core::AmmunitionAction::Store { .. } => "Owned missile stored.",
                meridian_core::AmmunitionAction::Refit { .. } => "Owned missile fitted.",
            };
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Missile equipment change could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            self.session.invalidate();
            return publication_message(published, format!("{message} Change saved."));
        }
        if let Some(command) = self.session.station_service_command(action) {
            let tick = self.world.snapshot().tick;
            let prepared = self
                .world
                .prepare_station_service(command, tick)
                .map_err(|e| e.to_string())?;
            let message = crate::market::service_message(prepared.event())?;
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Market transaction could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            return publication_message(published, message);
        }
        if matches!(action, Action::Confirm)
            && let Some(review) = self.session.pending_trade.take()
        {
            let tick = self.world.snapshot().tick;
            let prepared = self
                .world
                .prepare_navigation_trade(review, tick)
                .map_err(|e| e.to_string())?;
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Trade lesson confirmation could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            return publication_message(
                published,
                "Trade lesson confirmed and saved. 7 shows its state.".into(),
            );
        }
        if matches!(action, Action::Confirm)
            && let Some(review) = self.session.pending_flight.take()
        {
            let prepared = self
                .world
                .prepare_flight_reception(review, self.world.snapshot().tick)
                .map_err(|e| e.to_string())?;
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|e| format!("Flight lesson confirmation could not be saved: {e}"))?;
            prepared.commit();
            self.has_save = true;
            return match published {
                SaveCommit::Published {
                    directory_sync_error: Some(error),
                } => Err(format!(
                    "Flight lesson confirmation was written, but directory synchronization failed: {error}"
                )),
                _ => Ok("Flight lesson confirmed and saved. C shows its current state.".into()),
            };
        }
        if matches!(action, Action::Confirm)
            && let Some(selection) = self.session.pending_practice.take()
        {
            let tick = self.world.snapshot().tick;
            let (prepared, success) = match selection {
                PracticeSelection::Consent(review) => (
                    self.world.prepare_practice_confirmation(review, tick),
                    "Practice confirmed and saved. L launches.",
                ),
                PracticeSelection::Closure(review) => (
                    self.world.prepare_practice_closure(review, tick),
                    "Practice closed and saved. Shift+3 reviews a fresh attempt; ammunition is not refilled.",
                ),
                PracticeSelection::Reception(review) => (
                    self.world.prepare_practice_reception(review, tick),
                    "Practice reception saved. Safe Gunnery Family Trace recorded.",
                ),
            };
            let prepared = prepared.map_err(|error| error.to_string())?;
            let published = self
                .store
                .as_ref()
                .ok_or("Internal validation has no profile storage")?
                .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
                .map_err(|error| format!("Practice confirmation could not be saved: {error}"))?;
            prepared.commit();
            self.has_save = true;
            return match published {
                SaveCommit::Published {
                    directory_sync_error: Some(error),
                } => Err(format!(
                    "Practice confirmation was written, but directory synchronization failed: {error}"
                )),
                _ => Ok(success.into()),
            };
        }
        self.session.command(&mut self.world, action)
    }

    pub fn confirm_occupied_cut(
        &mut self,
        review: meridian_core::OccupiedCutReview,
    ) -> Result<String, String> {
        self.require_profile()?;
        if !self.playing {
            return Err("No active commander".into());
        }
        let prepared = self
            .world
            .prepare_occupied_cut(review)
            .map_err(|e| e.to_string())?;
        let published = self
            .store
            .as_ref()
            .ok_or("No profile storage")?
            .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
            .map_err(|error| format!("Occupied contact could not be saved: {error}"))?;
        let contact = prepared.commit();
        self.has_save = true;
        self.session.invalidate();
        publication_message(
            published,
            if contact.unlawful {
                "Occupied contact recorded as unlawful; no verified material. Change saved.".into()
            } else {
                "Occupied contact attributed; no verified material. Change saved.".into()
            },
        )
    }

    pub(crate) fn navigation_route(
        &mut self,
        plan: Option<&meridian_core::navigation::RoutePlan>,
    ) -> Result<String, String> {
        self.require_profile()?;
        if !self.playing {
            return Err("No active commander to set a route".into());
        }
        let tick = self.world.snapshot().tick;
        let prepared = self
            .world
            .prepare_navigation_route(plan, tick)
            .map_err(|e| e.to_string())?;
        let published = self
            .store
            .as_ref()
            .ok_or("No profile storage")?
            .save(prepared.bytes(), MAX_SAVE_FILE_BYTES)
            .map_err(|error| format!("Navigation change could not be saved: {error}"))?;
        prepared.commit();
        self.has_save = true;
        self.session.invalidate();
        let message = if plan.is_some() {
            "Route saved. Check the next leg before launching."
        } else {
            "Navigation route cleared."
        };
        // Publication happens before the optional directory sync warning.
        Ok(publication_message(published, message.into()).unwrap_or_else(|warning| warning))
    }

    pub fn save(&mut self) -> Result<String, String> {
        self.save_with_limits(MAX_SAVE_FILE_BYTES, MAX_SOLAR_HISTORY_BYTES)
    }

    fn save_with_limits(
        &mut self,
        file_limit: usize,
        solar_limit: usize,
    ) -> Result<String, String> {
        self.require_profile()?;
        if !self.playing {
            return Err("No active commander to save".into());
        }
        if self.world.solar_save_limit_reached(solar_limit) {
            return Err(
                "Solar save history is full. Flight continues; the previous save is retained."
                    .into(),
            );
        }
        let bytes = if self.is_medusa_preview() {
            self.world.medusa_preview_save_bytes()
        } else {
            self.world.save_bytes()
        }
        .map_err(|e| e.to_string())?;
        let committed = self
            .store
            .as_ref()
            .ok_or("Internal validation has no profile storage")?
            .save(&bytes, file_limit)
            .map_err(|e| format!("Save failed; previous file retained: {e}"))?;
        self.has_save = true;
        let saved_message = if self.is_medusa_preview() {
            "Medusa preview saved"
        } else {
            "Commander saved"
        };
        match committed {
            #[cfg(unix)]
            SaveCommit::DirectorySynced => Ok(saved_message.into()),
            SaveCommit::Published {
                directory_sync_error: None,
            } => Ok(saved_message.into()),
            SaveCommit::Published {
                directory_sync_error: Some(error),
            } => Err(format!(
                "New save is written, but directory synchronization failed: {error}"
            )),
        }
    }

    pub fn prepare_quit(&mut self) -> Result<(), String> {
        self.prepare_quit_with_limits(MAX_SAVE_FILE_BYTES, MAX_SOLAR_HISTORY_BYTES)
    }

    pub(crate) fn prepare_quit_with_limits(
        &mut self,
        file_limit: usize,
        solar_limit: usize,
    ) -> Result<(), String> {
        if self.is_internal_validation() {
            return Ok(());
        }
        if self.playing {
            if self
                .world
                .combat_snapshot()
                .is_some_and(|combat| combat.player.destroyed)
            {
                return Err("Commander destroyed; normal Quit retains the previous save. Ctrl+S explicitly saves terminal state.".into());
            }
            self.save_with_limits(file_limit, solar_limit)?;
        }
        Ok(())
    }

    pub fn lines(&self, active: bool, notice: Option<&str>) -> Vec<String> {
        if let Some(fit) = self.world.medusa_preview_fit() {
            let state = self.world.snapshot();
            let mut lines = vec![
                "SH171 MEDUSA | ISOLATED PREVIEW / NOT A QUEST REWARD".into(),
                format!(
                    "{:?} | SPEED {:.2} / 50.30 | TICK {} | {}",
                    state.mode,
                    state.speed,
                    state.tick,
                    if active { "RUNNING" } else { "PAUSED" }
                ),
                format!(
                    "CARGO {} / {} t | CABINS {} / 4 | EQUIPMENT {} / 13 | UTILITY {} / 4",
                    fit.cargo_used_tonnes(),
                    fit.cargo_capacity_tonnes(),
                    fit.cabins,
                    fit.equipment_used(),
                    fit.utility_used()
                ),
                "L launch | W/S throttle | A/D yaw | arrows pitch | Q/E roll | Space brake".into(),
                "Docked: B cargo expansion | [ / ] cabin count".into(),
                "Ctrl+S save | Ctrl+R continue | Ctrl+Enter fullscreen | P pause | Esc quit".into(),
            ];
            if let Some(notice) = notice {
                lines.push(notice.into());
            }
            return lines;
        }
        if self.is_internal_validation() {
            let mut lines = vec![
                "INTERNAL MULE VALIDATION | NO COMMANDER / NO SAVE".into(),
                "P RUN / PAUSE | . ONE WORLD TICK WHEN PAUSED | ESC / Q QUIT".into(),
            ];
            if let Some(frame) = self.world.mule_actor_snapshot() {
                lines.push(format!(
                    "SH001 | WORLD TICK {} | GENERATION {} | {}",
                    frame.world_tick(),
                    frame.generation(),
                    if active { "RUNNING" } else { "PAUSED" }
                ));
                lines.push(format!(
                    "MULE PHASE {:?} | SPEED {:.2}",
                    frame.actor().phase,
                    frame.actor().speed_units
                ));
                if let Some(refusal) = frame.motion_refusal() {
                    lines.push(format!("WORLD MOTION REFUSED: {refusal:?}"));
                }
            }
            if let Some(notice) = notice {
                lines.push(notice.into());
            }
            return lines;
        }
        if self.playing {
            return self.session.lines(&self.world, active, notice);
        }
        vec![
            "MERIDIAN".into(),
            "C CONTINUE | N NEW COMMANDER | H / ? HELP".into(),
            if self.has_save {
                "AN EXISTING SAVE IS RETAINED UNTIL AN EXPLICIT NEW GAME IS SAVED".into()
            } else {
                "NO SAVED COMMANDER IN THIS SLOT - PRESS N TO BEGIN".into()
            },
            if self.new_armed {
                "PRESS N AGAIN TO CONFIRM A NEW COMMANDER; C KEEPS AND CONTINUES THE SAVE".into()
            } else {
                "CLICK INSIDE THE WINDOW TO FOCUS THE CONTROLS".into()
            },
            notice.unwrap_or("H / ? OPENS CONTEXT HELP").into(),
        ]
    }
}

pub fn directory_from_args(args: impl Iterator<Item = std::ffi::OsString>) -> io::Result<PathBuf> {
    let mut args = args;
    if let Some(flag) = args.next() {
        if flag != "--save-dir" {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected --save-dir PATH",
            ));
        }
        let path = args.next().filter(|p| !p.is_empty()).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "--save-dir needs a path")
        })?;
        if args.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unexpected additional argument",
            ));
        }
        return Ok(path.into());
    }
    default_directory()
}

#[cfg(target_os = "windows")]
fn default_directory() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| {
            PathBuf::from(p)
                .join("Meridian Traffic Development")
                .join("saves")
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "LOCALAPPDATA is unavailable; use --save-dir PATH",
            )
        })
}
#[cfg(target_os = "macos")]
fn default_directory() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(|p| {
            PathBuf::from(p).join("Library/Application Support/Meridian Traffic Development/saves")
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Home directory is unavailable; use --save-dir PATH",
            )
        })
}
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn default_directory() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("XDG_DATA_HOME").filter(|p| !p.is_empty()) {
        let path = PathBuf::from(path);
        if path.is_absolute() {
            return Ok(path.join("meridian-traffic-development/saves"));
        }
    }
    std::env::var_os("HOME")
        .map(|p| PathBuf::from(p).join(".local/share/meridian-traffic-development/saves"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Home directory is unavailable; use --save-dir PATH",
            )
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use meridian_core::{
        FlightInput, FlightMode,
        navigation::{BASIC_SPOOL_TICKS, DockOrigin, SystemId},
    };
    use std::{
        collections::hash_map::RandomState,
        fs,
        hash::{BuildHasher, Hasher},
        path::Path,
        process::Command,
    };
    pub(crate) struct TestDirectory(pub(crate) PathBuf);
    impl TestDirectory {
        pub(crate) fn new() -> Self {
            let nonce = RandomState::new().build_hasher().finish();
            let path = std::env::temp_dir().join(format!(
                "meridian-profile-test-{}-{nonce:016x}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap_or_else(|e| panic!("{e}"));
            Self(path)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    pub(crate) fn open(path: &Path) -> Profile {
        Profile::open(path.to_path_buf()).unwrap_or_else(|e| panic!("{e}"))
    }
    pub(super) fn action(profile: &mut Profile, value: Action) {
        profile.command(value).unwrap_or_else(|e| panic!("{e}"));
    }
    pub(crate) fn solar_history_profile(directory: &TestDirectory) -> Profile {
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(18310)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        action(&mut profile, Action::Launch);
        let step = |profile: &mut Profile, input| {
            profile.world.step(input).unwrap_or_else(|e| panic!("{e}"));
        };
        step(&mut profile, FlightInput::default());
        let sun = profile
            .world
            .celestial_snapshot()
            .unwrap_or_else(|| panic!("sun"))
            .sun;
        let target = [
            sun.position.x as f32,
            sun.position.y as f32,
            sun.position.z as f32,
        ];
        let local = |world: &World| {
            let frame = world.snapshot();
            let delta = core::array::from_fn(|i| target[i] - frame.position[i]);
            crate::mesh::rotate_inverse(frame.orientation, delta)
        };
        let [x, _, z] = local(&profile.world);
        let yaw = x.atan2(z);
        let count = (yaw.abs() / (0.65 / 60.0)).ceil() as u16;
        for _ in 0..count {
            step(
                &mut profile,
                FlightInput {
                    yaw: yaw / (0.65 / 60.0) / f32::from(count),
                    ..FlightInput::default()
                },
            );
        }
        let [x, y, z] = local(&profile.world);
        let pitch = y.atan2(x.hypot(z));
        let count = (pitch.abs() / (0.7 / 60.0)).ceil() as u16;
        for _ in 0..count {
            step(
                &mut profile,
                FlightInput {
                    pitch: pitch / (0.7 / 60.0) / f32::from(count),
                    ..FlightInput::default()
                },
            );
        }
        let ratio = |world: &World| {
            world
                .snapshot()
                .position
                .into_iter()
                .zip(target)
                .map(|(a, b)| f64::from(a - b).powi(2))
                .sum::<f64>()
                .sqrt()
                / sun.radius
        };
        for _ in 0..6000 {
            if ratio(&profile.world) <= 4.0 {
                break;
            }
            step(
                &mut profile,
                FlightInput {
                    throttle: 1.0,
                    ..FlightInput::default()
                },
            );
        }
        assert!(ratio(&profile.world) <= 4.0);
        for _ in 0..300 {
            if profile.world.snapshot().speed == 0.0 {
                break;
            }
            step(
                &mut profile,
                FlightInput {
                    brake: true,
                    ..FlightInput::default()
                },
            );
        }
        for i in 0..720 {
            step(
                &mut profile,
                FlightInput {
                    yaw: if i % 2 == 0 { 0.1 } else { -0.1 },
                    ..FlightInput::default()
                },
            );
        }
        profile
    }
    #[test]
    fn chunked_solar_profile_publishes_atomically_and_refuses_small_or_failed_writer() {
        let directory = TestDirectory::new();
        let mut profile = solar_history_profile(&directory);
        let before = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        assert!(before.len() > meridian_core::save::MAX_SAVE_BYTES);
        profile.save().unwrap_or_else(|e| panic!("{e}"));
        let path = directory.0.join("commander.meridian");
        assert_eq!(fs::read(&path).unwrap_or_else(|e| panic!("{e}")), before);
        profile
            .world
            .step(FlightInput {
                yaw: 0.2,
                ..FlightInput::default()
            })
            .unwrap_or_else(|e| panic!("{e}"));
        let current = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        assert!(
            profile
                .save_with_limits(meridian_core::save::MAX_SAVE_BYTES, MAX_SOLAR_HISTORY_BYTES)
                .is_err()
        );
        assert!(
            profile
                .prepare_quit_with_limits(
                    meridian_core::save::MAX_SAVE_BYTES,
                    MAX_SOLAR_HISTORY_BYTES
                )
                .is_err()
        );
        assert!(
            !profile
                .world
                .solar_save_limit_reached(MAX_SOLAR_HISTORY_BYTES)
        );
        assert!(profile.world.solar_save_limit_reached(1));
        let failure = profile
            .save_with_limits(MAX_SAVE_FILE_BYTES, 1)
            .err()
            .unwrap_or_else(|| panic!("solar limit admitted save"));
        assert!(failure.contains("Solar save history is full"));
        assert_eq!(
            profile.prepare_quit_with_limits(MAX_SAVE_FILE_BYTES, 1),
            Err(failure)
        );
        assert!(profile.playing());
        assert_eq!(fs::read(&path).unwrap_or_else(|e| panic!("{e}")), before);
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            current
        );
        let previous = World::from_save_bytes(&before).unwrap_or_else(|e| panic!("{e}"));
        assert!(previous.snapshot().tick < profile.world.snapshot().tick);
        let backup = directory.0.join("previous-save");
        fs::rename(&path, &backup).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir(&path).unwrap_or_else(|e| panic!("{e}"));
        assert!(profile.save().is_err());
        assert!(profile.prepare_quit().is_err());
        assert!(profile.playing());
        assert_eq!(fs::read(&backup).unwrap_or_else(|e| panic!("{e}")), before);
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            current
        );
        fs::remove_dir(&path).unwrap_or_else(|e| panic!("{e}"));
        fs::rename(&backup, &path).unwrap_or_else(|e| panic!("{e}"));
        profile.save().unwrap_or_else(|e| panic!("{e}"));
        let disk = fs::read(&path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(disk, current);
        let restored = World::from_save_bytes(&disk).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(restored.snapshot(), profile.world.snapshot());
        assert_eq!(restored.solar_snapshot(), profile.world.solar_snapshot());
        assert_eq!(restored.commander_id(), profile.world.commander_id());
        drop(profile);
        let mut reopened = open(&directory.0);
        reopened.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(reopened.world.snapshot(), restored.snapshot());
        assert_eq!(reopened.world.solar_snapshot(), restored.solar_snapshot());
    }
    fn travel(profile: &mut Profile) {
        action(profile, Action::Launch);
        profile
            .world
            .step(FlightInput::default())
            .unwrap_or_else(|e| panic!("{e}"));
        action(profile, Action::Jump);
        for _ in 0..BASIC_SPOOL_TICKS {
            profile
                .world
                .step(FlightInput::default())
                .unwrap_or_else(|e| panic!("{e}"));
        }
        for _ in 0..9000 {
            let state = profile.world.snapshot();
            if state.mode == FlightMode::Docked {
                break;
            }
            let speed = if state.position[2] > 2500.0 {
                34.3
            } else {
                4.0
            };
            profile
                .world
                .step(FlightInput {
                    throttle: ((speed - state.speed) / (9.1 / 60.0)).clamp(-1.0, 1.0),
                    ..FlightInput::default()
                })
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert_eq!(
            profile.world.current_dock_context().map(|d| d.origin()),
            Some(DockOrigin::PhysicalEntry)
        );
        assert_eq!(
            profile.world.snapshot().navigation.map(|n| n.system),
            Some(SystemId::RENAS)
        );
    }
    #[test]
    fn missile_cold_continue_child() {
        let Some(path) = std::env::var_os("MERIDIAN_MISSILE_TEST_SLOT") else {
            return;
        };
        let directory = Path::new(&path);
        let before =
            fs::read(directory.join("commander.meridian")).unwrap_or_else(|e| panic!("{e}"));
        let expected = fs::read(directory.join("expected-after-tick.meridian"))
            .unwrap_or_else(|e| panic!("{e}"));
        let mut profile = open(directory);
        profile.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        // Continue intentionally invalidates prior UI reviews. The whole encoded
        // state must match the public loader's one transition, not the old file.
        let continued_before = World::from_save_bytes(&before)
            .unwrap_or_else(|e| panic!("{e}"))
            .save_bytes()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            continued_before
        );
        assert_eq!(
            fs::read(directory.join("commander.meridian")).unwrap_or_else(|e| panic!("{e}")),
            before
        );
        assert!(profile.world.mission_snapshot().is_some_and(|m| m.paused));
        let missiles = profile
            .world
            .missile_snapshot()
            .unwrap_or_else(|| panic!("missing missiles"));
        assert_eq!(missiles.rounds.iter().flatten().count(), 2);
        assert_eq!(
            missiles
                .projectiles
                .iter()
                .flatten()
                .filter(|p| p.ended.is_none())
                .count(),
            1
        );
        let expected = World::from_save_bytes(&expected)
            .unwrap_or_else(|e| panic!("{e}"))
            .save_bytes()
            .unwrap_or_else(|e| panic!("{e}"));
        profile
            .world
            .request_pause(false, profile.world.snapshot().tick)
            .unwrap_or_else(|e| panic!("{e}"));
        profile
            .world
            .step(Default::default())
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            expected
        );
        profile.prepare_quit().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            fs::read(directory.join("commander.meridian")).unwrap_or_else(|e| panic!("{e}")),
            expected
        );
    }

    #[test]
    fn real_process_preserves_paused_live_missile_and_resumes_like_uninterrupted_world() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(9610)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        action(&mut profile, Action::ReviewPractice);
        action(&mut profile, Action::Confirm);
        action(&mut profile, Action::Launch);
        profile
            .world
            .step(Default::default())
            .unwrap_or_else(|e| panic!("{e}"));
        action(&mut profile, Action::CycleMissileLock);
        action(&mut profile, Action::ToggleMissileArm);
        action(&mut profile, Action::FireMissile);
        for _ in 0..6 {
            profile
                .world
                .step(Default::default())
                .unwrap_or_else(|e| panic!("{e}"));
        }
        profile
            .world
            .request_pause(true, profile.world.snapshot().tick)
            .unwrap_or_else(|e| panic!("{e}"));
        let origin = profile
            .world
            .missile_snapshot()
            .unwrap_or_else(|| panic!("missing missiles"));
        profile.prepare_quit().unwrap_or_else(|e| panic!("{e}"));
        profile
            .world
            .request_pause(false, profile.world.snapshot().tick)
            .unwrap_or_else(|e| panic!("{e}"));
        profile
            .world
            .step(Default::default())
            .unwrap_or_else(|e| panic!("{e}"));
        let expected = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        fs::write(directory.0.join("expected-after-tick.meridian"), &expected)
            .unwrap_or_else(|e| panic!("{e}"));
        let expected_missiles = profile.world.missile_snapshot();
        let expected_practice = profile.world.practice_snapshot();
        let expected_combat = profile.world.combat_snapshot();
        let expected_flight = profile.world.snapshot();
        let expected_mission = profile.world.mission_snapshot();
        let continued_expected = World::from_save_bytes(&expected)
            .unwrap_or_else(|e| panic!("{e}"))
            .save_bytes()
            .unwrap_or_else(|e| panic!("{e}"));
        drop(profile);
        let executable = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
        let status = Command::new(executable)
            .args([
                "--exact",
                "profile::tests::missile_cold_continue_child",
                "--nocapture",
            ])
            .env("MERIDIAN_MISSILE_TEST_SLOT", &directory.0)
            .status()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(status.success());
        assert_eq!(
            fs::read(directory.0.join("commander.meridian")).unwrap_or_else(|e| panic!("{e}")),
            continued_expected
        );
        let mut cold = open(&directory.0);
        cold.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        // These expectations come directly from the uninterrupted producer,
        // independently of the public-loader byte comparison in the child.
        assert_eq!(cold.world.missile_snapshot(), expected_missiles);
        assert_eq!(cold.world.practice_snapshot(), expected_practice);
        assert_eq!(cold.world.combat_snapshot(), expected_combat);
        assert_eq!(cold.world.snapshot(), expected_flight);
        assert_eq!(cold.world.mission_snapshot(), expected_mission);
        let continued = cold
            .world
            .missile_snapshot()
            .unwrap_or_else(|| panic!("missing missiles"));
        assert_eq!(continued.rounds, origin.rounds);
        assert_eq!(
            continued.projectiles.map(|p| p.map(|p| p.origin)),
            origin.projectiles.map(|p| p.map(|p| p.origin))
        );
    }

    #[test]
    fn cold_continue_child() {
        // Normal test discovery does no work; only the parent's explicit fresh child opens its slot.
        let Some(path) = std::env::var_os("MERIDIAN_PROFILE_TEST_SLOT") else {
            return;
        };
        let mut profile = open(Path::new(&path));
        profile.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            profile
                .world
                .mission_snapshot()
                .map(|m| m.freight.held_tonnes),
            Some(1)
        );
        assert_eq!(profile.world.credits_tenths(), Some(7182));
        assert!(profile.world.active_freight_job().is_some());
        action(&mut profile, Action::Contact);
        action(&mut profile, Action::Review);
        action(&mut profile, Action::Confirm);
        assert_eq!(profile.world.credits_tenths(), Some(14482));
        assert!(
            profile
                .world
                .mission_snapshot()
                .and_then(|m| m.freight.clue)
                .is_some()
        );
        profile.prepare_quit().unwrap_or_else(|e| panic!("{e}"));
    }
    #[test]
    fn real_process_cold_continue_completes_eighth_unit_once_and_survives_another_continue() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(!profile.playing());
        assert!(profile.save().is_err());
        assert!(profile.command(Action::Contact).is_err());
        assert!(
            profile
                .new_commander(9301)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        action(&mut profile, Action::BuySelected);
        action(&mut profile, Action::SellSelected);
        for value in [Action::Contact, Action::Review, Action::Confirm] {
            action(&mut profile, value);
        }
        travel(&mut profile);
        action(&mut profile, Action::Contact);
        for _ in 0..7 {
            action(&mut profile, Action::Review);
            action(&mut profile, Action::Confirm);
        }
        profile.save().unwrap_or_else(|e| panic!("{e}"));
        drop(profile);
        let executable = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
        let status = Command::new(executable)
            .args([
                "--exact",
                "profile::tests::cold_continue_child",
                "--nocapture",
            ])
            .env("MERIDIAN_PROFILE_TEST_SLOT", &directory.0)
            .status()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(status.success());
        let mut continued = open(&directory.0);
        continued.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(continued.world.credits_tenths(), Some(14482));
        assert_eq!(
            continued
                .world
                .mission_snapshot()
                .map(|m| (m.freight.held_tonnes, m.freight.completed_jobs)),
            Some((0, 1))
        );
        action(&mut continued, Action::Contact);
        assert!(continued.command(Action::Review).is_err());
        assert!(continued.command(Action::Confirm).is_err());
        assert_eq!(continued.world.credits_tenths(), Some(14482));
    }
    #[test]
    fn corrupt_continue_refuses_without_fallback_and_new_game_needs_explicit_confirmation() {
        let directory = TestDirectory::new();
        let save = directory.0.join("commander.meridian");
        fs::write(&save, b"bad save").unwrap_or_else(|e| panic!("{e}"));
        let mut profile = open(&directory.0);
        let before = profile.world.snapshot();
        assert!(profile.continue_saved().is_err());
        assert_eq!(profile.world.snapshot(), before);
        assert!(!profile.playing());
        assert!(
            !profile
                .new_commander(9401)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        assert_eq!(profile.world.snapshot(), before);
        assert!(
            profile
                .new_commander(9401)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        assert_eq!(
            fs::read(&save).unwrap_or_else(|e| panic!("{e}")),
            b"bad save"
        );
        profile.save().unwrap_or_else(|e| panic!("{e}"));
        let prior = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        fs::write(&save, b"damaged replacement").unwrap_or_else(|e| panic!("{e}"));
        assert!(profile.continue_saved().is_err());
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            prior
        );
        assert_eq!(
            fs::read(&save).unwrap_or_else(|e| panic!("{e}")),
            b"damaged replacement"
        );
    }
    #[test]
    fn older_formats_refuse_from_title_and_live_reload_without_disk_replacement() {
        let fixtures: [&[u8]; 2] = [
            include_bytes!("../../meridian-core/tests/fixtures/qualified-v15-npc-flight.bin"),
            include_bytes!("../../meridian-core/tests/fixtures/pr44-v16-m02-purchases.bin"),
        ];
        for bytes in fixtures {
            let directory = TestDirectory::new();
            let destination = directory.0.join("commander.meridian");
            fs::write(&destination, bytes).unwrap_or_else(|e| panic!("{e}"));
            let mut profile = open(&directory.0);
            let opening = profile.world.snapshot();
            let error = profile
                .continue_saved()
                .err()
                .unwrap_or_else(|| panic!("an unsupported save was accepted"));
            assert!(error.contains("Unsupported commander save format"));
            assert!(error.contains("format 17"));
            assert!(!profile.playing());
            assert_eq!(profile.world.snapshot(), opening);
            assert_eq!(
                fs::read(&destination).unwrap_or_else(|e| panic!("{e}")),
                bytes
            );
            profile.prepare_quit().unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(
                fs::read(&destination).unwrap_or_else(|e| panic!("{e}")),
                bytes
            );

            assert!(
                !profile
                    .new_commander(15910)
                    .unwrap_or_else(|e| panic!("{e}"))
            );
            assert!(
                profile
                    .new_commander(15910)
                    .unwrap_or_else(|e| panic!("{e}"))
            );
            let before = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
            assert!(
                profile
                    .continue_saved()
                    .err()
                    .unwrap_or_else(|| panic!("an unsupported save was accepted"))
                    .contains("format 17")
            );
            assert!(profile.playing());
            assert_eq!(
                profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
                before
            );
            assert_eq!(
                fs::read(&destination).unwrap_or_else(|e| panic!("{e}")),
                bytes
            );
        }
    }

    #[test]
    fn failed_quit_save_cannot_claim_exit_ready_or_change_the_live_world() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(profile.prepare_quit().is_ok());
        assert!(
            profile
                .new_commander(9501)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        let before = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        let destination = directory.0.join("commander.meridian");
        fs::create_dir(&destination).unwrap_or_else(|e| panic!("{e}"));
        fs::write(destination.join("sentinel"), b"retain").unwrap_or_else(|e| panic!("{e}"));
        assert!(profile.prepare_quit().is_err());
        assert!(profile.playing());
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            before
        );
        assert_eq!(
            fs::read(destination.join("sentinel")).unwrap_or_else(|e| panic!("{e}")),
            b"retain"
        );
    }
    #[test]
    fn practice_confirmation_publishes_after_docked_ticks_and_survives_cold_continue() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(9502)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        action(&mut profile, Action::ReviewPractice);
        action(&mut profile, Action::Back);
        assert!(profile.command(Action::Confirm).is_err());
        assert!(!directory.0.join("commander.meridian").exists());

        action(&mut profile, Action::ReviewPractice);
        profile
            .world
            .step(Default::default())
            .unwrap_or_else(|e| panic!("{e}"));
        action(&mut profile, Action::Confirm);
        assert_eq!(
            profile
                .world
                .practice_snapshot()
                .unwrap_or_else(|| panic!("no practice snapshot"))
                .status,
            meridian_core::PracticeStatus::Consented
        );
        let bytes = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            fs::read(directory.0.join("commander.meridian")).unwrap_or_else(|e| panic!("{e}")),
            bytes
        );
        drop(profile);
        let mut cold = open(&directory.0);
        cold.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            cold.world
                .practice_snapshot()
                .unwrap_or_else(|| panic!("no practice snapshot"))
                .status,
            meridian_core::PracticeStatus::Consented
        );
        assert!(cold.command(Action::ReviewPractice).is_err());
    }

    #[test]
    fn ordinary_field_relief_desk_publishes_once_and_rolls_back_failed_custody_changes() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(19407)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        let review = profile
            .world
            .review_field_relief_desk()
            .unwrap_or_else(|e| panic!("{e}"));
        let cash = profile.world.credits_tenths();
        profile
            .field_relief(review.clone())
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(profile.field_relief(review).is_err());
        let held = profile
            .world
            .held_relief_materials()
            .unwrap_or_else(|| panic!("missing issued materials"));
        drop(profile);
        let mut cold = open(&directory.0);
        cold.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cold.world.held_relief_materials(), Some(held));
        let review = cold
            .world
            .review_field_relief_desk()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(review.action, meridian_core::ReliefAction::Return);
        let destination = directory.0.join("commander.meridian");
        let before_live = cold.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        let before_disk = fs::read(&destination).unwrap_or_else(|e| panic!("{e}"));
        let retained = directory.0.join("retained");
        fs::rename(&destination, &retained).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir(&destination).unwrap_or_else(|e| panic!("{e}"));
        assert!(cold.field_relief(review.clone()).is_err());
        assert_eq!(cold.world.held_relief_materials(), Some(held));
        assert_eq!(
            cold.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            before_live
        );
        assert_eq!(
            fs::read(&retained).unwrap_or_else(|e| panic!("{e}")),
            before_disk
        );
        fs::remove_dir(&destination).unwrap_or_else(|e| panic!("{e}"));
        fs::rename(retained, destination).unwrap_or_else(|e| panic!("{e}"));
        cold.field_relief(review).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cold.world.held_relief_materials(), None);
        assert_eq!(cash, cold.world.credits_tenths());
        let second = cold
            .world
            .review_field_relief_desk()
            .unwrap_or_else(|e| panic!("{e}"));
        cold.field_relief(second).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            cold.world
                .held_relief_materials()
                .is_some_and(|units| units.iter().all(|u| !held.contains(u)))
        );
        let second_return = cold
            .world
            .review_field_relief_desk()
            .unwrap_or_else(|e| panic!("{e}"));
        cold.field_relief(second_return)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(cold.world.review_field_relief_desk().is_err());
        assert!(!cold.world.field_relief_completed());
    }

    #[test]
    fn practice_publication_failure_preserves_the_live_world_and_does_not_consent() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(9503)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        profile.save().unwrap_or_else(|e| panic!("{e}"));
        let destination = directory.0.join("commander.meridian");
        let previous_slot = directory.0.join("previous-slot");
        fs::rename(&destination, &previous_slot).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir(&destination).unwrap_or_else(|e| panic!("{e}"));
        let before = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        action(&mut profile, Action::ReviewPractice);
        assert!(profile.command(Action::Confirm).is_err());
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            before
        );
        assert_eq!(
            fs::read(previous_slot).unwrap_or_else(|e| panic!("{e}")),
            before
        );
        assert!(profile.command(Action::Confirm).is_err());
        assert!(profile.command(Action::ReviewPractice).is_ok());
    }

    #[test]
    fn practice_closure_write_failure_preserves_open_attempt_and_prior_slot() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(9505)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        action(&mut profile, Action::ReviewPractice);
        action(&mut profile, Action::Confirm);
        let before = profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"));
        action(&mut profile, Action::ReviewPracticeClosure);
        action(&mut profile, Action::Back);
        assert!(profile.command(Action::Confirm).is_err());
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            before
        );
        let destination = directory.0.join("commander.meridian");
        let retained = directory.0.join("retained-valid-slot");
        fs::rename(&destination, &retained).unwrap_or_else(|e| panic!("{e}"));
        fs::create_dir(&destination).unwrap_or_else(|e| panic!("{e}"));
        fs::write(destination.join("sentinel"), b"retain").unwrap_or_else(|e| panic!("{e}"));
        action(&mut profile, Action::ReviewPracticeClosure);
        assert!(profile.command(Action::Confirm).is_err());
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            before
        );
        assert_eq!(fs::read(retained).unwrap_or_else(|e| panic!("{e}")), before);
        assert_eq!(
            fs::read(destination.join("sentinel")).unwrap_or_else(|e| panic!("{e}")),
            b"retain"
        );
        assert!(profile.command(Action::Confirm).is_err());
        assert!(profile.command(Action::ReviewPractice).is_err());
        assert!(profile.command(Action::ReviewPracticeClosure).is_ok());
    }

    #[test]
    fn practice_lifecycle_cold_child() {
        let Some(path) = std::env::var_os("MERIDIAN_PRACTICE_LIFECYCLE_SLOT") else {
            return;
        };
        let directory = Path::new(&path);
        let mut profile = open(directory);
        profile.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        let ledger = profile
            .world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("no ledger"));
        assert_eq!(ledger.attempts.len(), 1);
        assert_eq!(ledger.active, None);
        assert_eq!(
            ledger.attempts[0].outcome,
            Some(meridian_core::PracticeOutcome::Abandoned)
        );
        assert_eq!(ledger.trace, None);
        assert!(profile.command(Action::ReviewPracticeReception).is_err());
        assert!(profile.command(Action::ReviewPracticeClosure).is_err());
        action(&mut profile, Action::ReviewPractice);
        action(&mut profile, Action::Confirm);
        let retry = profile
            .world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("no ledger"));
        assert_eq!(retry.attempts.len(), 2);
        assert_eq!(retry.attempts[0], ledger.attempts[0]);
        assert_ne!(retry.attempts[0].id, retry.attempts[1].id);
        assert_eq!(retry.active, Some(retry.attempts[1].id));
        assert_eq!(retry.trace, None);
        assert!(profile.command(Action::ReviewPractice).is_err());
        profile.prepare_quit().unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn actual_new_process_continues_closed_attempt_and_explicitly_saves_distinct_retry() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(9506)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        action(&mut profile, Action::ReviewPractice);
        action(&mut profile, Action::Confirm);
        let missiles = profile.world.missile_snapshot();
        let combat = profile.world.combat_snapshot();
        let credits = profile.world.credits_tenths();
        action(&mut profile, Action::ReviewPracticeClosure);
        action(&mut profile, Action::Confirm);
        let closed = profile
            .world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("no ledger"));
        let saved =
            fs::read(directory.0.join("commander.meridian")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            saved,
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}"))
        );
        assert_eq!(
            closed.attempts[0].outcome,
            Some(meridian_core::PracticeOutcome::Abandoned)
        );
        assert_eq!(closed.active, None);
        assert_eq!(profile.world.missile_snapshot(), missiles);
        assert_eq!(profile.world.combat_snapshot(), combat);
        assert_eq!(profile.world.credits_tenths(), credits);
        drop(profile);
        let status = Command::new(std::env::current_exe().unwrap_or_else(|e| panic!("{e}")))
            .args([
                "--exact",
                "profile::tests::practice_lifecycle_cold_child",
                "--nocapture",
            ])
            .env("MERIDIAN_PRACTICE_LIFECYCLE_SLOT", &directory.0)
            .status()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(status.success());
        let mut cold = open(&directory.0);
        cold.continue_saved().unwrap_or_else(|e| panic!("{e}"));
        let retry = cold
            .world
            .practice_ledger_snapshot()
            .unwrap_or_else(|| panic!("no ledger"));
        assert_eq!(retry.attempts.len(), 2);
        assert_eq!(retry.attempts[0], closed.attempts[0]);
        assert_eq!(retry.attempts[1].outcome, None);
        assert_eq!(retry.active, Some(retry.attempts[1].id));
        assert_eq!(retry.offers_remaining + 1, closed.offers_remaining);
        assert_eq!(retry.trace, None);
        assert_eq!(cold.world.missile_snapshot(), missiles);
        assert_eq!(cold.world.combat_snapshot(), combat);
        assert_eq!(cold.world.credits_tenths(), credits);
    }

    #[test]
    fn premature_reception_clears_consent_review_without_publishing() {
        let directory = TestDirectory::new();
        let mut profile = open(&directory.0);
        assert!(
            profile
                .new_commander(9504)
                .unwrap_or_else(|e| panic!("{e}"))
        );
        profile.save().unwrap_or_else(|e| panic!("{e}"));
        let destination = directory.0.join("commander.meridian");
        let before = fs::read(&destination).unwrap_or_else(|e| panic!("{e}"));

        action(&mut profile, Action::ReviewPractice);
        assert!(profile.command(Action::ReviewPracticeReception).is_err());
        assert!(profile.command(Action::Confirm).is_err());
        assert_eq!(
            fs::read(destination).unwrap_or_else(|e| panic!("{e}")),
            before
        );
        assert_eq!(
            profile.world.save_bytes().unwrap_or_else(|e| panic!("{e}")),
            before
        );
    }

    #[test]
    fn explicit_slot_arguments_are_exact_and_do_not_guess_on_invalid_input() {
        assert_eq!(
            directory_from_args(["--save-dir", "fixture-slot"].map(Into::into).into_iter())
                .unwrap_or_else(|e| panic!("{e}")),
            PathBuf::from("fixture-slot")
        );
        for args in [
            vec!["--save-dir"],
            vec!["--save-dir", ""],
            vec!["unknown"],
            vec!["--save-dir", "slot", "extra"],
        ] {
            assert!(directory_from_args(args.into_iter().map(Into::into)).is_err());
        }
    }
}

#[cfg(test)]
mod flight_lesson_tests;

fn publication_message(published: SaveCommit, message: String) -> Result<String, String> {
    match published {
        SaveCommit::Published {
            directory_sync_error: Some(error),
        } => Err(format!(
            "Transaction was written, but directory synchronization failed: {error}"
        )),
        _ => Ok(message),
    }
}

#[cfg(test)]
mod trade_lesson_tests;

#[cfg(test)]
#[path = "profile/ammunition_tests.rs"]
mod ammunition_tests;

#[cfg(test)]
#[path = "profile/traffic_tests.rs"]
mod traffic_tests;

#[cfg(test)]
mod medusa_preview_tests;
