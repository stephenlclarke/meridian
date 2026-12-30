//! Ordered encounters from the six authored campaign walkthroughs.
//! An ordinal identifies a specific object and operation within one commission.
use super::settlement::Flow;
use super::*;
use crate::GlassBody::{
    GlassCargo, GlassDrone, GlassFreighter, GlassLaunch, GlassProbe, GlassRig, GlassShip,
    GlassSignal,
};
use Kind::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Desk,
    Ready,
    Transfer(Flow, u16),
    Decide(&'static str, &'static str),
    Scan,
    Work,
    Consent,
    Recover,
    Dispatch,
    Escort,
    Receive,
    Final,
}
#[derive(Clone, Copy)]
pub(super) struct Step {
    pub port: u16,
    pub action: Kind,
    pub text: &'static str,
    pub body: crate::GlassBody,
    pub load: i16,
    pub branch: u8,
}
const fn at(port: u16, action: Kind, text: &'static str) -> Step {
    Step {
        port,
        action,
        text,
        load: 0,
        branch: 0,
        body: GlassSignal,
    }
}
impl Step {
    const fn load(mut self, mass: i16) -> Self {
        self.load = mass;
        self
    }
    const fn body(mut self, b: crate::GlassBody) -> Self {
        self.body = b;
        self
    }
    const fn only(mut self, b: u8) -> Self {
        self.branch = b;
        self
    }
    pub fn space(self) -> bool {
        !matches!(
            self.action,
            Desk | Decide(..) | Receive | Transfer(..) | Final
        )
    }
}
pub(super) struct Story {
    pub id: &'static str,
    pub title: &'static str,
    pub clue: &'static str,
    pub galaxy: u8,
    pub visits: usize,
    pub sales: usize,
    pub reward: u32,
    pub steps: &'static [Step],
}
impl Story {
    pub fn site(&self, step: Step) -> SystemId {
        SystemId {
            galaxy: self.galaxy,
            system: step.port,
        }
    }
}
pub(super) const STORIES: [Story; 6] = [
    Story {
        id: "C02",
        title: "A Choir Beneath the Static",
        clue: "choir-silent-voice",
        galaxy: 3,
        visits: 4,
        sales: 0,
        reward: 64000,
        steps: &[
            at(
                40,
                Scan,
                "Identify the Larvaal drone with Identification targeting",
            )
            .body(GlassDrone),
            at(
                40,
                Desk,
                "Holt | Investigate the repeating pause. Bring a scanner and one free tonne.",
            ),
            at(249, Scan, "Calibrate the low reference pulse"),
            at(249, Scan, "Compare the middle reference pulse"),
            at(
                249,
                Scan,
                "Check the high pulse. All three pause on the third beat.",
            ),
            at(
                78,
                Recover,
                "Recover the sealed phase collector from the dead relay",
            )
            .body(GlassCargo)
            .load(1),
            at(
                109,
                Desk,
                "Vale | Exchange the collector for repair culture. The pause is a greeting.",
            ),
            at(
                184,
                Work,
                "Transfer the culture to the probe and restore its resonator",
            )
            .body(GlassProbe)
            .load(-1),
            at(127, Scan, "Listen at the near gathering point"),
            at(127, Scan, "Listen above the gathering"),
            at(127, Scan, "Listen aft. The answer has a deliberate gap."),
            at(
                132,
                Scan,
                "Trace the uninterrupted imitation to its copied certificate",
            ),
            at(
                132,
                Decide(
                    "Broadcast the forged certificate",
                    "Disable the unmanned transmitter",
                ),
                "Select the response to the imitation",
            ),
            at(
                132,
                Work,
                "Broadcast the mismatched certificate to silence the imitation",
            )
            .only(1),
            at(132, Work, "Disconnect the exposed transmitter component").only(2),
            at(40, Scan, "Transmit the corrected greeting to the gathering").body(GlassDrone),
            at(
                40,
                Decide(
                    "Publish the civilian greeting",
                    "Supervise a listening relay",
                ),
                "Holt | Agree how to share the answer",
            ),
            at(
                40,
                Final,
                "Holt | Record the accord and receive the silent voice",
            ),
        ],
    },
    Story {
        id: "C03",
        title: "The Hollow Manifest",
        clue: "manifest-hidden-imprint",
        galaxy: 1,
        visits: 1,
        sales: 1,
        reward: 56000,
        steps: &[
            at(
                120,
                Desk,
                "Toren | Audit two apparently identical freight claims. Bring targeting and 1 t.",
            ),
            at(
                113,
                Consent,
                "Request the first Onager captain's seal inspection consent",
            )
            .body(GlassFreighter),
            at(113, Scan, "Read the first Onager seal").body(GlassFreighter),
            at(
                113,
                Consent,
                "Request independent consent from the second captain",
            )
            .body(GlassFreighter),
            at(
                113,
                Scan,
                "Read the second Onager seal. Both carry the same master.",
            )
            .body(GlassFreighter),
            at(
                27,
                Desk,
                "Iven | Match the recalled master. Sign for the one tonne laboratory kit.",
            )
            .load(1),
            at(182, Scan, "Measure the first Okapi wake"),
            at(182, Scan, "Measure the split wake"),
            at(
                182,
                Scan,
                "Compare the departure wake with the sealed readings",
            ),
            at(
                34,
                Work,
                "Read the original register with the laboratory kit",
            )
            .body(GlassRig),
            at(34, Work, "Compare the register and seal it in the same kit").body(GlassRig),
            at(
                182,
                Dispatch,
                "Guide the Saiga and the six survivors to Haldator care",
            )
            .body(GlassLaunch),
            at(182, Escort, "Follow the damaged Saiga to the care approach").body(GlassLaunch),
            at(
                182,
                Receive,
                "Ward | Receive all six crew and witness the original log transfer",
            ),
            at(
                113,
                Desk,
                "Auditor | Reconcile both seals, the original register and the crew log",
            ),
            at(
                27,
                Decide(
                    "Publish the complete custody ledger",
                    "File for tribunal restitution",
                ),
                "Iven | Resolve the duplicate claims",
            ),
            at(
                120,
                Desk,
                "Toren | Return the sealed loan, register and log together",
            )
            .load(-1),
            at(
                120,
                Final,
                "Toren | Clear both innocent crews and close the audit",
            ),
        ],
    },
    Story {
        id: "C04",
        title: "The Borrowed Voice",
        clue: "voice-unclaimed-channel",
        galaxy: 2,
        visits: 5,
        sales: 0,
        reward: 72000,
        steps: &[
            at(
                20,
                Desk,
                "Dain | Find who is borrowing a dispatcher's voice. Bring one free tonne.",
            ),
            at(
                137,
                Scan,
                "Call one | Check cold cabin, no escape telemetry, duplicate enrolment",
            ),
            at(
                137,
                Scan,
                "Call two | Check empty cabin and matching second stamp",
            ),
            at(
                137,
                Scan,
                "Service beacon | Confirm heat, escape telemetry and living casualty",
            ),
            at(
                56,
                Desk,
                "Renn | Sign for the one tonne independent verifier",
            )
            .load(1),
            at(
                56,
                Desk,
                "Private terminal | Take Sol's statement and enrolment challenge off network",
            ),
            at(56, Dispatch, "Request Sol's departure from the refuge").body(GlassShip),
            at(56, Escort, "Protect Sol's Harrier on the station approach").body(GlassShip),
            at(
                56,
                Receive,
                "Receive Sol at the protected Noserin berth. Keep the refuge secret.",
            ),
            at(
                20,
                Decide("Revoke the compromised key openly", "Send an empty decoy"),
                "Dain | Select a safe operation",
            ),
            at(
                137,
                Work,
                "Revoke the duplicate key and freeze the signed access audit",
            )
            .only(1),
            at(137, Work, "Arm the verified empty decoy").only(2),
            at(
                137,
                Scan,
                "Capture the observer handshake at the passive receiver",
            )
            .only(2),
            at(
                137,
                Work,
                "Revoke the compromised key against the signed handshake",
            )
            .only(2),
            at(
                129,
                Desk,
                "Renn | Compare the clock and challenge. Return the verifier. Seal patient data.",
            )
            .load(-1),
            at(137, Work, "Rekey and test the first empty call"),
            at(137, Work, "Rekey and test the second empty call"),
            at(
                137,
                Work,
                "Test clean routing on the occupied service beacon",
            ),
            at(
                20,
                Final,
                "Dain | File the redacted hearing. Preserve Renn's older reply for PLUGH.",
            ),
        ],
    },
    Story {
        id: "C05",
        title: "The Shattered Wake",
        clue: "wake-before-impact",
        galaxy: 5,
        visits: 3,
        sales: 0,
        reward: 78000,
        steps: &[
            at(
                20,
                Desk,
                "Rell | Trace the spoil stream. Bring targeting and one tonne for Penn's coupler.",
            ),
            at(59, Scan, "Outer watcher one | Plot the heavy train"),
            at(59, Scan, "Outer watcher two | Plot the gravel impact band"),
            at(
                59,
                Scan,
                "Outer watcher three | Sign the warning for Spindle Anchorage",
            ),
            at(
                59,
                Desk,
                "Penn | Collect the emergency coupler at Spindle Anchorage",
            )
            .load(1),
            at(
                59,
                Work,
                "Isolate the mass driver. The moonlet has fractured.",
            ),
            at(
                59,
                Decide(
                    "Deflect heavy bodies with tug anchors",
                    "Catch gravel with a fragment screen",
                ),
                "Emergency radio | Choose a defence",
            ),
            at(59, Work, "Synchronise the first anchor").only(1),
            at(59, Work, "Synchronise the second anchor").only(1),
            at(
                59,
                Work,
                "Transfer coupler and synchronise the third anchor",
            )
            .only(1)
            .load(-1),
            at(59, Work, "Align the first catcher").only(2),
            at(59, Work, "Align the second catcher").only(2),
            at(59, Work, "Transfer coupler and align the final catcher")
                .only(2)
                .load(-1),
            at(
                59,
                Ready,
                "Declare readiness. The impact train will arrive over the next 900 seconds.",
            ),
            at(
                59,
                Scan,
                "Track the primary and redirect it before impact. Survey the damage if too late.",
            ),
            at(
                59,
                Dispatch,
                "Release the relief tender with the survivors and incident record",
            )
            .body(GlassLaunch),
            at(59, Escort, "Escort the tender through the clear corridor").body(GlassLaunch),
            at(
                59,
                Receive,
                "Shelter Dock | Receive the tender and reconcile the manifest",
            ),
            at(
                20,
                Desk,
                "Rell | Deliver the original incident record and relief manifest",
            ),
            at(
                20,
                Desk,
                "Orr | Compare the old curved trace with the driver shutdown",
            ),
            at(20, Final, "Rell | Record the outcome and settle relief"),
        ],
    },
    Story {
        id: "C06",
        title: "The Tithe of Worlds",
        clue: "tithe-unclaimed-reserve",
        galaxy: 6,
        visits: 5,
        sales: 2,
        reward: 96000,
        steps: &[
            at(
                105,
                Desk,
                "Voss | Accept the permanent Hearth Compact mark and investigate Tithe",
            ),
            at(20, Scan, "Log the ore lease"),
            at(20, Scan, "Trace the carrier order"),
            at(20, Scan, "Match the override to the refused allocation"),
            at(
                20,
                Recover,
                "Retrieve the intact core from the disabled drone",
            )
            .body(GlassCargo)
            .load(1),
            at(
                105,
                Desk,
                "Lerr | Return the core. Exchange it for the one tonne programmer.",
            ),
            at(
                105,
                Consent,
                "Register Arlen's food and machinery convoy to Arkarin",
            )
            .body(GlassBody::UnionBison),
            at(
                69,
                Dispatch,
                "Accept the inbound Union convoy into your escort",
            )
            .body(GlassBody::UnionBison),
            at(
                69,
                Escort,
                "Keep Arlen's loaded convoy in range to the receiving approach",
            )
            .body(GlassBody::UnionBison),
            at(
                69,
                Receive,
                "Union | Receive the original food and machinery",
            ),
            at(20, Work, "Release the first ore collar"),
            at(20, Work, "Release the second ore collar"),
            at(20, Work, "Release the third ore collar"),
            at(69, Work, "Restore water intake"),
            at(69, Work, "Restore protected storage"),
            at(69, Work, "Restore local distribution"),
            at(245, Scan, "Trace acquisition"),
            at(245, Scan, "Trace replication"),
            at(245, Scan, "Trace the order return"),
            at(
                105,
                Decide(
                    "Bind Tithe to a voluntary charter",
                    "Sever acquisition and replication",
                ),
                "Voss | Choose the settlement",
            ),
            at(20, Work, "Revoke autonomous ore acquisition").only(1),
            at(20, Scan, "Test ore refusal and a consenting allocation").only(1),
            at(20, Work, "Disable the ore acquisition module").only(2),
            at(20, Work, "Disconnect the ore replication module").only(2),
            at(20, Scan, "Verify the disconnected ore junction").only(2),
            at(69, Work, "Revoke autonomous water acquisition").only(1),
            at(69, Scan, "Test water refusal and a consenting allocation").only(1),
            at(69, Work, "Disable the water acquisition module").only(2),
            at(69, Work, "Disconnect the water replication module").only(2),
            at(69, Scan, "Verify the disconnected water junction").only(2),
            at(245, Work, "Revoke autonomous foundry acquisition").only(1),
            at(
                245,
                Scan,
                "Test foundry refusal and a consenting allocation",
            )
            .only(1),
            at(245, Work, "Disable the foundry acquisition module").only(2),
            at(245, Work, "Disconnect the foundry replication module").only(2),
            at(245, Scan, "Verify the disconnected foundry junction").only(2),
            at(
                105,
                Desk,
                "Lerr | Verify three outcomes and Union delivery. Return the programmer.",
            )
            .load(-1),
            at(
                105,
                Final,
                "Voss | Confirm local control and the older reserve entry",
            ),
        ],
    },
    Story {
        id: "C07",
        title: "The Still Current",
        clue: "current-resting-arc",
        galaxy: 1,
        visits: 1,
        sales: 1,
        reward: 84000,
        steps: &[
            at(
                90,
                Desk,
                "Kest | Investigate the dormant lattice. Bring one free tonne.",
            ),
            at(174, Scan, "Read the supply meter"),
            at(174, Scan, "Measure reservoir growth"),
            at(174, Scan, "Confirm zero reported output at the return"),
            at(
                174,
                Recover,
                "Collect the insulated cell from the unmanned sled",
            )
            .body(GlassCargo)
            .load(1),
            at(
                90,
                Desk,
                "Kest | Return the cell for the original programmer",
            ),
            at(
                174,
                Dispatch,
                "Start the technician rescue along the safe corridor",
            )
            .body(GlassLaunch),
            at(174, Escort, "Escort the occupied technician tender").body(GlassLaunch),
            at(174, Receive, "Receive the technicians at Karrakor"),
            at(159, Scan, "Map the port feedline"),
            at(159, Scan, "Map the keel feedline"),
            at(
                159,
                Scan,
                "Read the archived order on the starboard feedline",
            ),
            at(174, Work, "Install the supply baffle"),
            at(174, Work, "Install the reservoir baffle"),
            at(174, Work, "Install the return baffle"),
            at(
                90,
                Decide("Bound the community buffer", "Recover energy and dismantle"),
                "Kest | Choose the lattice outcome",
            ),
            at(
                174,
                Work,
                "Revoke archived authority and verify a bounded local quota",
            )
            .only(1),
            at(174, Work, "Disable the controller and verify bus isolation").only(2),
            at(
                159,
                Transfer(Flow::Grid, 300),
                "Deliver 300 units to the utility and retain 600 in the bounded buffer",
            )
            .only(1),
            at(
                159,
                Transfer(Flow::Store, 810),
                "Recover 810 units into storage",
            )
            .only(2),
            at(
                159,
                Transfer(Flow::Vent, 90),
                "Safely discharge 90 units and receive the dismantled collectors",
            )
            .only(2),
            at(
                90,
                Desk,
                "Kest | Verify the 900 unit balance and return the programmer",
            )
            .load(-1),
            at(
                90,
                Final,
                "Kest | Confirm utility settlement and record the resting arc",
            ),
        ],
    },
];
