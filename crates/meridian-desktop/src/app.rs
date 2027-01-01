mod audio;
mod emp;
mod expedition;
mod flight_routes;
mod manual_work;
mod mission_manager;
pub(crate) use manual_work::FlightTrigger;
#[cfg(feature = "medusa-contact-validation")]
mod medusa_validation;
mod mule_presentation;
mod mule_validation;
mod occupied_cut;
mod target_computer;
use std::{
    collections::{HashSet, hash_map::RandomState},
    error::Error,
    hash::{BuildHasher, Hasher},
    io::Write,
    sync::Arc,
    time::Instant,
};
use target_computer::ScannerCycle;

use meridian_core::{
    FlightInput, FlightMode, FlightView, MotionRefusal, OrdinaryWeapon, PulseContact, PulseShot,
    StepError, World,
};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, ModifiersState, PhysicalKey},
    window::{Fullscreen, Window, WindowId},
};

use crate::audio::host::DesktopAudio;
use crate::clock::FixedClock;
use crate::hud::cockpit::notice::Placement;
use crate::profile::Profile;
use crate::renderer::{HudScene, Presentation, Renderer, SceneEffects, StationScene};
use crate::session::Action;
use crate::{asteroid_render, authored_hull::AuthoredHulls, docked::Docked, docked_screens as ui};

// Ephemeral profile IDs are allocated by the host, never by the deterministic core.
fn fresh_profile_seed() -> u64 {
    loop {
        let seed = RandomState::new().build_hasher().finish();
        if seed != 0 && seed <= u64::MAX - 10 {
            return seed;
        }
    }
}

// A catch-up frame must retain a contact reported before a later clear tick.
fn player_destroyed(world: &World) -> bool {
    world
        .combat_snapshot()
        .is_some_and(|combat| combat.player.destroyed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FireIntent {
    Idle,
    Contextual,
    Weapon { item: u64, view: FlightView },
    ManualWork(meridian_core::equipment::WorkTargetId),
    FrontMiningCombat(u64),
}

fn fire_key(code: KeyCode) -> bool {
    matches!(code, KeyCode::Space | KeyCode::KeyZ)
}

fn emp_key(code: KeyCode) -> bool {
    matches!(code, KeyCode::KeyE | KeyCode::KeyU)
}

fn front_mining_item(world: &World) -> Option<u64> {
    if world.selected_laser_view() != FlightView::Front {
        return None;
    }
    world
        .selected_laser_snapshot()
        .filter(|laser| laser.weapon == OrdinaryWeapon::FrontMiningLaser)
        .map(|laser| laser.fitted_item_id)
}

fn local_flight(world: &World) -> bool {
    let state = world.snapshot();
    state.mode == FlightMode::Flight && state.navigation.is_none_or(|nav| nav.travel.is_none())
}

fn automatic_mining_selected(world: &World) -> bool {
    world.selected_work_target().is_some_and(|target| {
        matches!(
            target.id,
            meridian_core::equipment::WorkTargetId::Asteroid(_)
                | meridian_core::equipment::WorkTargetId::Ore(_)
        ) && !world.pilot_operates_selected_tool()
    })
}

impl FireIntent {
    fn uses_combat_override(self, world: &World) -> bool {
        matches!(self, Self::FrontMiningCombat(item) if local_flight(world)
            && front_mining_item(world) == Some(item)
            && !automatic_mining_selected(world))
    }

    fn cancel_unfitted_combat(&mut self, world: &World) {
        let valid = match *self {
            Self::FrontMiningCombat(_) => self.uses_combat_override(world),
            Self::Weapon { item, view } => {
                local_flight(world)
                    && !automatic_mining_selected(world)
                    && world.selected_laser_view() == view
                    && world
                        .selected_laser_snapshot()
                        .is_some_and(|laser| laser.fitted_item_id == item)
            }
            _ => true,
        };
        if !valid {
            *self = Self::Idle;
        }
    }
}

fn step_frame(
    world: &mut World,
    input: FlightInput,
    ticks: usize,
    fire: &mut FireIntent,
    pulse: &mut Option<PulseShot>,
    mining: &mut Option<asteroid_render::MiningVisual>,
    mut accepted_discharge: impl FnMut(),
) -> Result<Option<MotionRefusal>, StepError> {
    let mut refusal = None;
    for _ in 0..ticks {
        if player_destroyed(world) {
            *pulse = None;
            *mining = None;
            break;
        }
        fire.cancel_unfitted_combat(world);
        world.step(input)?;
        fire.cancel_unfitted_combat(world);
        let state = world.snapshot();
        refusal = state.motion_refusal.or(refusal);
        if player_destroyed(world) {
            *pulse = None;
            *mining = None;
            break;
        }
        if state.mode != FlightMode::Flight
            || state.navigation.is_some_and(|nav| nav.travel.is_some())
        {
            *pulse = None;
            *mining = None;
        } else if (matches!(
            fire,
            FireIntent::Weapon { .. } | FireIntent::FrontMiningCombat(_)
        ) || (*fire == FireIntent::Contextual
            && FlightTrigger::current(world) == FlightTrigger::MountedLaser))
            && occupied_cut::ready_target(world).is_none()
        {
            if *fire == FireIntent::Contextual
                && world.selected_laser_view() == FlightView::Front
                && let Ok(tool) = world.mining_tool_authority()
            {
                if let Ok(shot) = world.request_mining(tool, state.tick) {
                    *mining = Some(asteroid_render::MiningVisual {
                        opening: state,
                        shot,
                    });
                    accepted_discharge();
                } else if let Ok(shot) = world.request_fire_front_ore(state.tick) {
                    *pulse = Some(shot);
                    accepted_discharge();
                }
            } else if let Ok(shot) = world.request_fire_selected_laser(state.tick) {
                *pulse = Some(shot);
                accepted_discharge();
            }
        }
    }
    Ok(refusal)
}

struct PreparedPresentation {
    hud_lines: Vec<String>,
    docked_frame: Option<ui::Frame>,
}

/// Acknowledge only the actual requested, authenticated preview after a successful presentation.
fn take_studio_ready(
    pending: &mut Option<String>,
    authored: &AuthoredHulls,
    frame: Option<&ui::Frame>,
    presented: &Result<Presentation, String>,
) -> bool {
    let Some(id) = pending.as_ref() else {
        return false;
    };
    if !matches!(presented, Ok(Presentation::Presented))
        || !frame.is_some_and(|frame| {
            frame.screen == Some(ui::Screen::Showroom)
                && frame.models.last().is_some_and(|model| {
                    model.object.as_str() == id.as_str() && authored.visual_for(model).is_some()
                })
        })
    {
        return false;
    }
    *pending = None;
    true
}

// This shell owns the World synchronously. No gameplay mutation occurs in renderer code.
// Retain the frame-wide contact even when a later catch-up tick is clear.
#[derive(Debug, PartialEq, Eq)]
enum FrameAdvance {
    Continue(Option<MotionRefusal>),
    Fatal(StepError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuitRecovery {
    Resume,
    Discard,
}

#[derive(Debug, PartialEq, Eq)]
enum ConfirmedQuit {
    Save,
    KeepPreviousSave,
}

const DEFAULT_FLIGHT_WINDOW: [u32; 2] = [1280, 720];
pub(crate) const MIN_WINDOW_LOGICAL: [f64; 2] = [640.0, 360.0];
const DESTROYED_NOTICE: &str =
    "DESTROYED | Ctrl+R RESTORE | N NEW (CONFIRM) | Ctrl+S SAVE TERMINAL | ESC QUIT MENU";
const DESTROYED_QUIT_NOTICE: &str =
    "DESTROYED | Ctrl+R RESTORE | Ctrl+S SAVE TERMINAL | Q QUIT WITHOUT SAVE";

#[derive(Clone, Default, Debug, PartialEq, Eq)]
struct Notice {
    text: Option<String>,
    expires: Option<Instant>,
    missile: bool,
    urgent: bool,
}

impl Notice {
    fn set(&mut self, message: String) {
        self.text = Some(message);
        self.expires = Some(Instant::now() + std::time::Duration::from_secs(4));
        self.missile = false;
        self.urgent = false;
    }

    fn warn(&mut self, message: String) {
        self.set(message);
        self.urgent = true;
    }

    fn expire(&mut self, now: Instant) -> bool {
        if self.expires.is_some_and(|deadline| deadline <= now) {
            *self = Self::default();
            return true;
        }
        false
    }
}

struct App {
    game: Profile,
    authored_hulls: Arc<AuthoredHulls>,
    studio_ready: Option<String>,
    audio: Option<DesktopAudio>,
    validation_view: FlightView,
    target_details: Option<bool>,
    notice_placement: Placement,
    last_flight_notice: Option<String>,
    validation_timing: Option<mule_validation::FrameTiming>,
    #[cfg(feature = "medusa-contact-validation")]
    medusa_redraw_retry: Option<Instant>,
    celestial: crate::celestial::WorldAdapter,
    quit_confirmation: bool,
    weapon_only: bool,
    quit_failed: bool,
    terminal_redraw_pending: bool,
    renderer: Option<Renderer>,
    inspection: Option<crate::mcp::Inspector>,
    last_inspection: Option<Instant>,
    keys: HashSet<KeyCode>,
    held_fire_intent: FireIntent,
    replayed_fire_down: bool,
    paused: bool,
    help: Option<crate::help::Panel>,
    charter_reception: Option<meridian_core::CharterDeskReview>,
    charter_review: Option<meridian_core::CharterInquiryReview>,
    occupied_cut: Option<meridian_core::OccupiedCutReview>,
    expedition: Option<expedition::Desk>,
    manager: Option<mission_manager::Manager>,
    tracked: Option<mission_manager::Tracking>,
    flight_routes: Option<flight_routes::Planner>,
    xyzzy: Option<crate::xyzzy::Menu>,
    focused: bool,
    docked: Option<Docked>,
    commander_open: bool,
    contribution_review: Option<meridian_core::ContributionReview>,
    glass_review: Option<meridian_core::GlassReview>,
    venn_review: Option<meridian_core::GlassMeridianReview>,
    isolation_review: Option<meridian_core::IsolationReview>,
    pell_review: Option<meridian_core::PellReview>,
    extraction_review: Option<meridian_core::ExtractionReview>,
    survey_review: Option<meridian_core::SurveyReview>,
    modifiers: ModifiersState,
    cursor: [f64; 2],
    dragging: bool,
    wheel: f64,
    occluded: bool,
    last_frame: Instant,
    clock: FixedClock,
    error: Option<String>,
    notice: Notice,
    pulse: Option<PulseShot>,
    mining: Option<asteroid_render::MiningVisual>,
    missile_bodies: Vec<meridian_core::ProjectileSnapshot>,
}

impl App {
    fn new() -> Result<Self, Box<dyn Error>> {
        let mut app =
            Self::from_launch(mule_validation::Launch::parse(std::env::args_os().skip(1))?)?;
        app.open_audio();
        Ok(app)
    }
    fn from_launch(launch: mule_validation::Launch) -> Result<Self, Box<dyn Error>> {
        let view = launch.camera_view();
        let mut app = match launch {
            mule_validation::Launch::Profile(directory) => {
                Self::open_profile(directory, Arc::default())?
            }
            mule_validation::Launch::Authored {
                directory,
                packages,
                open_showroom,
            } => {
                // Reject every invalid/conflicting input before opening a profile or its save.
                let authored = Arc::new(AuthoredHulls::load(&packages)?);
                let mut app = Self::open_profile(directory, authored)?;
                if open_showroom {
                    if !app.has_berth() {
                        return Err("--open-authored-showroom requires a docked commander".into());
                    }
                    let mut menu = app.new_docked_menu()?;
                    menu.open_authored_showroom(&app.game.world)?;
                    app.docked = Some(menu);
                    app.studio_ready = Some(
                        app.authored_hulls
                            .inspection_record()
                            .ok_or("Missing isolated authored hull for Studio readiness")?
                            .id
                            .clone(),
                    );
                    // Initial presentation only; never simulate a key or change World state.
                    app.commander_open = false;
                }
                app
            }
            launch => Self::with_profile(launch.open()?),
        };
        app.validation_view = view;
        #[cfg(feature = "medusa-contact-validation")]
        if app.game.world.medusa_validation_frame().is_some() {
            app.paused = true;
        }
        Ok(app)
    }

    fn open_profile(
        directory: std::path::PathBuf,
        authored_hulls: Arc<AuthoredHulls>,
    ) -> Result<Self, Box<dyn Error>> {
        let (game, notice) = Profile::open_startup(directory, fresh_profile_seed())?;
        let mut app = Self::with_profile(game);
        app.authored_hulls = authored_hulls;
        app.commander_open = true;
        app.paused = app
            .game
            .world
            .mission_snapshot()
            .is_some_and(|mission| mission.paused);
        if let Some(notice) = notice {
            app.notice.set(notice);
        } else if player_destroyed(&app.game.world) {
            app.notice.set(DESTROYED_NOTICE.into());
        } else if let Some(first) = app.authored_hulls.records().next() {
            app.notice.set(format!(
                "Local hull loaded. At a station press 3, search {}.",
                first.id
            ));
        }
        Ok(app)
    }

    fn with_profile(game: Profile) -> Self {
        let internal = game.is_internal_validation();
        Self {
            game,
            authored_hulls: Arc::default(),
            studio_ready: None,
            audio: None,
            validation_view: FlightView::Front,
            target_details: None,
            notice_placement: Placement::default(),
            last_flight_notice: None,
            validation_timing: internal.then(mule_validation::FrameTiming::default),
            #[cfg(feature = "medusa-contact-validation")]
            medusa_redraw_retry: None,
            quit_confirmation: false,
            weapon_only: false,
            quit_failed: false,
            terminal_redraw_pending: false,
            celestial: crate::celestial::WorldAdapter::default(),
            renderer: None,
            inspection: None,
            last_inspection: None,
            keys: HashSet::new(),
            held_fire_intent: FireIntent::Contextual,
            replayed_fire_down: false,
            paused: internal,
            help: None,
            charter_review: None,
            charter_reception: None,
            occupied_cut: None,
            expedition: None,
            manager: None,
            tracked: None,
            flight_routes: None,
            xyzzy: None,
            focused: true,
            docked: None,
            contribution_review: None,
            commander_open: false,
            glass_review: None,
            venn_review: None,
            pell_review: None,
            isolation_review: None,
            extraction_review: None,
            survey_review: None,
            modifiers: ModifiersState::empty(),
            cursor: [0.0; 2],
            dragging: false,
            wheel: 0.0,
            occluded: false,
            last_frame: Instant::now(),
            clock: FixedClock::default(),
            error: None,
            notice: Notice::default(),
            pulse: None,
            mining: None,
            missile_bodies: Vec::with_capacity(crate::mesh::MAX_MISSILE_PROJECTILES),
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: impl ToString) {
        let message = error.to_string();
        eprintln!("Meridian: {message}");
        self.error = Some(message);
        self.shutdown_audio();
        event_loop.exit();
    }

    fn axis(&self, positive: KeyCode, negative: KeyCode) -> f32 {
        f32::from(u8::from(self.keys.contains(&positive)))
            - f32::from(u8::from(self.keys.contains(&negative)))
    }

    fn simulation_active(&self) -> bool {
        self.focused
            && !self.occluded
            && !self.paused
            && !self.commander_open
            && !self.modal_open()
            && self.game.playing()
            && !player_destroyed(&self.game.world)
    }

    fn terminal_cockpit_visible(&self) -> bool {
        self.game.playing()
            && !self.commander_open
            && !self.game.is_internal_validation()
            && player_destroyed(&self.game.world)
    }

    fn terminal_retry_needed(&self, zero_sized: bool) -> bool {
        self.terminal_redraw_pending
            && self.terminal_cockpit_visible()
            && !self.occluded
            && !zero_sized
    }
    fn record_terminal_presentation(&mut self, skipped: bool) {
        self.terminal_redraw_pending = self.terminal_cockpit_visible() && skipped;
    }

    fn timed_hud_notices(&self) -> bool {
        self.game.playing()
            && matches!(
                self.game.world.snapshot().mode,
                FlightMode::Docked | FlightMode::Flight
            )
            && !self.game.is_internal_validation()
            && !self.commander_open
            && !self.modal_open()
            && !self.quit_failed
            && !player_destroyed(&self.game.world)
    }

    fn expire_hud_notice(&mut self, now: Instant) -> bool {
        self.timed_hud_notices() && self.notice.expire(now)
    }

    fn modal_open(&self) -> bool {
        self.quit_confirmation
            || self.help.is_some()
            || self.xyzzy.is_some()
            || self.occupied_cut.is_some()
            || self.manager.is_some()
            || self.expedition.is_some()
            || self.flight_routes.is_some()
    }

    fn request_redraw(&self) {
        if let Some(renderer) = &self.renderer {
            renderer.window.request_redraw();
        }
    }

    fn clear_held_input(&mut self) {
        self.cancel_emp_input();
        if let Some(menu) = &mut self.docked {
            menu.cancel_queued_fit();
        }
        self.keys.clear();
        self.held_fire_intent = FireIntent::Contextual;
        self.dragging = false;
        self.wheel = 0.0;
        self.pulse = None;
        self.mining = None;
        self.last_frame = Instant::now();
        self.clock.reset();
    }

    fn help_panel(&self) -> crate::help::Panel {
        let mut panel = self.game_help_panel();
        panel.lines.push(self.audio_help_line());
        panel
    }

    fn game_help_panel(&self) -> crate::help::Panel {
        if let Some(menu) = &self.xyzzy {
            return menu.help();
        }
        if self.commander_open && self.game.playing() {
            return crate::help::Panel::commander(
                self.has_berth(),
                self.game.world.wayfarer_induction_offer(),
            );
        }
        if !self.game.playing() {
            return crate::help::Panel::title();
        }
        if self.menu_active()
            && let Some(menu) = &self.docked
        {
            return menu.help_panel();
        }
        let review = self.game.session.help_review();
        if self.game.world.snapshot().mode == FlightMode::Docked {
            crate::help::Panel::docked(review)
        } else {
            let world = &self.game.world;
            let facing = world.selected_laser_view();
            let slot = meridian_core::ModuleSlot::laser(facing);
            let weapon = world.modular_equipment_snapshot().and_then(|modules| {
                modules
                    .items
                    .into_iter()
                    .find(|item| item.slot == Some(slot))
                    .map(|item| item.kind.name())
            });
            crate::help::Panel::flight_facing(weapon, review, facing)
        }
    }

    fn active_mining_cue(&self) -> Option<String> {
        let world = &self.game.world;
        if !self.game.playing()
            || world.snapshot().mode != FlightMode::Flight
            || player_destroyed(world)
        {
            return None;
        }
        self.docked.as_ref().and_then(|menu| menu.mining_cue(world))
    }

    fn flight_status_panel(&self) -> crate::help::Panel {
        let mut panel = crate::help::Panel::flight_status(
            &self.game.world,
            self.notice
                .text
                .as_deref()
                .or(self.last_flight_notice.as_deref()),
            self.notice_placement,
        );
        if let Some(cue) = self.active_mining_cue() {
            panel.push_wrapped(&format!("Mining cue: {cue}"));
        }
        panel
    }

    fn route_help(&mut self, code: KeyCode, repeat: bool, text: Option<&str>) -> bool {
        let searching = self.xyzzy.is_none()
            && self.menu_active()
            && self.docked.as_ref().is_some_and(Docked::search_active);
        let question = text == Some("?") || (code == KeyCode::Slash && self.modifiers.shift_key());
        let toggle = question || (code == KeyCode::KeyH && !searching);
        let journal = code == KeyCode::KeyJ && self.modifiers.shift_key() && !searching;
        let in_journal = self
            .help
            .as_ref()
            .is_some_and(|p| p.title == crate::help::CLUE_JOURNAL);
        let at_desk = !self.modal_open()
            && self.has_berth()
            && !self.commander_open
            && (!self.menu_active()
                || self
                    .docked
                    .as_ref()
                    .is_some_and(|d| d.screen() == ui::Screen::Trading));
        if !repeat
            && matches!(code, KeyCode::KeyI | KeyCode::KeyV)
            && (in_journal || (at_desk && self.modifiers.shift_key()))
        {
            let source = if code == KeyCode::KeyV {
                meridian_core::CharterSource::ConvoyWatch
            } else {
                meridian_core::CharterSource::GlassMeridian
            };
            let (review, panel) = self.game.charter_panel_for(source);
            self.charter_review = review;
            self.charter_reception = self
                .game
                .world
                .charter_mandate()
                .filter(|m| m.source() == source)
                .and_then(|_| self.game.world.review_charter_reception().ok());
            self.help = Some(panel);
            self.clear_held_input();
            self.request_redraw();
            return true;
        }
        if !repeat
            && code == KeyCode::KeyW
            && self.commander_open
            && self.game.playing()
            && self.xyzzy.is_none()
            && self
                .help
                .as_ref()
                .is_none_or(|panel| panel.title == "Commander details")
            && self.game.world.wayfarer_induction_offer().is_some()
        {
            self.open_wayfarer_induction_review();
            return true;
        }
        if self
            .help
            .as_ref()
            .is_some_and(|p| p.title == crate::help::CHARTER_INQUIRY)
        {
            self.route_charter_help(code, repeat, journal || toggle);
            return true;
        }
        if self.route_visible_help(code, repeat, journal || toggle) {
            return true;
        }
        if journal && self.game.playing() && self.xyzzy.is_none() {
            if !repeat && let Some(progress) = self.game.world.unwritten_route_clue_progress() {
                self.help = Some(crate::help::Panel::clue_journal(&progress));
                self.clear_held_input();
                self.request_redraw();
            }
            return true;
        }
        if toggle {
            if !repeat {
                self.help = Some(self.help_panel());
                self.clear_held_input();
                self.request_redraw();
            }
            return true;
        }
        false
    }

    fn open_wayfarer_induction_review(&mut self) {
        let review = self.game.world.review_wayfarer_induction();
        let action = review.as_ref().ok().map(|r| r.action());
        let result = review.as_ref().err().copied();
        self.game.session.c08_review = review.ok();
        let mut panel = crate::help::Panel::wayfarer_commission(action, result);
        if let Some(ticks) = self.game.world.wayfarer_clinic_ticks_remaining() {
            panel.lines.push(format!(
                "Sealed cooling unit: {} s of flight left.",
                ticks.div_ceil(60)
            ));
        }
        self.help = Some(panel);
        self.clear_held_input();
        self.request_redraw();
    }

    fn route_charter_help(&mut self, code: KeyCode, repeat: bool, close: bool) {
        if self.charter_review.is_none()
            && !repeat
            && code == KeyCode::KeyT
            && self.game.world.charter_measured_receivers() == 3
        {
            let result = self.game.world.arm_charter_trial().map_or_else(
                |e| e,
                |()| "Trial armed. Sight receivers 1, 2 and 3 in order.",
            );
            let (_, mut panel) = self.game.charter_review_panel();
            panel.lines.push(result.into());
            self.help = Some(panel);
        } else if self.charter_review.is_none()
            && !repeat
            && matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight)
            && self.game.world.charter_measured_receivers() == 3
        {
            let message = self
                .game
                .turn_charter_repeater(code == KeyCode::ArrowRight)
                .unwrap_or_else(|err| err);
            let (_, mut panel) = self.game.charter_review_panel();
            panel.lines.push(message);
            self.help = Some(panel);
        } else if !repeat && code == KeyCode::Enter {
            if let Some(review) = self.charter_reception.take() {
                let result = self
                    .game
                    .confirm_charter_reception(review)
                    .unwrap_or_else(|e| e);
                let (_, mut panel) = self.game.charter_review_panel();
                panel.lines.push(result);
                self.help = Some(panel);
                self.charter_reception = self.game.world.review_charter_reception().ok();
            } else if let Some(review) = self.charter_review.take() {
                let message = self
                    .game
                    .confirm_charter(review)
                    .unwrap_or_else(|error| error);
                self.help = Some(crate::help::Panel::charter_status(&message));
            }
        } else if !repeat && (code == KeyCode::Escape || close) {
            self.charter_review = None;
            self.charter_reception = None;
            self.help = None;
            self.clear_held_input();
        }
        self.request_redraw();
    }

    fn route_visible_help(&mut self, code: KeyCode, repeat: bool, close: bool) -> bool {
        let Some(panel) = &self.help else {
            return false;
        };
        if !repeat
            && panel.title == crate::help::WAYFARER_INDUCTION
            && matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight)
            && let Some(review) = self.game.session.c08_review.as_mut()
            && matches!(
                review.action(),
                meridian_core::InductionAction::Exchange(meridian_core::ExchangeAction::Choose(_))
            )
        {
            review.choose_policy(if code == KeyCode::ArrowLeft {
                meridian_core::CharterPolicy::Pool
            } else {
                meridian_core::CharterPolicy::Protect
            });
            self.help = Some(crate::help::Panel::wayfarer_commission(
                Some(review.action()),
                None,
            ));
            self.request_redraw();
            return true;
        }
        if !repeat
            && code == KeyCode::Enter
            && panel.title == crate::help::WAYFARER_INDUCTION
            && self.game.session.c08_review.is_some()
        {
            let result = self
                .game
                .confirm_wayfarer_commission()
                .unwrap_or_else(|error| error);
            self.help = Some(crate::help::Panel::wayfarer_commission(None, Some(&result)));
            self.request_redraw();
            return true;
        }
        if !repeat && code == KeyCode::KeyN && panel.title == crate::help::FLIGHT_STATUS {
            self.notice_placement = self.notice_placement.next();
            self.help = Some(self.flight_status_panel());
            self.request_redraw();
            return true;
        }
        if !repeat && code == KeyCode::KeyI && panel.title.starts_with(crate::help::FLIGHT_CONTROLS)
        {
            self.help = Some(self.flight_status_panel());
            self.request_redraw();
            return true;
        }
        if !repeat && (close || code == KeyCode::KeyH || code == KeyCode::Escape) {
            self.help = None;
            self.game.session.c08_review = None;
            self.clear_held_input();
            self.request_redraw();
        }
        true
    }

    fn route_xyzzy(&mut self, code: KeyCode, repeat: bool) -> bool {
        let open =
            code == KeyCode::KeyX && self.modifiers.control_key() && self.modifiers.shift_key();
        if self.xyzzy.is_none() {
            if !open {
                return false;
            }
            if !repeat {
                if self.game.playing() && self.game.world.current_dock_context().is_some() {
                    self.xyzzy = Some(crate::xyzzy::Menu::default());
                    self.clear_held_input();
                } else {
                    self.notice.set(
                        "XYZZY testing requires a commander at an actual station berth".into(),
                    );
                }
                self.request_redraw();
            }
            return true;
        }
        if repeat {
            return true;
        }
        match code {
            KeyCode::Escape | KeyCode::KeyB => {
                if self.xyzzy.as_mut().is_some_and(crate::xyzzy::Menu::back) {
                    self.xyzzy = None;
                    self.clear_held_input();
                }
            }
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                if let Some(menu) = &mut self.xyzzy {
                    menu.select(code == KeyCode::ArrowDown);
                }
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                if let Some(menu) = &mut self.xyzzy {
                    menu.select_shield(code == KeyCode::ArrowRight);
                }
            }
            KeyCode::KeyD => {
                if let Some(menu) = &mut self.xyzzy {
                    menu.toggle_catalogue();
                }
            }
            KeyCode::Enter => self.confirm_xyzzy(),
            _ => {}
        }
        self.request_redraw();
        true
    }

    fn confirm_xyzzy(&mut self) {
        let Some(menu) = &mut self.xyzzy else {
            return;
        };
        if menu.catalogue_open() {
            return;
        }
        let action = menu.action();
        if !menu.reviewing {
            if action == meridian_core::XyzzyAction::MaximumMedusa
                && let Err(error) = self
                    .game
                    .world
                    .review_xyzzy(action, self.game.world.snapshot().tick)
            {
                self.notice.set(error.to_string());
                return;
            }
            menu.reviewing = true;
            return;
        }
        match self.game.xyzzy(action) {
            Ok(message) => {
                self.notice.set(message);
                menu.reviewing = false;
                self.sync_profile_controls();
            }
            Err(message) => self.notice.set(message),
        }
    }

    fn reset_input(&mut self) {
        self.isolation_review = None;
        self.survey_review = None;
        self.pell_review = None;
        self.extraction_review = None;
        self.contribution_review = None;
        self.glass_review = None;
        self.venn_review = None;
        if !self.focused || self.occluded {
            self.flight_routes = None;
            self.expedition = None;
            self.manager = None;
        }
        if (!self.focused || self.occluded)
            && self.cancel_occupied_cut("Occupied contact cancelled on focus loss")
        {
            return;
        }
        self.clear_held_input();
        if player_destroyed(&self.game.world) {
            // Terminal state is evidence. Focus, occlusion, menus and pause keys
            // may clear host controls but cannot rewrite World epochs or guidance.
            self.game.session.invalidate();
            self.request_redraw();
            return;
        }
        if self.modal_open() {
            if !self.focused || self.occluded {
                self.game.world.cancel_auto_docking();
                self.game.world.cancel_targeting();
            }
            self.request_redraw();
            return;
        }
        if let Some(menu) = &mut self.docked {
            menu.focus_lost();
        }
        self.game.session.invalidate();
        if self.game.playing()
            && !self.commander_open
            && !self.game.is_internal_validation()
            && let Err(error) = self.game.world.request_pause(
                self.paused || !self.focused || self.occluded,
                self.game.world.snapshot().tick,
            )
        {
            self.notice.set(error.to_string());
        }
        self.request_redraw();
    }

    fn focus_changed(&mut self, focused: bool) {
        if !focused {
            self.replayed_fire_down = false;
        }
        self.focused = focused;
        self.reset_input();
    }

    fn occlusion_changed(&mut self, occluded: bool) {
        self.occluded = occluded;
        self.reset_input();
    }

    fn key(&mut self, code: KeyCode, event_loop: &ActiveEventLoop) {
        if self.quit_confirmation {
            match self.quit_confirmation_key(code) {
                Some(ConfirmedQuit::Save) => self.request_quit(event_loop),
                Some(ConfirmedQuit::KeepPreviousSave) => {
                    self.shutdown_audio();
                    event_loop.exit();
                }
                None => {}
            }
            return;
        }
        if self.game.is_internal_validation() {
            match self.validation_control(code) {
                Ok(mule_validation::Control::Quit) => self.request_quit(event_loop),
                Ok(mule_validation::Control::Updated) => self.request_redraw(),
                Ok(mule_validation::Control::Ignored) => {}
                Err(error) => self.fail(event_loop, error),
            }
            return;
        }
        if let Some(recovery) = self.quit_recovery_key(code) {
            match recovery {
                QuitRecovery::Resume => self.request_redraw(),
                QuitRecovery::Discard => {
                    self.shutdown_audio();
                    event_loop.exit();
                }
            }
            return;
        }
        if self.game.is_medusa_preview() {
            self.medusa_preview_key(code);
            self.request_redraw();
            return;
        }
        if code == KeyCode::Digit0 && !self.commander_open && self.has_berth() {
            self.show_station_commander();
            self.request_redraw();
            return;
        }
        if self.commander_open && self.commander_key(code) {
            self.request_redraw();
            return;
        }
        let global = code == KeyCode::KeyP;
        if self.menu_active() && !global {
            if self.open_menu_key(code) {
                return;
            }
            if let Some(key) = self.docked.as_ref().and_then(|menu| {
                crate::docked::key(code, self.modifiers.shift_key(), menu.screen())
            }) {
                self.menu_input(ui::Input::Key(key));
            }
            return;
        }
        if !self.menu_active() && self.open_menu_key(code) {
            return;
        }
        match code {
            KeyCode::Escape if self.game.playing() => self.open_quit_confirmation(),
            KeyCode::Escape => self.request_quit(event_loop),
            KeyCode::KeyN if !self.game.playing() || player_destroyed(&self.game.world) => {
                self.new_commander_from_key(fresh_profile_seed());
            }
            KeyCode::KeyC if !self.game.playing() => self.load_profile(),
            KeyCode::KeyP if self.game.playing() => {
                self.quit_failed = false;
                self.paused = !self.paused;
                self.reset_input();
            }
            _ => self.game_key(code),
        }
        self.request_redraw();
    }

    fn has_berth(&self) -> bool {
        self.game.playing() && self.game.world.current_dock_context().is_some()
    }

    fn medusa_preview_key(&mut self, code: KeyCode) {
        use KeyCode::*;
        match code {
            Escape => self.open_quit_confirmation(),
            KeyP => {
                self.paused = !self.paused;
                self.reset_input();
            }
            KeyL | Digit0 | Digit1 | Digit2 | Digit3 => {
                let action = match code {
                    KeyL => Action::Launch,
                    Digit0 => Action::SetFlightView(FlightView::Front),
                    Digit1 => Action::SetFlightView(FlightView::Rear),
                    Digit2 => Action::SetFlightView(FlightView::Left),
                    _ => Action::SetFlightView(FlightView::Right),
                };
                self.notice
                    .set(self.game.command(action).unwrap_or_else(|error| error));
            }
            KeyB | BracketLeft | BracketRight => {
                let Some(mut fit) = self.game.world.medusa_preview_fit() else {
                    return;
                };
                match code {
                    KeyB => fit.cargo_expansion = !fit.cargo_expansion,
                    BracketLeft => fit.cabins = fit.cabins.saturating_sub(1),
                    _ => fit.cabins = fit.cabins.saturating_add(1),
                }
                self.notice.set(
                    self.game
                        .medusa_preview_fit(fit)
                        .unwrap_or_else(|error| error),
                );
            }
            _ => {}
        }
    }

    fn show_station_commander(&mut self) {
        if !self.menu_active() && self.game.session.help_review().is_some() {
            self.notice
                .set("Confirm or cancel the current review first".into());
            return;
        }
        if self.menu_active()
            && let Some(menu) = &mut self.docked
            && menu.review_pending()
        {
            menu.feedback("Confirm or cancel the current review first".into());
            return;
        }
        self.game.world.cancel_enron_work();
        self.game.world.cancel_glass_work();
        self.game.world.clear_isolation_arm();
        self.commander_open = true;
        self.notice = Notice::default();
        self.clear_held_input();
    }

    fn leave_commander(&mut self) {
        self.contribution_review = None;
        self.glass_review = None;
        self.venn_review = None;
        self.commander_open = false;
        self.isolation_review = None;
        self.pell_review = None;
        self.extraction_review = None;
        self.survey_review = None;
        self.quit_failed = false;
        self.reset_input();
    }

    // Returns false for shared profile and window shortcuts handled by key().
    fn commander_key(&mut self, code: KeyCode) -> bool {
        use meridian_core::SurveyAction;
        if self.route_commander_active_contract(code) || self.route_commander_active_reception(code)
        {
            return true;
        }
        if code == KeyCode::KeyR
            && let Some(review) = self.game.world.review_mutual_contribution()
        {
            self.contribution_review = Some(review);
            self.notice = Notice::default();
            return true;
        }
        if code == KeyCode::KeyV
            && !self.modifiers.shift_key()
            && self.game.playing()
            && self.game.world.glass_meridian_accepted()
            && self.game.world.current_dock_context().is_some_and(|dock| {
                matches!(
                    dock.system(),
                    meridian_core::navigation::SystemId::AVENOR
                        | meridian_core::navigation::SystemId::ENMADAN
                )
            })
        {
            match self.game.world.review_glass_desk() {
                Ok(review) => {
                    self.glass_review = Some(review);
                    self.notice = Notice::default();
                }
                Err(reason) => self.notice.set(reason.into()),
            }
            return true;
        }
        if code == KeyCode::KeyV
            && !self.modifiers.shift_key()
            && self.game.playing()
            && self
                .game
                .world
                .current_dock_context()
                .is_some_and(|dock| dock.system() == meridian_core::navigation::SystemId::AVENOR)
        {
            match self.game.review_venn() {
                Ok(review) => {
                    self.venn_review = Some(review);
                    self.notice = Notice::default();
                }
                Err(reason) => self.notice.set(reason),
            }
            return true;
        }

        if self.route_commander_contract_offer(code) {
            return true;
        }
        let action = match code {
            KeyCode::KeyY if !self.modifiers.shift_key() => self
                .game
                .world
                .review_consented_survey(SurveyAction::Receive)
                .or_else(|| {
                    self.game
                        .world
                        .review_consented_survey(SurveyAction::Accept)
                }),
            KeyCode::KeyX => self
                .game
                .world
                .review_consented_survey(SurveyAction::Cancel),
            _ => None,
        };
        if let Some(review) = action {
            self.survey_review = Some(review);
            return true;
        }
        match code {
            KeyCode::Escape => return false,
            KeyCode::KeyN | KeyCode::KeyC if !self.game.playing() => return false,
            KeyCode::KeyN if player_destroyed(&self.game.world) => return false,
            KeyCode::KeyP if player_destroyed(&self.game.world) => return false,
            KeyCode::KeyP | KeyCode::KeyQ if self.quit_failed => return false,
            KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5 => {
                if self.open_menu_key(code)
                    && self
                        .docked
                        .as_ref()
                        .is_some_and(|menu| menu.active(&self.game.world))
                {
                    self.leave_commander();
                }
            }
            KeyCode::Digit7 | KeyCode::KeyI
                if self.has_berth() && !self.quit_failed && !player_destroyed(&self.game.world) =>
            {
                if let Some(menu) = &mut self.docked {
                    menu.close();
                }
                // Viewing mission details does not issue a World pause/resume command.
                self.commander_open = false;
                self.clear_held_input();
                self.game_key(code);
            }
            KeyCode::KeyL if self.has_berth() => self.launch_from_commander(),
            KeyCode::Enter if self.game.playing() && !self.has_berth() => {
                self.paused = false;
                self.leave_commander();
            }
            _ => {}
        }
        true
    }

    fn route_commander_active_contract(&mut self, code: KeyCode) -> bool {
        if let Some(review) = self.isolation_review {
            match code {
                KeyCode::Escape | KeyCode::KeyB => self.isolation_review = None,
                KeyCode::Enter => match self.game.settle_isolation(review) {
                    Ok(m) => {
                        self.isolation_review = None;
                        self.notice.set(m)
                    }
                    Err(e) => self.notice.warn(e),
                },
                _ => {}
            }
            return true;
        }
        if let Some(review) = self.pell_review {
            match code {
                KeyCode::Escape | KeyCode::KeyB => self.pell_review = None,
                KeyCode::Enter => match self.game.settle_pell(review) {
                    Ok(message) => {
                        self.pell_review = None;
                        self.notice.set(message)
                    }
                    Err(e) => self.notice.warn(e),
                },
                _ => {}
            }
            return true;
        }
        if let Some(review) = self.extraction_review {
            match code {
                KeyCode::Escape | KeyCode::KeyB => self.extraction_review = None,
                KeyCode::Enter => match self.game.settle_extraction(review) {
                    Ok(message) => {
                        self.extraction_review = None;
                        self.notice.set(message)
                    }
                    Err(reason) => self.notice.warn(reason),
                },
                _ => {}
            }
            return true;
        }
        false
    }

    fn route_commander_active_reception(&mut self, code: KeyCode) -> bool {
        if let Some(review) = self.survey_review {
            match code {
                KeyCode::Escape | KeyCode::KeyB => self.survey_review = None,
                KeyCode::Enter => match self.game.settle_survey(review) {
                    Ok(message) => {
                        self.survey_review = None;
                        self.notice.set(message)
                    }
                    Err(reason) => self.notice.warn(reason),
                },
                _ => {}
            }
            return true;
        }
        if let Some(review) = self.contribution_review {
            match code {
                KeyCode::KeyB | KeyCode::Escape => {
                    self.contribution_review = None;
                    self.notice
                        .set("Contribution review closed. No credits transferred.".into());
                }
                KeyCode::Enter | KeyCode::KeyX => {
                    let donate = code == KeyCode::Enter;
                    match self.game.settle_contribution(review, donate) {
                        Ok(message) => self.notice.set(message),
                        Err(message) => self.notice.warn(message),
                    }
                    self.contribution_review = None;
                }
                _ => {}
            }
            return true;
        }
        if let Some(review) = &mut self.glass_review {
            match code {
                KeyCode::Escape | KeyCode::KeyB => {
                    self.glass_review = None;
                    self.notice = Notice::default();
                }
                KeyCode::ArrowLeft => review.choose(meridian_core::LedgerRelease::Public),
                KeyCode::ArrowRight => review.choose(meridian_core::LedgerRelease::Arbitration),
                KeyCode::Enter => match self.game.receive_glass(*review) {
                    Ok(message) => {
                        self.glass_review = None;
                        self.notice.set(message);
                    }
                    Err(message) => self.notice.warn(message),
                },
                _ => {}
            }
            return true;
        }
        if let Some(review) = &self.venn_review {
            match code {
                KeyCode::Escape | KeyCode::KeyB => {
                    self.glass_review = None;
                    self.venn_review = None;
                    self.notice = Notice::default();
                }
                KeyCode::Enter => {
                    let message = self
                        .game
                        .accept_venn(review)
                        .unwrap_or_else(|reason| reason);
                    self.glass_review = None;
                    self.venn_review = None;
                    self.notice.set(message);
                }
                _ => {}
            }
            return true;
        }
        false
    }

    fn route_commander_contract_offer(&mut self, code: KeyCode) -> bool {
        use meridian_core::ExtractionAction;
        if self.game.playing() && !self.game.is_medusa_preview() {
            use meridian_core::IsolationAction;
            self.isolation_review = match code {
                KeyCode::KeyV if self.modifiers.shift_key() => self
                    .game
                    .world
                    .review_isolation(IsolationAction::Return)
                    .or_else(|| self.game.world.review_isolation(IsolationAction::Borrow)),
                KeyCode::KeyY if self.modifiers.shift_key() => {
                    self.game.world.review_isolation(IsolationAction::EndUnpaid)
                }
                _ => None,
            };
            if self.isolation_review.is_some() {
                self.notice = Notice::default();
                return true;
            }
            self.pell_review = match code {
                KeyCode::KeyJ => self
                    .game
                    .world
                    .review_pell(meridian_core::PellAction::Receive)
                    .or_else(|| {
                        self.game
                            .world
                            .review_pell(meridian_core::PellAction::Accept)
                    }),
                KeyCode::KeyK => self
                    .game
                    .world
                    .review_pell(meridian_core::PellAction::Cancel),
                _ => None,
            };
            if self.pell_review.is_some() {
                self.notice = Notice::default();
                return true;
            }
            self.extraction_review = match code {
                KeyCode::KeyM => self.game.world.next_extraction_review(),
                KeyCode::KeyU => self
                    .game
                    .world
                    .review_measured_extraction(ExtractionAction::Return),
                _ => None,
            };
            if self.extraction_review.is_some() {
                self.notice = Notice::default();
                return true;
            }
        }
        false
    }

    fn launch_from_commander(&mut self) {
        let tick = self.game.world.snapshot().tick;
        match self.game.world.request_launch_from_commander(tick) {
            Ok(()) => {
                self.paused = false;
                self.leave_commander();
                self.notice
                    .set("Launch admitted. Follow the exit corridor.".into());
                self.publish_audio(false);
            }
            Err(error) => self.notice.set(error.to_string()),
        }
    }

    fn save_profile(&mut self) {
        match self.game.save() {
            Ok(message) => self.notice.set(message),
            Err(error) => self.notice.warn(error),
        }
    }

    fn new_commander_from_key(&mut self, seed: u64) {
        let message = match self.game.new_commander(seed) {
            Ok(true) => {
                self.sync_profile_controls();
                self.begin_audio_session();
                "New commander ready".into()
            }
            Ok(false) => {
                "Press N again to confirm new game; existing save is not changed yet".into()
            }
            Err(error) => error,
        };
        self.notice.set(message);
    }

    fn sync_profile_controls(&mut self) {
        self.manager = None;
        self.tracked = None;
        self.last_flight_notice = None;
        self.paused = self.game.world.mission_snapshot().is_some_and(|m| m.paused);
        self.quit_failed = false;
        self.terminal_redraw_pending = false;
        self.reset_input();
        if self.commander_open {
            self.docked = None;
            return;
        }
        let screen = if self.xyzzy.is_some() {
            self.docked
                .as_ref()
                .map_or(ui::Screen::System, Docked::screen)
        } else {
            ui::Screen::System
        };
        self.docked = match self.new_docked_menu() {
            Ok(mut menu) => {
                if self.game.world.current_dock_context().is_some()
                    && let Err(error) = menu.open(&self.game.world, screen)
                {
                    self.notice.set(error);
                }
                Some(menu)
            }
            Err(error) => {
                self.notice.set(error);
                None
            }
        };
    }

    fn load_profile(&mut self) {
        self.glass_review = None;
        self.venn_review = None;
        match self.game.continue_saved() {
            Ok(()) => {
                self.sync_profile_controls();
                self.begin_audio_session();
                self.notice.set(if player_destroyed(&self.game.world) {
                    DESTROYED_NOTICE.into()
                } else if self.commander_open {
                    "Commander loaded".into()
                } else {
                    "Commander continued; select the actual current crew with T".into()
                });
            }
            Err(error) => self.notice.set(format!(
                "Continue refused; save and current game retained: {error}"
            )),
        }
        self.publish_audio(false);
    }

    fn open_quit_confirmation(&mut self) {
        self.quit_confirmation = true;
        self.clear_held_input();
        self.request_redraw();
    }

    fn quit_confirmation_key(&mut self, code: KeyCode) -> Option<ConfirmedQuit> {
        if code == KeyCode::Escape {
            self.quit_confirmation = false;
            self.clear_held_input();
            self.request_redraw();
            return None;
        }
        if !self.modifiers.is_empty() {
            return None;
        }
        let destroyed = player_destroyed(&self.game.world);
        let confirmed = match code {
            KeyCode::Enter | KeyCode::NumpadEnter if !destroyed => ConfirmedQuit::Save,
            KeyCode::KeyQ if destroyed => ConfirmedQuit::KeepPreviousSave,
            _ => return None,
        };
        self.quit_confirmation = false;
        Some(confirmed)
    }

    fn request_quit(&mut self, event_loop: &ActiveEventLoop) {
        if self.modal_open() || !self.save_for_quit() {
            return;
        }
        if let Some(timing) = self.validation_timing.take() {
            eprintln!("{}", timing.report());
        }
        self.shutdown_audio();
        event_loop.exit();
    }

    fn save_for_quit(&mut self) -> bool {
        match self.game.prepare_quit() {
            Ok(()) => true,
            Err(error) => {
                self.record_quit_failure(&error);
                self.request_redraw();
                false
            }
        }
    }

    fn record_quit_failure(&mut self, error: &str) {
        self.paused = true;
        self.reset_input();
        self.quit_failed = true;
        self.notice.set(if player_destroyed(&self.game.world) {
            DESTROYED_QUIT_NOTICE.into()
        } else {
            format!("P resumes; Q discards unsaved progress and quits. {error}")
        });
    }

    fn quit_recovery_key(&mut self, code: KeyCode) -> Option<QuitRecovery> {
        if !self.quit_failed {
            return None;
        }
        match code {
            KeyCode::KeyP => {
                self.quit_failed = false;
                self.paused = false;
                self.reset_input();
                if player_destroyed(&self.game.world) {
                    self.notice.set(DESTROYED_NOTICE.into());
                }
                Some(QuitRecovery::Resume)
            }
            KeyCode::KeyQ => Some(QuitRecovery::Discard),
            _ => None,
        }
    }

    fn menu_active(&self) -> bool {
        !self.commander_open
            && self
                .docked
                .as_ref()
                .is_some_and(|menu| menu.active(&self.game.world))
    }
    fn new_docked_menu(&self) -> Result<Docked, String> {
        if self.authored_hulls.is_empty() {
            Docked::new(&self.game.world)
        } else {
            Docked::with_authored(&self.game.world, self.authored_hulls.clone())
        }
    }
    fn menu_input(&mut self, input: ui::Input) {
        if self.modal_open() {
            return;
        }
        if let Some(menu) = &mut self.docked
            && let Err(error) = menu.input(&mut self.game, input)
        {
            menu.feedback(error);
        }
        self.request_redraw();
    }
    fn open_menu_key(&mut self, code: KeyCode) -> bool {
        if !self.has_berth() {
            return false;
        }
        let screen = match code {
            KeyCode::Digit1 => ui::Screen::Galaxy,
            KeyCode::Digit2 => ui::Screen::System,
            KeyCode::Digit3 => ui::Screen::Showroom,
            KeyCode::Digit4 | KeyCode::KeyM if !self.menu_active() => ui::Screen::Trading,
            KeyCode::Digit5 | KeyCode::KeyO if !self.menu_active() => ui::Screen::Equipment,
            KeyCode::Digit4 => ui::Screen::Trading,
            KeyCode::Digit5 => ui::Screen::Equipment,
            _ => return false,
        };
        if self.game.session.pending_flight.is_some() {
            self.notice
                .set("Confirm or cancel the flight lesson review first".into());
            self.request_redraw();
            return true;
        }
        if self.docked.is_none() {
            match self.new_docked_menu() {
                Ok(menu) => self.docked = Some(menu),
                Err(error) => {
                    self.notice.set(error);
                    return true;
                }
            }
        }
        self.keys.clear();
        self.held_fire_intent = FireIntent::Contextual;
        self.pulse = None;
        self.mining = None;
        self.wheel = 0.0;
        if let Some(menu) = &mut self.docked
            && let Err(error) = menu.open_for_profile(&mut self.game, screen)
        {
            menu.feedback(error);
        }
        self.request_redraw();
        true
    }
    fn pointer(&mut self, point: [f64; 2]) {
        let previous = self.cursor;
        self.cursor = point;
        if self.modal_open() {
            return;
        }
        if self.menu_active() {
            let input = if self.dragging {
                ui::Input::Drag {
                    from: previous,
                    to: point,
                    roll: self.modifiers.shift_key(),
                }
            } else {
                ui::Input::PointerMoved(point)
            };
            self.menu_input(input);
        }
    }
    fn scroll(&mut self, amount: f64) {
        if self.modal_open() || !self.menu_active() || !amount.is_finite() {
            return;
        }
        self.wheel -= amount;
        let rows = self.wheel.trunc() as i32;
        self.wheel -= f64::from(rows);
        if rows != 0 {
            self.menu_input(ui::Input::Scroll {
                point: self.cursor,
                rows,
            });
        }
    }

    fn show_energy_status(&mut self) {
        let world = &self.game.world;
        let message = match (
            world.flight_resources_snapshot(),
            world.modular_equipment_snapshot(),
        ) {
            (Some(resources), Some(modules)) => {
                let fitted = modules
                    .items
                    .iter()
                    .find(|item| item.slot == Some(meridian_core::ModuleSlot::Energy));
                let name = fitted.map_or("Empty energy slot", |item| item.kind.name());
                let charge = f32::from(resources.energy_hundredths) / 100.0;
                let capacity = f32::from(resources.energy_capacity_hundredths) / 100.0;
                let rate = f32::from(resources.energy_recharge_hundredths_per_tick)
                    / (100.0 * meridian_core::FIXED_DELTA_SECONDS);
                format!("{name} | Energy {charge:.2}/{capacity:.0} | Recharge {rate:.1}/s")
            }
            _ => "Ship energy data unavailable".into(),
        };
        self.notice.set(message);
        self.request_redraw();
    }

    fn game_key(&mut self, code: KeyCode) {
        if player_destroyed(&self.game.world) {
            self.notice.set(DESTROYED_NOTICE.into());
            return;
        }
        if emp_key(code) && self.game.world.snapshot().mode == FlightMode::Flight {
            self.notice.set("EMP: hold E for ten seconds. Release to cancel. Recent-attacker self-defence only.".into());
            return;
        }
        let in_flight = self.game.world.snapshot().mode == FlightMode::Flight;
        if code == KeyCode::KeyJ && self.paused {
            self.notice.set("Resume flight before jumping".into());
            return;
        }
        if in_flight {
            match code {
                KeyCode::Enter
                    if self.game.world.selected_work_target().is_some_and(|t| {
                        matches!(t.id, meridian_core::equipment::WorkTargetId::Feeder(_))
                    }) =>
                {
                    match self.game.world.operate_isolation_programmer() {
                        Ok(m) => self.notice.set(m.into()),
                        Err(e) => self.notice.warn(e),
                    }
                    return;
                }
                KeyCode::Enter
                    if self.game.world.glass_guidance().is_some()
                        && self.game.world.enron_guidance().is_none() =>
                {
                    match self.game.operate_glass() {
                        Ok(message) => self.notice.set(message),
                        Err(message) => self.notice.warn(message),
                    }
                    return;
                }
                KeyCode::Enter if self.game.world.enron_guidance().is_some() => {
                    match self.game.world.operate_enron_module() {
                        Ok(message) => self.notice.set(message.into()),
                        Err(message) => self.notice.warn(message.into()),
                    }
                    return;
                }
                KeyCode::KeyQ | KeyCode::Escape => {
                    self.game.world.cancel_enron_work();
                    self.game.world.cancel_glass_work();
                    self.game.world.clear_isolation_arm();
                }
                KeyCode::KeyY if self.modifiers.is_empty() => return self.show_energy_status(),
                KeyCode::KeyR
                    if self.modifiers.is_empty() || self.modifiers == ModifiersState::SHIFT =>
                {
                    return self.open_flight_routes();
                }
                KeyCode::Tab => return self.cycle_computer_target(ScannerCycle::All),
                KeyCode::KeyM if self.modifiers == ModifiersState::SHIFT => {
                    return self.cycle_computer_target(ScannerCycle::Mining);
                }
                KeyCode::KeyV if self.modifiers == ModifiersState::SHIFT => {
                    return self.cycle_computer_target(ScannerCycle::Salvage);
                }
                KeyCode::KeyF if self.modifiers == ModifiersState::SHIFT => {
                    return self.toggle_orientation_only();
                }
                KeyCode::KeyF => return self.toggle_computer_assistance(),
                KeyCode::KeyT => return self.lock_computer_target(),
                KeyCode::KeyW if self.modifiers.is_empty() => {
                    self.weapon_only = !self.weapon_only;
                    self.held_fire_intent = FireIntent::Idle;
                    self.notice.set(if self.weapon_only {
                        "Weapon selected | Hold Space to fire".into()
                    } else {
                        "Tool selected | Hold Space to work or fire".into()
                    });
                    return;
                }
                KeyCode::Backspace | KeyCode::Delete => return self.release_computer_target(),
                KeyCode::KeyI if self.modifiers.shift_key() => return self.toggle_target_details(),
                _ => {}
            }
        }
        let action = match code {
            KeyCode::KeyN if in_flight => Action::ToggleAutoDocking,
            KeyCode::KeyK if in_flight => Action::ActivateEcm,
            KeyCode::Digit0 => Action::SetFlightView(FlightView::Front),
            KeyCode::Digit1 => Action::SetFlightView(FlightView::Rear),
            KeyCode::Digit2 => Action::SetFlightView(FlightView::Left),
            KeyCode::Digit3 => Action::SetFlightView(FlightView::Right),
            KeyCode::Digit4 => Action::ReviewTradeLesson,
            KeyCode::Digit5 => Action::PlanTradeLesson,
            KeyCode::Digit6 => Action::CancelTradeLesson,
            KeyCode::Digit7 => Action::TradeLessonDetails,
            KeyCode::KeyC => Action::FlightLessonDetails,
            KeyCode::Digit8 if self.modifiers.is_empty() => Action::CycleMissileLock,
            KeyCode::Digit9 if self.modifiers.is_empty() => Action::ToggleMissileArm,
            KeyCode::Equal if self.modifiers.is_empty() => Action::FireMissile,
            KeyCode::Minus if self.modifiers.is_empty() => Action::ClearMissile,
            KeyCode::KeyL => Action::Launch,
            KeyCode::KeyJ => {
                use meridian_core::navigation::RouteStatus;

                if let Some(route) = self.game.world.active_route_progress() {
                    if let Some(next) = route.next_system {
                        Action::JumpTo(next)
                    } else if route.status == RouteStatus::Complete {
                        if self
                            .game
                            .world
                            .snapshot()
                            .navigation
                            .is_some_and(|navigation| {
                                crate::trade_lesson::has_travel_goal(
                                    &self.game.world,
                                    navigation.system,
                                )
                            })
                        {
                            Action::Jump
                        } else {
                            Action::LocalJump
                        }
                    } else {
                        let message = match route.status {
                            RouteStatus::RefuelRequired => {
                                "Refuel at this stop before the next jump."
                            }
                            RouteStatus::AwaitingDock => "Dock at this stop to advance the route.",
                            RouteStatus::ComputerUnavailable => {
                                "Fit a navigation computer that supports this route."
                            }
                            RouteStatus::Complete => {
                                "Route complete. Select a new destination at a station."
                            }
                            RouteStatus::Ready => "Route has no next destination.",
                        };
                        self.notice.set(message.into());
                        return;
                    }
                } else {
                    let has_lesson_goal =
                        self.game
                            .world
                            .snapshot()
                            .navigation
                            .is_some_and(|navigation| {
                                crate::trade_lesson::has_travel_goal(
                                    &self.game.world,
                                    navigation.system,
                                )
                            });
                    let without_chart_destination = if has_lesson_goal {
                        Action::Jump
                    } else {
                        Action::LocalJump
                    };
                    match self.docked.as_mut() {
                        Some(menu)
                            if menu.route.is_some_and(|target| {
                                self.game
                                    .world
                                    .snapshot()
                                    .navigation
                                    .is_some_and(|navigation| navigation.system == target)
                            }) =>
                        {
                            menu.route = None;
                            without_chart_destination
                        }
                        Some(menu) => menu.route.map_or(without_chart_destination, Action::JumpTo),
                        None => without_chart_destination,
                    }
                }
            }
            KeyCode::KeyT => Action::Contact,
            KeyCode::KeyR => Action::Review,
            KeyCode::KeyV => Action::ReviewAll,
            KeyCode::KeyX => Action::ReviewAbandonment,
            KeyCode::KeyI => Action::MissionDetails,
            KeyCode::Enter => Action::Confirm,
            KeyCode::KeyB => Action::Back,
            KeyCode::KeyF => Action::Refuel,
            KeyCode::KeyG if self.modifiers.shift_key() => Action::SellSelected,
            KeyCode::KeyG => Action::BuySelected,
            KeyCode::KeyM => Action::ToggleMarket,
            KeyCode::KeyO => Action::ToggleEquipment,
            KeyCode::KeyK => Action::PurchaseCargoBay,
            KeyCode::KeyY => Action::FitCargoBay,
            KeyCode::KeyU => Action::UnfitCargoBay,
            KeyCode::BracketLeft => Action::PreviousCommodity,
            KeyCode::BracketRight => Action::NextCommodity,
            _ => return,
        };
        let mut missile = false;
        let prior_ecm = matches!(action, Action::ActivateEcm)
            .then(|| {
                self.game
                    .world
                    .ecm_snapshot()
                    .and_then(|s| s.last_activation)
            })
            .flatten();
        self.notice.set(match self.game.command(action) {
            Ok(message) => {
                missile = matches!(action, Action::FireMissile);
                message
            }
            Err(error) => error,
        });
        // A directory-sync warning follows actual publication. Clear held EMP
        // only when the World accepted a new field, not merely on UI success.
        if matches!(action, Action::ActivateEcm)
            && self
                .game
                .world
                .ecm_snapshot()
                .and_then(|s| s.last_activation)
                .is_some_and(|a| Some(a) != prior_ecm)
        {
            self.keys.retain(|&code| !emp_key(code));
        }
        self.notice.missile = missile;
        self.publish_audio(false);
    }

    fn advance_frame(&mut self, active: bool, ticks: usize) -> FrameAdvance {
        if self.close_stale_occupied_cut() || (active && self.maybe_open_occupied_cut()) {
            return FrameAdvance::Continue(None);
        }
        let result = if active && !self.modal_open() && self.game.is_internal_validation() {
            self.pulse = None;
            self.mining = None;
            self.advance_validation(ticks)
        } else if active && !self.modal_open() {
            let input = FlightInput {
                pitch: self.axis(KeyCode::ArrowUp, KeyCode::ArrowDown),
                yaw: self.axis(KeyCode::KeyD, KeyCode::KeyA),
                roll: self.axis(KeyCode::ArrowRight, KeyCode::ArrowLeft),
                throttle: self.axis(KeyCode::Comma, KeyCode::Period),
                brake: self.keys.contains(&KeyCode::Slash),
            };
            self.step_emp_frame(input, ticks)
        } else {
            Ok(None)
        };
        if active && result.is_ok() && !self.modal_open() {
            self.observe_selected_ship();
            if self.game.world.glass_meridian_accepted() {
                match self.game.save_glass_progress() {
                    Ok(Some(message)) => self.notice.set(message),
                    Err(error) => self.notice.warn(error),
                    Ok(None) => {}
                }
            }
            if self.game.world.glass_clock_reading_pending() {
                match self.game.save_glass_clock_reading() {
                    Ok(message) => self.notice.set(message),
                    Err(error) => self.notice.warn(error),
                }
            }
        }
        self.frame_feedback(result)
    }

    fn frame_feedback(&mut self, result: Result<Option<MotionRefusal>, StepError>) -> FrameAdvance {
        let frame_refusal = match result {
            Ok(refusal) => refusal,
            Err(StepError::InvalidMode) if player_destroyed(&self.game.world) => None,
            Err(error) if matches!(error, StepError::Collision | StepError::UnsafeEntry) => {
                self.notice.warn(error.to_string());
                None
            }
            Err(error) => return FrameAdvance::Fatal(error),
        };
        if player_destroyed(&self.game.world) {
            if self.notice.text.is_none() {
                self.notice.set(DESTROYED_NOTICE.into());
            }
            return FrameAdvance::Continue(frame_refusal);
        }
        if let Some(refusal) = frame_refusal {
            self.notice.warn(
                match refusal {
                    MotionRefusal::CelestialContact => {
                        "Celestial contact: stopped before the physical surface"
                    }
                    MotionRefusal::CharterFixtureContact => {
                        "Survey apparatus contact: stopped at the last clear position"
                    }
                    MotionRefusal::AsteroidContact => {
                        "Asteroid hull contact: stopped at last clear position"
                    }
                    MotionRefusal::NpcContact => "NPC hull contact: stopped at last clear position",
                    MotionRefusal::StationContact => {
                        "Station contact: stopped at last clear position"
                    }
                    MotionRefusal::EntryConditions => {
                        "Entry refused: align with entrance and slow down"
                    }
                }
                .into(),
            );
        }
        FrameAdvance::Continue(frame_refusal)
    }

    fn route_profile_shortcut(&mut self, code: KeyCode, repeat: bool) -> bool {
        if self.modifiers != ModifiersState::CONTROL
            || !matches!(code, KeyCode::KeyS | KeyCode::KeyR | KeyCode::Enter)
        {
            return false;
        }
        if repeat || self.modal_open() {
            return true;
        }
        match code {
            KeyCode::KeyS if self.game.playing() => self.save_profile(),
            KeyCode::KeyR if self.game.is_medusa_preview() => match self.game.continue_saved() {
                Ok(()) => {
                    self.reset_input();
                    self.notice.set("Medusa preview continued".into());
                }
                Err(error) => self
                    .notice
                    .set(format!("Preview Continue refused: {error}")),
            },
            KeyCode::KeyR if self.game.playing() => self.load_profile(),
            KeyCode::Enter => {
                if let Some(renderer) = &self.renderer {
                    let mode = if renderer.window.fullscreen().is_some() {
                        None
                    } else {
                        Some(Fullscreen::Borderless(None))
                    };
                    renderer.window.set_fullscreen(mode);
                }
            }
            _ => {}
        }
        self.request_redraw();
        true
    }

    fn route_training_shortcut(&mut self, code: KeyCode, repeat: bool) -> bool {
        if self.modifiers != ModifiersState::SHIFT {
            return false;
        }
        let action = match code {
            KeyCode::Digit1 => Action::ReviewFlightLesson,
            KeyCode::Digit2 => Action::CancelFlightLesson,
            KeyCode::Digit3 => Action::ReviewPractice,
            KeyCode::Digit4 => Action::ReviewPracticeReception,
            KeyCode::Digit5 => Action::ReviewPracticeClosure,
            KeyCode::Digit6 => Action::DefensiveReview,
            KeyCode::Digit7 => Action::DefensiveClose,
            KeyCode::Digit8 => Action::DefensiveDetails,
            _ => return false,
        };
        if repeat || !self.game.playing() || self.quit_failed || player_destroyed(&self.game.world)
        {
            return true;
        }
        if let Some(menu) = self
            .docked
            .as_mut()
            .filter(|menu| menu.active(&self.game.world))
        {
            if !self.commander_open && menu.search_active() {
                return true;
            }
            if menu.review_pending() {
                menu.feedback("Confirm or cancel the current station review first".into());
                self.request_redraw();
                return true;
            }
            menu.close();
        }
        if self.commander_open {
            self.leave_commander();
        }
        self.notice
            .set(self.game.command(action).unwrap_or_else(|error| error));
        self.request_redraw();
        true
    }

    fn keyboard_input(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: winit::event::KeyEvent,
        is_synthetic: bool,
    ) {
        if self.consume_synthetic_fire_input(event.physical_key, event.state, is_synthetic) {
            return;
        }
        if self.quit_confirmation && is_synthetic {
            return;
        }
        if let Some(code) = self.route_keyboard(
            event.physical_key,
            event.state,
            event.repeat,
            event.text.as_deref(),
        ) {
            self.key(code, event_loop);
        }
        self.publish_audio(false);
    }

    fn consume_synthetic_fire_input(
        &mut self,
        physical_key: PhysicalKey,
        state: ElementState,
        is_synthetic: bool,
    ) -> bool {
        if !is_synthetic || !matches!(physical_key, PhysicalKey::Code(code) if fire_key(code)) {
            return false;
        }
        if state == ElementState::Pressed {
            // Refocus may replay the trigger before visibility or modifier events arrive.
            // Keep this state through input resets until a real release arrives.
            self.replayed_fire_down = true;
        }
        self.keys.retain(|&code| !fire_key(code));
        self.held_fire_intent = FireIntent::Idle;
        self.request_redraw();
        true
    }

    // Route held input and menu text without constructing a window or an event loop.
    fn route_keyboard(
        &mut self,
        physical_key: PhysicalKey,
        state: ElementState,
        repeat: bool,
        text: Option<&str>,
    ) -> Option<KeyCode> {
        // A shortcut must not rearm a trigger after another input replaced its fit.
        self.held_fire_intent
            .cancel_unfitted_combat(&self.game.world);
        let PhysicalKey::Code(code) = physical_key else {
            return None;
        };
        if fire_key(code) {
            if state == ElementState::Released || (cfg!(windows) && !repeat) {
                // On Windows the native repeat flag distinguishes a new press from a held key
                // even if the focus replay sampled that press before its event arrived.
                self.replayed_fire_down = false;
            } else if self.replayed_fire_down
                && self.game.world.snapshot().mode == FlightMode::Flight
            {
                return None;
            }
        }
        if self.quit_confirmation {
            if state == ElementState::Released {
                self.release_flight_key(code);
                return None;
            }
            return (self.focused && !self.occluded && !repeat).then_some(code);
        }
        if self.game.is_internal_validation() {
            return self.route_validation_keyboard(code, state, repeat);
        }
        if state == ElementState::Pressed
            && self.focused
            && !self.occluded
            && self.route_profile_shortcut(code, repeat)
        {
            return None;
        }
        if self.game.is_medusa_preview() {
            return self.route_preview_keyboard(code, state, repeat);
        }
        if state == ElementState::Released {
            self.release_flight_key(code);
            return None;
        }
        if !self.focused || self.occluded {
            return None;
        }
        if self.mission_manager_key(code, repeat)
            || self.route_occupied_cut(code, repeat)
            || self.expedition_key(code, repeat)
            || self.flight_route_key(code, repeat)
            || self.route_audio_toggle(code, repeat)
            || self.route_help(code, repeat, text)
            || self.route_xyzzy(code, repeat)
        {
            return None;
        }
        if self.route_docked_menu_text(code, repeat, text) {
            return None;
        }
        if self.route_training_shortcut(code, repeat) {
            return None;
        }
        if self.commander_open {
            return (!repeat).then_some(code);
        }
        if self.route_docked_review_key(code, repeat) {
            return None;
        }
        if repeat
            && !(self.menu_active()
                && matches!(
                    code,
                    KeyCode::ArrowUp
                        | KeyCode::ArrowDown
                        | KeyCode::PageUp
                        | KeyCode::PageDown
                        | KeyCode::Backspace
                ))
        {
            return None;
        }
        if fire_key(code) && !self.fire_held() {
            if self.simulation_active() && self.game.world.snapshot().mode == FlightMode::Flight {
                if self.press_flight_trigger(code) {
                    return None;
                }
            } else {
                // A trigger pressed before launch or while paused requires a fresh press.
                self.held_fire_intent = FireIntent::Idle;
            }
        }
        if !self.menu_active() {
            self.keys.insert(code);
        }
        Some(code)
    }

    fn route_validation_keyboard(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
    ) -> Option<KeyCode> {
        #[cfg(feature = "medusa-contact-validation")]
        if self.game.world.medusa_validation_frame().is_some() {
            return self.medusa_validation_keyboard(code, state, repeat);
        }
        self.keys.clear();
        self.held_fire_intent = FireIntent::Contextual;
        (state == ElementState::Pressed
            && self.focused
            && !self.occluded
            && !repeat
            && matches!(
                code,
                KeyCode::Escape | KeyCode::KeyQ | KeyCode::KeyP | KeyCode::Period
            ))
        .then_some(code)
    }

    fn route_preview_keyboard(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
    ) -> Option<KeyCode> {
        if state == ElementState::Released {
            self.release_flight_key(code);
            return None;
        }
        if !self.focused || self.occluded || repeat {
            return None;
        }
        let held = matches!(
            code,
            KeyCode::ArrowUp
                | KeyCode::ArrowDown
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::KeyA
                | KeyCode::KeyD
                | KeyCode::Comma
                | KeyCode::Period
                | KeyCode::Slash
        );
        if held {
            self.keys.insert(code);
        }
        Some(code)
    }

    fn release_flight_key(&mut self, code: KeyCode) {
        self.keys.remove(&code);
        if fire_key(code) && !self.fire_held() {
            self.held_fire_intent = FireIntent::Contextual;
        }
        if emp_key(code) && !self.keys.iter().copied().any(emp_key) && self.occupied_cut.is_none() {
            self.cancel_emp_input();
        }
    }

    fn route_docked_menu_text(&mut self, code: KeyCode, repeat: bool, text: Option<&str>) -> bool {
        if self.menu_active()
            && self.docked.as_ref().is_some_and(Docked::search_active)
            && let Some(text) = text.filter(|s| s.chars().all(|c| !c.is_control()))
        {
            self.menu_input(ui::Input::Text(text.to_string()));
            return true;
        }
        if self.menu_active() && self.docked.as_ref().is_some_and(Docked::benchmark_open) {
            if !repeat || matches!(code, KeyCode::PageUp | KeyCode::PageDown) {
                let shift = self.modifiers.shift_key();
                if let Some(menu) = &self.docked
                    && let Some(key) = crate::docked::key(code, shift, menu.screen())
                {
                    self.menu_input(ui::Input::Key(key));
                }
            }
            return true;
        }
        false
    }

    fn route_docked_review_key(&mut self, code: KeyCode, repeat: bool) -> bool {
        if code == KeyCode::Digit7
            && self.menu_active()
            && let Some(menu) = self
                .docked
                .as_mut()
                .filter(|menu| matches!(menu.screen(), ui::Screen::Trading | ui::Screen::Galaxy))
        {
            if !repeat {
                match menu.open_trade_lesson(&mut self.game) {
                    Ok(message) => self.notice.set(message),
                    Err(error) => menu.feedback(error),
                }
                self.request_redraw();
            }
            return true;
        }
        if code == KeyCode::KeyP
            && self.menu_active()
            && self
                .docked
                .as_ref()
                .is_some_and(|menu| menu.screen() == ui::Screen::Galaxy)
        {
            if !repeat {
                self.menu_input(ui::Input::Key(ui::Key::ProfitScan));
            }
            return true;
        }
        false
    }

    fn press_flight_trigger(&mut self, code: KeyCode) -> bool {
        if !self.menu_active() {
            self.keys.insert(code);
        }
        if self.weapon_only {
            self.held_fire_intent = FireIntent::Idle;
            let world = &self.game.world;
            if local_flight(world) {
                if automatic_mining_selected(world) {
                    self.notice
                        .set("Clear the automated mining target before firing".into());
                    self.request_redraw();
                } else if let Some(laser) = world.selected_laser_snapshot() {
                    self.held_fire_intent = FireIntent::Weapon {
                        item: laser.fitted_item_id,
                        view: world.selected_laser_view(),
                    };
                } else {
                    self.notice.set("No laser fitted for this view".into());
                    self.request_redraw();
                }
            }
            return false;
        }
        self.held_fire_intent = match self.requested_front_mining_combat() {
            Some(_) if automatic_mining_selected(&self.game.world) => {
                self.notice
                    .set("Clear the scanner target before firing the Mining Laser".into());
                self.request_redraw();
                FireIntent::Idle
            }
            Some(item) if local_flight(&self.game.world) => FireIntent::FrontMiningCombat(item),
            Some(_) => FireIntent::Idle,
            None => FireIntent::Contextual,
        };
        if self.held_fire_intent == FireIntent::Contextual
            && let Some(work) = self.use_manual_tool()
        {
            self.held_fire_intent = FireIntent::ManualWork(work);
            return true;
        }
        false
    }

    fn requested_front_mining_combat(&self) -> Option<u64> {
        if self.modifiers != ModifiersState::SHIFT {
            return None;
        }
        front_mining_item(&self.game.world)
    }

    fn fire_intent(&self) -> FireIntent {
        if !self.fire_held() {
            FireIntent::Idle
        } else {
            self.held_fire_intent
        }
    }

    fn fire_held(&self) -> bool {
        self.keys.iter().copied().any(fire_key)
    }

    fn modifiers_changed(&mut self, modifiers: ModifiersState) {
        let showed_combat_sight = self.shows_front_mining_combat_sight();
        self.modifiers = modifiers;
        if modifiers != ModifiersState::SHIFT
            && matches!(self.held_fire_intent, FireIntent::FrontMiningCombat(_))
        {
            self.held_fire_intent = FireIntent::Idle;
        }
        if showed_combat_sight != self.shows_front_mining_combat_sight() {
            self.request_redraw();
        }
    }

    fn shows_front_mining_combat_sight(&self) -> bool {
        if self.replayed_fire_down {
            return false;
        }
        if self.fire_held() {
            self.fire_intent().uses_combat_override(&self.game.world)
        } else {
            self.requested_front_mining_combat().is_some()
                && local_flight(&self.game.world)
                && !automatic_mining_selected(&self.game.world)
        }
    }

    fn cockpit_trigger(&self) -> FlightTrigger {
        if self.weapon_only || self.shows_front_mining_combat_sight() {
            FlightTrigger::MountedLaser
        } else if let FireIntent::ManualWork(work) = self.fire_intent()
            && self.game.world.selected_laser_view() == FlightView::Front
        {
            FlightTrigger::Manual(work)
        } else {
            FlightTrigger::current(&self.game.world)
        }
    }

    fn build_docked_frame(
        active: bool,
        viewport: impl FnOnce() -> Option<[f64; 2]>,
        menu: Option<&mut Docked>,
        world: &World,
        elapsed: f64,
    ) -> Result<Option<ui::Frame>, String> {
        if !active {
            return Ok(None);
        }
        let viewport = viewport().and_then(|[width, height]| ui::Viewport::new(width, height));
        match (menu, viewport) {
            (Some(menu), Some(viewport)) => {
                menu.build_frame(world, viewport, elapsed).map(|mut frame| {
                    if world.xyzzy_snapshot().is_some_and(|state| state.active)
                        && let Some(title) = frame.labels.first_mut()
                    {
                        title.text = format!("CLARKE / XYZZY | {}", title.text);
                    }
                    Some(frame)
                })
            }
            _ => Ok(None),
        }
    }

    fn docked_frame(
        &mut self,
        elapsed: f64,
        viewport: impl FnOnce(Option<&Renderer>) -> Option<[f64; 2]>,
    ) -> Result<Option<ui::Frame>, String> {
        let renderer = self.renderer.as_ref();
        if self.commander_open {
            return Ok(viewport(renderer)
                .and_then(|[width, height]| ui::Viewport::new(width, height))
                .map(|viewport| {
                    ui::commander_frame(
                        &self.game,
                        viewport,
                        self.notice
                            .text
                            .as_deref()
                            .or_else(|| self.tracking_label()),
                        if let Some(review) = self.glass_review {
                            ui::CommanderDesk::Glass(review.action())
                        } else if self.venn_review.is_some() {
                            ui::CommanderDesk::Venn
                        } else if self.contribution_review.is_some() {
                            ui::CommanderDesk::Contribution
                        } else if let Some(review) = self.survey_review {
                            ui::CommanderDesk::Survey(review)
                        } else {
                            ui::CommanderDesk::Standard
                        },
                        self.extraction_review,
                        self.pell_review,
                        self.isolation_review,
                    )
                }));
        }
        if let Some(menu) = &mut self.docked
            && let Err(error) = menu.refresh_freight_berth(&mut self.game)
        {
            menu.feedback(error);
        }
        Self::build_docked_frame(
            self.menu_active(),
            || viewport(renderer),
            self.docked.as_mut(),
            &self.game.world,
            elapsed,
        )
    }

    fn prepare_presentation(
        &mut self,
        active: bool,
        pulse_notice: Option<&str>,
        elapsed: f64,
        viewport: impl FnOnce(Option<&Renderer>) -> Option<[f64; 2]>,
    ) -> Result<PreparedPresentation, String> {
        let notice = if self.notice.urgent || self.quit_failed || player_destroyed(&self.game.world)
        {
            self.notice.text.as_deref().or(pulse_notice)
        } else {
            pulse_notice.or(self.notice.text.as_deref())
        };
        if self.game.playing()
            && self.game.world.snapshot().mode != FlightMode::Docked
            && let Some(message) = notice
            && self.last_flight_notice.as_deref() != Some(message)
        {
            self.last_flight_notice = Some(message.to_owned());
        }
        let mining_cue = if notice.is_none() && !self.game.session.hud_panel_open() {
            self.active_mining_cue()
        } else {
            None
        };
        let hud_lines = self.game.lines(
            active,
            notice
                .or(mining_cue.as_deref())
                .or_else(|| self.tracking_label()),
        );
        if self
            .help
            .as_ref()
            .is_some_and(|panel| panel.title == crate::help::FLIGHT_STATUS)
        {
            self.help = Some(self.flight_status_panel());
        }
        let docked_frame =
            self.docked_frame(if self.modal_open() { 0.0 } else { elapsed }, viewport)?;
        Ok(PreparedPresentation {
            hud_lines,
            docked_frame,
        })
    }

    fn route_presentation(
        prepared: Result<PreparedPresentation, String>,
        fail: impl FnOnce(String),
    ) -> Option<PreparedPresentation> {
        match prepared {
            Ok(frame) => Some(frame),
            Err(error) => {
                fail(error);
                None
            }
        }
    }

    fn complete_presentation(
        presented: Result<Presentation, String>,
        docked: &mut Option<Docked>,
        docked_frame: Option<ui::Frame>,
        zero_sized: bool,
        retry_inactive: bool,
        request_redraw: impl FnOnce(),
    ) -> Result<bool, String> {
        match presented {
            Ok(Presentation::Presented) => {
                if let (Some(menu), Some(frame)) = (docked, docked_frame)
                    && frame.screen.is_some()
                {
                    menu.presented(frame);
                }
                Ok(false)
            }
            Ok(Presentation::Skipped) => {
                if retry_inactive && !zero_sized {
                    request_redraw();
                }
                Ok(true)
            }
            Err(error) => Err(error),
        }
    }

    fn advance_for_redraw(&mut self, elapsed: f64) -> FrameAdvance {
        let active = self.simulation_active();
        // Present the current diagnostic snapshot before advancing the World again.
        #[cfg(feature = "medusa-contact-validation")]
        let active = active && self.medusa_redraw_retry.is_none();
        let ticks = self.clock.ticks(elapsed, active);
        self.advance_frame(active, ticks)
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_frame).as_secs_f64();
        self.last_frame = now;
        let frame_refusal = match self.advance_for_redraw(elapsed) {
            FrameAdvance::Continue(refusal) => refusal,
            FrameAdvance::Fatal(error) => {
                self.fail(event_loop, format!("Simulation refused input: {error}"));
                return;
            }
        };
        let active = self.simulation_active();
        let snapshot = self.game.world.snapshot();
        // The beam is a short-lived view of the committed shot, never saved or re-fired.
        self.pulse = self.pulse.filter(|shot| {
            active
                && snapshot.mode == FlightMode::Flight
                && snapshot.tick.saturating_sub(shot.tick) < 5
        });
        // A contact recorded during this catch-up frame takes precedence over beam feedback.
        let pulse_notice =
            self.pulse
                .filter(|_| frame_refusal.is_none())
                .map(|shot| match shot.contact {
                    meridian_core::PulseContact::Feeder { id, .. } => id.role.name(),
                    meridian_core::PulseContact::Pell { id, .. } => id.body.label(),
                    PulseContact::Glass { .. } => "Glass Meridian contact struck",
                    PulseContact::GlassClock { .. } => "Certified Renas clock struck",
                    PulseContact::SurveyMarker { .. } => "Survey marker struck",
                    PulseContact::InductionHull { launch, .. } => {
                        if launch {
                            "Cevilis launch"
                        } else {
                            "Seed ark"
                        }
                    }
                    PulseContact::RescueBody { body, .. } => body.name(),
                    PulseContact::OutlookMarker { .. } => "Orbital Outlook marker struck",
                    PulseContact::AsteroidBlocked { .. } => "Laser blocked by rock",
                    PulseContact::Ore(_) => "Laser struck ore",
                    PulseContact::Npc { .. } => "NPC hull struck",
                    PulseContact::Clear => "Laser fired",
                    PulseContact::Projectile { .. } => "Laser intercepted missile",
                    PulseContact::UtilityStation { .. } => "Dhole Haven hull struck",
                    PulseContact::RecoveryActor { recorder: true, .. } => "CDR-001 struck",
                    PulseContact::RecoveryActor {
                        recorder: false, ..
                    } => "Archive cradle struck",
                    PulseContact::StationBlocked { .. } => {
                        "Station struck | legal incident recorded"
                    }
                    PulseContact::PracticeBeacon {
                        first_hit: true, ..
                    } => "Practice beacon hit",
                    PulseContact::PracticeBeacon {
                        first_hit: false, ..
                    } => "Practice beacon already counted",
                });
        let prepared = self.prepare_presentation(active, pulse_notice, elapsed, |r| {
            r.map(Renderer::logical_viewport)
        });
        let Some(prepared) =
            Self::route_presentation(prepared, |error| self.fail(event_loop, error))
        else {
            return;
        };
        self.draw_prepared_frame(event_loop, active, snapshot, prepared);
    }

    fn frame_title(&self, active: bool, mode: FlightMode) -> String {
        #[cfg(feature = "medusa-contact-validation")]
        if let Some(frame) = self.game.world.medusa_validation_frame() {
            return format!(
                "Meridian INTERNAL MEDUSA / NO SAVE | {} | {}",
                frame.scenario.label(),
                frame.status.label()
            );
        }
        let modal_open = self.modal_open();
        let commander = if self.game.is_internal_validation() {
            "Meridian INTERNAL MULE VALIDATION / NO SAVE"
        } else if self.game.is_medusa_preview() {
            "Meridian SH171 MEDUSA / ISOLATED PREVIEW"
        } else if self
            .game
            .world
            .xyzzy_snapshot()
            .is_some_and(|state| state.active)
        {
            "CLARKE / XYZZY"
        } else {
            "Meridian"
        };
        let mode = if player_destroyed(&self.game.world) {
            "DESTROYED"
        } else if self.commander_open && !self.game.playing() {
            "SAVE RECOVERY"
        } else {
            match mode {
                FlightMode::Docked => "DOCKED",
                FlightMode::Launching => "LAUNCHING",
                FlightMode::Flight => "FLIGHT",
            }
        };
        let inspection = self
            .authored_hulls
            .inspection_record()
            .map(|ship| format!(" | {} [{}]", ship.name, ship.id))
            .unwrap_or_default();
        format!(
            "{commander}{inspection} | {mode} | {} | {}",
            if player_destroyed(&self.game.world) {
                "STOPPED"
            } else if modal_open {
                "MENU"
            } else if self.commander_open {
                "COMMANDER"
            } else if active {
                "RUNNING"
            } else {
                "PAUSED"
            },
            if self.quit_confirmation {
                crate::help::quit_prompt_title(player_destroyed(&self.game.world))
            } else {
                "H / ? Help"
            },
        )
    }

    fn presentation_cockpit(
        &self,
        snapshot: meridian_core::Snapshot,
    ) -> Result<Option<crate::hud::cockpit::Cockpit>, String> {
        if self.game.playing()
            && !self.commander_open
            && !self.game.is_internal_validation()
            && !self.game.is_medusa_preview()
        {
            crate::hud::cockpit::Cockpit::capture_with_trigger(
                &self.game.world,
                snapshot,
                self.cockpit_trigger(),
            )
            .map(Some)
        } else {
            Ok(None)
        }
    }

    fn station_scene(world: &World, snapshot: meridian_core::Snapshot) -> Option<StationScene<'_>> {
        snapshot
            .station
            .zip(world.station_port())
            .map(|(mut pose, port)| {
                let remote_dock = world.at_remote_utility();
                if remote_dock {
                    pose.pose.position = meridian_core::station::remote_utility::OFFSET;
                }
                StationScene {
                    senn_bodies: world
                        .recorder_encounter()
                        .map(|_| (world.recorder_cradle_intact(), world.recorder_in_space())),
                    utility_alive: world
                        .remote_utility_energy_hundredths()
                        .is_some_and(|hp| hp > 0),
                    remote_dock,
                    pose,
                    port,
                    docked: snapshot.mode == FlightMode::Docked,
                }
            })
    }

    fn preview_docked_planet(
        &mut self,
        frame: Option<&crate::docked_screens::Frame>,
    ) -> Result<Option<crate::celestial::Scene>, &'static str> {
        let Some(request) = frame.and_then(|f| f.planets.first()) else {
            return Ok(None);
        };
        self.celestial
            .preview(self.game.world.celestial_snapshot(), request.system)
    }

    fn draw_prepared_frame(
        &mut self,
        event_loop: &ActiveEventLoop,
        active: bool,
        snapshot: meridian_core::Snapshot,
        prepared: PreparedPresentation,
    ) {
        let PreparedPresentation {
            hud_lines,
            docked_frame,
        } = prepared;
        #[cfg(feature = "medusa-contact-validation")]
        let medusa_frame = self.game.world.medusa_validation_frame().filter(|frame| {
            frame.tick == snapshot.tick && self.game.world.medusa_validation_frame_is_current(frame)
        });
        #[cfg(feature = "medusa-contact-validation")]
        let hud_lines = medusa_frame.as_ref().map_or(hud_lines, |frame| {
            medusa_validation::hud(frame, self.paused).into()
        });
        let belt = if snapshot.mode == FlightMode::Flight {
            self.game.world.mining_belt_snapshot()
        } else {
            None
        };
        let traffic = self.game.world.traffic_snapshot();
        let mut cockpit = match self.presentation_cockpit(snapshot) {
            Ok(cockpit) => cockpit,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        self.missile_bodies.clear();
        self.missile_bodies.extend(
            self.game
                .world
                .missile_projectiles()
                .filter(|p| p.ended.is_none()),
        );
        let celestial_scene = match self
            .celestial
            .scene(self.game.world.celestial_snapshot(), snapshot.mode)
        {
            Ok(scene) => scene,
            Err(error) => {
                self.fail(event_loop, error.to_owned());
                return;
            }
        };

        let docked_planet = match self.preview_docked_planet(docked_frame.as_ref()) {
            Ok(scene) => scene,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        let xyzzy_panel = self
            .xyzzy
            .as_ref()
            .map(|menu| menu.panel(&self.game.world, self.notice.text.as_deref()));
        let occupied_panel = self.occupied_cut_panel();
        let route_panel = self
            .flight_routes
            .as_ref()
            .map(flight_routes::Planner::panel)
            .or_else(|| self.expedition.as_ref().map(expedition::Desk::panel))
            .or_else(|| {
                self.manager
                    .as_ref()
                    .map(|m| m.panel(self.tracked.as_ref()))
            });
        let quit_panel = self
            .quit_confirmation
            .then(|| crate::help::Panel::quit_confirmation(player_destroyed(&self.game.world)));
        let overlay = quit_panel
            .as_ref()
            .or(occupied_panel.as_ref())
            .or(route_panel.as_ref())
            .or(self.help.as_ref())
            .or(xyzzy_panel.as_ref());
        let title = self.frame_title(active, snapshot.mode);
        let title = if self.inspection.is_some() {
            format!("MCP Inspection | {title}")
        } else {
            title
        };
        let terminal_visible = self.terminal_cockpit_visible();
        let retry_inactive = (terminal_visible && !self.occluded)
            || quit_panel.is_some()
            || self.help.is_some()
            || self.xyzzy.is_some()
            || occupied_panel.is_some()
            || route_panel.is_some()
            || docked_frame
                .as_ref()
                .is_some_and(|frame| frame.screen.is_none());
        if let Some(renderer) = &mut self.renderer {
            renderer.window.set_title(&title);
            let station = Self::station_scene(&self.game.world, snapshot);
            let mule_frame = self.game.world.mule_actor_snapshot();
            let mule_scene = mule_presentation::current_placement(
                &self.game.world,
                snapshot,
                mule_frame.as_ref(),
            );
            let practice = self.game.world.visible_practice_beacons();
            let outlook: Vec<_> = self
                .game
                .world
                .outlook_markers()
                .into_iter()
                .map(|m| m.pose)
                .chain(self.game.world.survey_markers().into_iter().map(|m| m.pose))
                .chain(
                    self.game
                        .world
                        .glass_meridian_clocks()
                        .into_iter()
                        .map(|clock| clock.pose),
                )
                .collect();
            let rescue = self.game.world.rescue_actors();
            let targeting = Self::target_readout(&self.game.world);
            if let Some(c) = &mut cockpit
                && c.flight.mode != FlightMode::Docked
            {
                c.notice_placement = (!self.game.session.hud_panel_open()).then(|| {
                    self.notice_placement.effective(
                        self.notice.urgent || self.quit_failed || c.destroyed,
                        targeting.is_some(),
                    )
                });
            }
            renderer.set_player_hull(
                self.game.world.player_hull_kind(),
                self.game.is_medusa_preview(),
            );
            renderer.set_flight_view(if self.game.is_internal_validation() {
                self.validation_view
            } else {
                self.game.world.flight_view()
            });
            let draw_started = self.validation_timing.is_some().then(Instant::now);
            let presented = renderer.draw(
                &snapshot,
                station,
                SceneEffects {
                    recovery: &self.game.world.pell_actors(),
                    glass: &self.game.world.glass_bodies(),
                    enron: self.game.world.enron_modules(),
                    feeders: &self.game.world.feeder_actors(),
                    cevilis_actors: self.game.world.wayfarer_cevilis_actors(),
                    ark_pose: self.game.world.wayfarer_ark_pose(),
                    mule: mule_scene,
                    #[cfg(feature = "medusa-contact-validation")]
                    medusa: medusa_frame.as_ref(),
                    traffic: traffic.as_ref(),
                    targeting: targeting.as_ref(),
                    target_details: self.target_details,
                    pulse: self.pulse.as_ref(),
                    mining: belt.as_ref().map(|belt| asteroid_render::Scene {
                        belt,
                        visual: self.mining,
                    }),
                    missiles: &self.missile_bodies,
                    charter: self.game.world.charter_fixtures(),
                    practice: practice.as_ref(),
                    outlook: &outlook,
                    rescue: &rescue,
                    celestial: celestial_scene.as_ref(),
                    docked: docked_frame.as_ref(),
                    docked_planet: docked_planet.as_ref(),
                },
                HudScene {
                    lines: &hud_lines,
                    cockpit: cockpit.as_ref(),
                    help: overlay,
                },
            );
            #[cfg(feature = "medusa-contact-validation")]
            {
                self.medusa_redraw_retry = medusa_frame.as_ref().and_then(|_| {
                    medusa_validation::retry_after_presentation(&presented, Instant::now())
                });
            }
            if let (Some(started), Some(timing)) = (draw_started, &mut self.validation_timing) {
                timing.observe(&presented, started.elapsed());
            }
            if let Some(inspection) = &self.inspection
                && matches!(presented, Ok(Presentation::Presented))
                && (snapshot.mode == FlightMode::Docked
                    || !active
                    || self
                        .last_inspection
                        .is_none_or(|last| last.elapsed().as_millis() >= 100))
            {
                let (state, screen) = crate::mcp::snapshot_views(
                    &self.game.world,
                    docked_frame.as_ref(),
                    overlay.map(|panel| {
                        (
                            panel,
                            renderer.logical_viewport().map(|axis| axis.round() as u32),
                        )
                    }),
                    active,
                );
                inspection.publish(state, screen);
                self.last_inspection = Some(Instant::now());
            }
            let studio_ready = self.help.is_none()
                && self.xyzzy.is_none()
                && self.occupied_cut.is_none()
                && take_studio_ready(
                    &mut self.studio_ready,
                    &self.authored_hulls,
                    docked_frame.as_ref(),
                    &presented,
                );
            match Self::complete_presentation(
                presented,
                &mut self.docked,
                docked_frame,
                renderer.is_zero_sized(),
                retry_inactive,
                || renderer.window.request_redraw(),
            ) {
                Ok(skipped) => {
                    self.record_terminal_presentation(skipped);
                    if studio_ready && !skipped {
                        let mut stdout = std::io::stdout().lock();
                        if let Err(error) = writeln!(stdout, "MERIDIAN_HULL_STUDIO_READY")
                            .and_then(|()| stdout.flush())
                        {
                            self.fail(
                                event_loop,
                                format!("Studio readiness output failed: {error}"),
                            );
                        }
                    }
                }
                Err(error) => self.fail(event_loop, error),
            }
        }
    }

    fn needs_opening_redraw(&self) -> bool {
        #[cfg(feature = "medusa-contact-validation")]
        if self.game.world.medusa_validation_frame().is_some() {
            return true;
        }
        self.commander_open || self.menu_active()
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.resume_audio();
        if self.renderer.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("Meridian - initializing graphics")
            .with_inner_size(winit::dpi::LogicalSize::new(
                DEFAULT_FLIGHT_WINDOW[0],
                DEFAULT_FLIGHT_WINDOW[1],
            ))
            .with_min_inner_size(winit::dpi::LogicalSize::new(
                MIN_WINDOW_LOGICAL[0],
                MIN_WINDOW_LOGICAL[1],
            ));
        let attributes = if self.inspection.is_some() {
            attributes
                .with_title("Meridian MCP Inspection")
                .with_active(false)
        } else {
            attributes
        };
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let attributes = {
            const ICON: &[u8; 64 * 64 * 4] =
                include_bytes!("../assets/branding/meridian-window.rgba");
            let icon = winit::window::Icon::from_rgba(ICON.to_vec(), 64, 64).ok();
            #[cfg(target_os = "windows")]
            {
                use winit::platform::windows::WindowAttributesExtWindows;
                attributes
                    .with_window_icon(icon.clone())
                    .with_taskbar_icon(icon)
            }
            #[cfg(target_os = "linux")]
            attributes.with_window_icon(icon)
        };
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => return self.fail(event_loop, error),
        };
        match pollster::block_on(Renderer::new(
            window,
            event_loop.owned_display_handle(),
            self.authored_hulls.clone(),
            self.inspection.clone(),
        )) {
            Ok(renderer) => self.renderer = Some(renderer),
            Err(error) => self.fail(event_loop, error),
        }
        self.last_frame = Instant::now();
        if self.needs_opening_redraw() {
            self.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if !self.renderer.as_ref().is_some_and(|r| r.window.id() == id) {
            return;
        }
        match event {
            WindowEvent::CloseRequested if self.inspection.is_some() => event_loop.exit(),
            WindowEvent::CloseRequested => self.request_quit(event_loop),
            WindowEvent::Resized(size) => {
                if let Some(menu) = &mut self.docked {
                    menu.discard_frame();
                }
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size);
                    renderer.window.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                self.focus_changed(focused);
            }
            WindowEvent::Occluded(occluded) => {
                self.occlusion_changed(occluded);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers_changed(modifiers.state());
            }
            WindowEvent::CursorMoved { position, .. } if self.focused && !self.occluded => {
                let scale = self
                    .renderer
                    .as_ref()
                    .map_or(1.0, |r| r.window.scale_factor());
                self.pointer([position.x / scale, position.y / scale]);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.focused && !self.occluded => {
                if self.modal_open() {
                    return;
                }
                self.dragging = state == ElementState::Pressed;
                if self.dragging && self.menu_active() {
                    self.menu_input(ui::Input::Click(self.cursor));
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.focused && !self.occluded => {
                let scale = self
                    .renderer
                    .as_ref()
                    .map_or(1.0, |r| r.window.scale_factor());
                self.scroll(match delta {
                    MouseScrollDelta::LineDelta(_, rows) => f64::from(rows),
                    MouseScrollDelta::PixelDelta(point) => point.y / scale / 20.0,
                });
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => self.keyboard_input(event_loop, event, is_synthetic),
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, (): ()) {
        if let Some(inspection) = &self.inspection {
            if inspection.is_closed() {
                event_loop.exit();
            } else {
                self.request_redraw();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.publish_audio(false);
        if self.expire_hud_notice(Instant::now()) {
            self.request_redraw();
        }
        let inspection_poll = self
            .renderer
            .as_mut()
            .and_then(Renderer::poll_inspection_capture);
        if let Some(renderer) = &self.renderer {
            if self.terminal_retry_needed(renderer.is_zero_sized()) {
                renderer.window.request_redraw();
            }
            #[cfg(feature = "medusa-contact-validation")]
            if let Some(deadline) = self.medusa_redraw_retry {
                let (flow, redraw) = medusa_validation::retry_schedule(
                    deadline,
                    Instant::now(),
                    !self.occluded && !renderer.is_zero_sized(),
                );
                event_loop.set_control_flow(flow);
                if redraw {
                    renderer.window.request_redraw();
                }
                return;
            }
            if !self.simulation_active() || renderer.is_zero_sized() {
                let until = self
                    .notice
                    .expires
                    .filter(|_| self.timed_hud_notices() && !renderer.is_zero_sized());
                let wake = until.into_iter().chain(inspection_poll).min();
                event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
            } else {
                event_loop.set_control_flow(ControlFlow::Poll);
                renderer.window.request_redraw();
            }
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.suspend_audio();
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.shutdown_audio();
    }
}

pub fn run() -> Result<(), Box<dyn Error>> {
    run_app(App::new()?)
}

pub(crate) fn run_mcp() -> Result<(), Box<dyn Error>> {
    let scratch = tempfile::Builder::new().prefix("meridian-mcp-").tempdir()?;
    let mut app = App::open_profile(scratch.path().to_path_buf(), Arc::default())?;
    app.inspection = Some(crate::mcp::Inspector::default());
    run_app(app)
}

fn run_app(mut app: App) -> Result<(), Box<dyn Error>> {
    #[cfg(not(target_os = "macos"))]
    let event_loop = EventLoop::new()?;
    #[cfg(target_os = "macos")]
    let event_loop = {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        let mut builder = EventLoop::builder();
        if app.inspection.is_some() {
            builder
                .with_activation_policy(ActivationPolicy::Accessory)
                .with_activate_ignoring_other_apps(false);
        }
        builder.build()?
    };
    if let Some(inspection) = &app.inspection {
        let proxy = event_loop.create_proxy();
        inspection.wake_with(move || {
            let _ = proxy.send_event(());
        });
        inspection.start_stdio()?;
    }
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.error {
        return Err(std::io::Error::other(error).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use meridian_core::{FIXED_DELTA_SECONDS, FlightStart};

    #[test]
    fn held_fire_uses_advanced_ticks_and_respects_core_cadence() {
        let mut world = World::new_commander(123).unwrap_or_else(|error| panic!("{error}"));
        world
            .request_launch(world.snapshot().tick)
            .unwrap_or_else(|error| panic!("{error}"));
        let input = FlightInput::default();
        let mut pulse = None;
        step_frame(
            &mut world,
            input,
            1,
            &mut FireIntent::Idle,
            &mut pulse,
            &mut None,
            || {},
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let pulse_item = world
            .selected_laser_snapshot()
            .unwrap_or_else(|| panic!("missing born Pulse Laser"))
            .fitted_item_id;
        let mut combat = FireIntent::FrontMiningCombat(pulse_item);
        step_frame(
            &mut world,
            input,
            1,
            &mut combat,
            &mut pulse,
            &mut None,
            || panic!("a Mining combat intent cannot fire the fitted Pulse Laser"),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(pulse, None);
        assert_eq!(combat, FireIntent::Idle);
        let tick = world.snapshot().tick;
        step_frame(
            &mut world,
            input,
            0,
            &mut FireIntent::Contextual,
            &mut pulse,
            &mut None,
            || {},
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(pulse, None);
        step_frame(
            &mut world,
            input,
            1,
            &mut FireIntent::Contextual,
            &mut pulse,
            &mut None,
            || {},
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let first = pulse.unwrap_or_else(|| panic!("Held trigger did not fire on the next tick"));
        assert_eq!(first.tick, tick + 1);

        let cooldown = usize::from(meridian_core::PULSE_COOLDOWN_TICKS);
        step_frame(
            &mut world,
            input,
            cooldown - 1,
            &mut FireIntent::Contextual,
            &mut pulse,
            &mut None,
            || {},
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(pulse, Some(first));
        step_frame(
            &mut world,
            input,
            1,
            &mut FireIntent::Contextual,
            &mut pulse,
            &mut None,
            || {},
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            pulse.map(|shot| shot.tick),
            Some(first.tick + cooldown as u64)
        );

        let second = pulse;
        step_frame(
            &mut world,
            input,
            cooldown,
            &mut FireIntent::Idle,
            &mut pulse,
            &mut None,
            || {},
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(pulse, second);
        assert_eq!(
            world
                .pulse_laser_snapshot()
                .map(|laser| laser.cooldown_ticks),
            Some(0)
        );
    }

    #[test]
    fn catch_up_frame_keeps_entry_refusal_after_a_later_clear_tick() {
        let mut world = World::in_flight_at_original_station(FlightStart {
            position: [0.0, 0.0, 260.0],
            orientation: [0.0, 1.0, 0.0, 0.0],
            speed: 9.0,
        })
        .unwrap_or_else(|error| panic!("{error}"));
        for _ in 0..100 {
            let state = world.snapshot();
            if state.position[2] - state.speed * 18.0 * FIXED_DELTA_SECONDS <= 136.32 {
                break;
            }
            world
                .step(FlightInput::default())
                .unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(world.snapshot().motion_refusal, None);
        }
        let before = world.snapshot();
        let notice = step_frame(
            &mut world,
            FlightInput::default(),
            2,
            &mut FireIntent::Idle,
            &mut None,
            &mut None,
            || {},
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let after = world.snapshot();
        assert_eq!(notice, Some(MotionRefusal::EntryConditions));
        assert_eq!(after.motion_refusal, None);
        assert_eq!(after.position, before.position);
        assert_eq!(after.speed, 0.0);
        assert_eq!(after.mode, FlightMode::Flight);
        assert_eq!(after.tick, before.tick + 2);
    }
}

#[cfg(test)]
mod callback_tests;

#[cfg(test)]
mod help_tests;

#[cfg(test)]
mod xyzzy_tests;

#[cfg(test)]
mod authored_hull_tests;
#[cfg(test)]
mod emp_tests;
