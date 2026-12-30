//! A pairing plan is the ordered, pure description of the register packets a
//! receiver pairing flow writes, plus a receiver-model simulator that checks
//! them.
//!
//! A [`ReceiverPairingPlan`] holds one [`PlanStep`] per register write and
//! names the receiver family its steps address. The bytes are never owned
//! here: a step encodes through [`ReceiverRequest::encode`](super::requests),
//! the same encoder the live session and the CLI's `receiver pair --dry-run`
//! use, so a plan cannot disagree with a session about what reaches the wire.
//!
//! [`ReceiverSimulator`] is the receiver model: it accepts or rejects each
//! request the way the real receiver's state machine does — discovery
//! windows open and close, pairing locks open and close, slots exist — with
//! no device, no channel, and no host underneath. [`ReceiverPairingPlan::verify_with`]
//! replays a plan's steps through it, which is the check a dry run and the
//! tests perform instead of touching a receiver.

use super::{ReceiverFamily, requests::ReceiverRequest};

/// One plan step: a label for humans and the request the encoder turns into
/// register bytes. One step is exactly one register write.
#[derive(Clone, Debug)]
pub struct PlanStep {
    label: &'static str,
    request: ReceiverRequest,
}

impl PlanStep {
    /// A step named for dry-run output.
    #[must_use]
    pub const fn new(label: &'static str, request: ReceiverRequest) -> Self {
        Self { label, request }
    }

    /// The step's label, e.g. `"open discovery"`.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        self.label
    }

    /// The request the encoder turns into the step's bytes.
    #[must_use]
    pub const fn request(&self) -> &ReceiverRequest {
        &self.request
    }

    /// The register address and payload this step writes.
    #[must_use]
    pub fn encode(&self) -> super::requests::EncodedRequest {
        self.request.encode()
    }
}

/// The ordered steps a pairing flow writes, and the family they address.
///
/// The flow is data, not execution: [`ReceiverSimulator`] replays it without
/// a device so a plan can be checked before any register is written.
#[derive(Clone, Debug)]
pub struct ReceiverPairingPlan {
    family: ReceiverFamily,
    steps: Vec<PlanStep>,
}

impl ReceiverPairingPlan {
    /// An empty plan for `family`, ready for [`push`](Self::push).
    #[must_use]
    pub const fn new(family: ReceiverFamily) -> Self {
        Self {
            family,
            steps: Vec::new(),
        }
    }

    /// The receiver family the plan's steps address.
    #[must_use]
    pub const fn family(&self) -> ReceiverFamily {
        self.family
    }

    /// The plan's steps, in write order.
    #[must_use]
    pub fn steps(&self) -> &[PlanStep] {
        &self.steps
    }

    /// Appends one step to the end of the plan.
    pub fn push(&mut self, step: PlanStep) {
        self.steps.push(step);
    }

    /// Bolt flow, the session's happy path: open the discovery window, pair
    /// `address`, then close the window.
    ///
    /// `entropy` is the pairing entropy the discovered device advertises —
    /// 20 for a keyboard, 10 for a pointer.
    #[must_use]
    pub fn bolt_pair(
        address: [u8; 6],
        authentication: u8,
        entropy: u8,
        timeout_seconds: u8,
    ) -> Self {
        let mut plan = Self::new(ReceiverFamily::Bolt);
        plan.push(PlanStep::new(
            "open discovery",
            ReceiverRequest::BoltDiscoveryStart { timeout_seconds },
        ));
        plan.push(PlanStep::new(
            "pair device (auto slot)",
            ReceiverRequest::BoltPair {
                address,
                authentication,
                entropy,
            },
        ));
        plan.push(PlanStep::new(
            "close discovery",
            ReceiverRequest::BoltDiscoveryStop { timeout_seconds },
        ));
        plan
    }

    /// Bolt window lifecycle without a device: open the discovery window,
    /// then close it with the same length.
    #[must_use]
    pub fn bolt_discovery(timeout_seconds: u8) -> Self {
        let mut plan = Self::new(ReceiverFamily::Bolt);
        plan.push(PlanStep::new(
            "open discovery",
            ReceiverRequest::BoltDiscoveryStart { timeout_seconds },
        ));
        plan.push(PlanStep::new(
            "close discovery",
            ReceiverRequest::BoltDiscoveryStop { timeout_seconds },
        ));
        plan
    }

    /// Remove `slot`'s device from a Bolt receiver.
    #[must_use]
    pub fn bolt_unpair(slot: u8) -> Self {
        let mut plan = Self::new(ReceiverFamily::Bolt);
        plan.push(PlanStep::new(
            "remove slot",
            ReceiverRequest::BoltUnpair { slot },
        ));
        plan
    }

    /// Unifying flow, the session's happy path: open the pairing lock, let
    /// a device link, then close it with the same length.
    #[must_use]
    pub fn unifying_pair(timeout_seconds: u8) -> Self {
        let mut plan = Self::new(ReceiverFamily::Unifying);
        plan.push(PlanStep::new(
            "open pairing lock",
            ReceiverRequest::UnifyingLockOpen { timeout_seconds },
        ));
        plan.push(PlanStep::new(
            "close pairing lock",
            ReceiverRequest::UnifyingLockClose,
        ));
        plan
    }

    /// Remove `slot`'s device from a Unifying receiver.
    #[must_use]
    pub fn unifying_unpair(slot: u8) -> Self {
        let mut plan = Self::new(ReceiverFamily::Unifying);
        plan.push(PlanStep::new(
            "remove slot",
            ReceiverRequest::UnifyingUnpair { slot },
        ));
        plan
    }

    /// The register bytes every step writes, in write order.
    #[must_use]
    pub fn encode(&self) -> Vec<super::requests::EncodedRequest> {
        self.steps.iter().map(PlanStep::encode).collect()
    }

    /// Replays every step through `sim`, which answers as the receiver would.
    /// The first rejected step stops the replay.
    pub fn verify_with(&self, sim: &mut ReceiverSimulator) -> Result<Verification, PlanError> {
        for (index, step) in self.steps.iter().enumerate() {
            sim.accept(step.request()).map_err(|reject| match reject {
                SimulatorReject::WrongFamily { request } => PlanError::WrongFamily {
                    step: index,
                    request,
                },
                SimulatorReject::Rejected { reason } => PlanError::Rejected {
                    step: index,
                    reason,
                },
            })?;
        }
        Ok(Verification {
            steps_checked: self.steps.len(),
        })
    }
}

/// How many of a plan's steps a simulator accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verification {
    /// The steps the simulator accepted, in order.
    pub steps_checked: usize,
}

/// Why the receiver model turned a request away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SimulatorReject {
    /// The request belongs to the other receiver family.
    #[error("{request} request on a receiver model without it")]
    WrongFamily {
        /// The family the request's register belongs to: `Bolt` or `Unifying`.
        request: &'static str,
    },
    /// The receiver model refused the request.
    #[error("{reason}")]
    Rejected {
        /// What the model rejected.
        reason: &'static str,
    },
}

/// A plan whose steps failed the receiver model, with the step index that did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    /// A step's request belongs to a family the simulated receiver is not.
    #[error("step {step} is not written by {request} receivers")]
    WrongFamily {
        /// Zero-based index of the offending step.
        step: usize,
        /// The family the request's register belongs to.
        request: &'static str,
    },
    /// The receiver model rejected a step's request.
    #[error("step {step} was rejected: {reason}")]
    Rejected {
        /// Zero-based index of the offending step.
        step: usize,
        /// What the model rejected.
        reason: &'static str,
    },
}

/// A receiver model that answers pairing requests the way the real one does:
/// discovery windows and pairing locks open, run, and close; slots hold
/// devices; requests outside the receiver's family are refused. It is pure —
/// no device, no channel, no host.
#[derive(Clone, Copy, Debug)]
pub struct ReceiverSimulator {
    family: ReceiverFamily,
    /// Bolt: the window length the discovery register was opened with.
    bolt_window: Option<u8>,
    /// Unifying: whether the pairing lock is open.
    unifying_lock_open: bool,
}

impl ReceiverSimulator {
    /// A simulator for receivers of `family`.
    #[must_use]
    pub const fn new(family: ReceiverFamily) -> Self {
        Self {
            family,
            bolt_window: None,
            unifying_lock_open: false,
        }
    }

    /// The family this simulator answers for.
    #[must_use]
    pub const fn family(&self) -> ReceiverFamily {
        self.family
    }

    /// Runs `plan`'s steps through this simulator.
    pub fn run(&mut self, plan: &ReceiverPairingPlan) -> Result<Verification, PlanError> {
        plan.verify_with(self)
    }

    /// Answers one request: `Ok` when this receiver's state model accepts it.
    pub fn accept(&mut self, request: &ReceiverRequest) -> Result<(), SimulatorReject> {
        match *request {
            ReceiverRequest::BoltDiscoveryStart { timeout_seconds } => {
                self.expect_family(ReceiverFamily::Bolt, "Bolt")?;
                if self.bolt_window.is_some() {
                    return reject("the discovery window is already open");
                }
                self.bolt_window = Some(timeout_seconds);
                Ok(())
            }
            ReceiverRequest::BoltDiscoveryStop { timeout_seconds } => {
                self.expect_family(ReceiverFamily::Bolt, "Bolt")?;
                match self.bolt_window {
                    None => reject("no discovery window is open"),
                    Some(opened) if opened == timeout_seconds => {
                        self.bolt_window = None;
                        Ok(())
                    }
                    Some(_) => reject("the stop closes a different window than the one it opened"),
                }
            }
            ReceiverRequest::BoltPair { entropy, .. } => {
                self.expect_family(ReceiverFamily::Bolt, "Bolt")?;
                if self.bolt_window.is_none() {
                    reject("the discovery window is not open")
                } else if entropy > 20 {
                    reject("the pairing entropy exceeds twenty bits")
                } else {
                    Ok(())
                }
            }
            ReceiverRequest::BoltCancel => {
                self.expect_family(ReceiverFamily::Bolt, "Bolt")?;
                if self.bolt_window.is_none() {
                    reject("there is no discovery window to cancel")
                } else {
                    self.bolt_window = None;
                    Ok(())
                }
            }
            ReceiverRequest::BoltUnpair { slot } => {
                self.expect_family(ReceiverFamily::Bolt, "Bolt")?;
                Self::slot_ok(slot)
            }
            ReceiverRequest::UnifyingLockOpen { timeout_seconds: _ } => {
                self.expect_family(ReceiverFamily::Unifying, "Unifying")?;
                if self.unifying_lock_open {
                    return reject("the pairing lock is already open");
                }
                self.unifying_lock_open = true;
                Ok(())
            }
            ReceiverRequest::UnifyingLockClose => {
                self.expect_family(ReceiverFamily::Unifying, "Unifying")?;
                if self.unifying_lock_open {
                    self.unifying_lock_open = false;
                    Ok(())
                } else {
                    reject("the pairing lock is not open")
                }
            }
            ReceiverRequest::UnifyingUnpair { slot } => {
                self.expect_family(ReceiverFamily::Unifying, "Unifying")?;
                Self::slot_ok(slot)
            }
        }
    }

    /// `Err` when the request is not this simulator's family.
    fn expect_family(
        self,
        family: ReceiverFamily,
        name: &'static str,
    ) -> Result<(), SimulatorReject> {
        (self.family == family)
            .then_some(())
            .ok_or(SimulatorReject::WrongFamily { request: name })
    }

    fn slot_ok(slot: u8) -> Result<(), SimulatorReject> {
        (1..=crate::slots::MAX_SLOTS)
            .contains(&slot)
            .then_some(())
            .ok_or(SimulatorReject::Rejected {
                reason: "the slot is outside the receiver's capacity",
            })
    }
}

fn reject(reason: &'static str) -> Result<(), SimulatorReject> {
    Err(SimulatorReject::Rejected { reason })
}

#[cfg(test)]
mod tests {
    use super::{
        super::registers::{BOLT_DISCOVERY, BOLT_PAIRING, UNIFYING_PAIRING},
        *,
    };
    use crate::slots::MAX_SLOTS;

    #[test]
    fn bolt_pair_plan_encodes_through_the_shared_encoders() {
        let plan =
            ReceiverPairingPlan::bolt_pair([0xde, 0xad, 0xbe, 0xef, 0x01, 0x02], 0x11, 20, 7);
        assert_eq!(
            plan.steps().iter().map(PlanStep::label).collect::<Vec<_>>(),
            [
                "open discovery",
                "pair device (auto slot)",
                "close discovery"
            ],
        );
        assert_eq!(
            plan.encode(),
            vec![
                ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 }.encode(),
                ReceiverRequest::BoltPair {
                    address: [0xde, 0xad, 0xbe, 0xef, 0x01, 0x02],
                    authentication: 0x11,
                    entropy: 20,
                }
                .encode(),
                ReceiverRequest::BoltDiscoveryStop { timeout_seconds: 7 }.encode(),
            ]
        );
        let registers: Vec<u8> = plan.encode().iter().map(|r| r.register).collect();
        assert_eq!(
            registers,
            vec![BOLT_DISCOVERY, BOLT_PAIRING, BOLT_DISCOVERY],
            "Bolt steps must write only the Bolt discovery and pairing registers",
        );
    }

    #[test]
    fn unifying_pair_plan_encodes_through_the_shared_encoders() {
        let plan = ReceiverPairingPlan::unifying_pair(7);
        assert_eq!(
            plan.encode(),
            vec![
                ReceiverRequest::UnifyingLockOpen { timeout_seconds: 7 }.encode(),
                ReceiverRequest::UnifyingLockClose.encode(),
            ]
        );
        assert!(
            plan.encode()
                .iter()
                .all(|encoded| encoded.register == UNIFYING_PAIRING),
            "Unifying steps must write only the Unifying pairing register",
        );
    }

    #[test]
    fn bolt_pair_plan_pair_with_auto_slot() {
        // The pair request is the encoder's job; the plan carries it through.
        let plan = ReceiverPairingPlan::bolt_pair([0u8; 6], 0, 10, 7);
        let pair = &plan.steps()[1];
        assert!(matches!(
            pair.request(),
            ReceiverRequest::BoltPair {
                address: [0, 0, 0, 0, 0, 0],
                authentication: 0,
                entropy: 10,
            }
        ));
    }

    #[test]
    fn bolt_pair_plan_verifies_on_the_simulator() {
        let plan = ReceiverPairingPlan::bolt_pair([0u8; 6], 0x11, 10, 7);
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        let verification = sim.run(&plan).expect("the Bolt plan is a valid flow");
        assert_eq!(verification, Verification { steps_checked: 3 });
        assert_eq!(sim.family(), ReceiverFamily::Bolt);
    }

    #[test]
    fn unifying_pair_plan_verifies_on_the_simulator() {
        let plan = ReceiverPairingPlan::unifying_pair(7);
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Unifying);
        let verification = sim.run(&plan).expect("the Unifying plan is a valid flow");
        assert_eq!(verification, Verification { steps_checked: 2 });
    }

    #[test]
    fn bolt_plans_verify_on_the_bolt_simulator() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        for plan in [
            ReceiverPairingPlan::bolt_discovery(7),
            ReceiverPairingPlan::bolt_unpair(3),
        ] {
            assert_eq!(
                sim.run(&plan)
                    .expect("the Bolt plan is a valid flow")
                    .steps_checked,
                plan.steps().len(),
            );
        }
    }

    #[test]
    fn bolt_plan_on_a_unifying_simulator_is_a_family_mismatch() {
        let plan = ReceiverPairingPlan::bolt_pair([0u8; 6], 0, 10, 7);
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Unifying);
        assert_eq!(
            plan.verify_with(&mut sim),
            Err(PlanError::WrongFamily {
                step: 0,
                request: "Bolt",
            }),
            "a plain plan cannot open a Bolt window on an Unifying receiver",
        );
    }

    #[test]
    fn a_unifying_simulator_rejects_bolt_packets() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Unifying);
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 }),
            Err(SimulatorReject::WrongFamily { request: "Bolt" }),
        );
        assert_eq!(
            sim.accept(&ReceiverRequest::UnifyingLockOpen { timeout_seconds: 7 }),
            Ok(()),
        );
    }

    #[test]
    fn pair_before_the_discovery_window_opens_is_rejected() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltPair {
                address: [0u8; 6],
                authentication: 0,
                entropy: 10,
            }),
            Err(SimulatorReject::Rejected {
                reason: "the discovery window is not open",
            }),
        );
    }

    #[test]
    fn closing_discovery_with_a_different_window_is_rejected() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        sim.accept(&ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 })
            .expect("the window opens");
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltDiscoveryStop { timeout_seconds: 8 }),
            Err(SimulatorReject::Rejected {
                reason: "the stop closes a different window than the one it opened",
            }),
        );
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltDiscoveryStop { timeout_seconds: 7 }),
            Ok(()),
            "the same-length stop closes the window it opened",
        );
    }

    #[test]
    fn cancelling_an_open_window_closes_it() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltCancel),
            Err(SimulatorReject::Rejected {
                reason: "there is no discovery window to cancel",
            }),
        );
        sim.accept(&ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 })
            .expect("the window opens");
        assert_eq!(sim.accept(&ReceiverRequest::BoltCancel), Ok(()));
        // The window is gone, so a second start is the first accepted one.
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 9 }),
            Ok(()),
        );
    }

    #[test]
    fn unpair_requires_a_slot_the_receiver_can_address() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltUnpair { slot: 0 }),
            Err(SimulatorReject::Rejected {
                reason: "the slot is outside the receiver's capacity",
            }),
        );
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltUnpair {
                slot: MAX_SLOTS + 1
            }),
            Err(SimulatorReject::Rejected {
                reason: "the slot is outside the receiver's capacity",
            }),
        );
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltUnpair { slot: MAX_SLOTS }),
            Ok(())
        );
    }

    #[test]
    fn entropy_beyond_twenty_bits_is_rejected() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        sim.accept(&ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 })
            .expect("the window opens");
        assert_eq!(
            sim.accept(&ReceiverRequest::BoltPair {
                address: [0u8; 6],
                authentication: 0,
                entropy: 21,
            }),
            Err(SimulatorReject::Rejected {
                reason: "the pairing entropy exceeds twenty bits",
            }),
        );
    }

    #[test]
    fn unifying_lock_open_is_a_pair_once_and_close_needs_it_open() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Unifying);
        assert_eq!(
            sim.accept(&ReceiverRequest::UnifyingLockClose),
            Err(SimulatorReject::Rejected {
                reason: "the pairing lock is not open",
            }),
        );
        sim.accept(&ReceiverRequest::UnifyingLockOpen { timeout_seconds: 7 })
            .expect("the lock opens");
        assert_eq!(
            sim.accept(&ReceiverRequest::UnifyingLockOpen { timeout_seconds: 7 }),
            Err(SimulatorReject::Rejected {
                reason: "the pairing lock is already open",
            }),
        );
        assert_eq!(sim.accept(&ReceiverRequest::UnifyingLockClose), Ok(()));
    }

    #[test]
    fn empty_plan_verifies_without_steps() {
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        let plan = ReceiverPairingPlan::new(ReceiverFamily::Bolt);
        assert_eq!(
            sim.run(&plan),
            Ok(Verification { steps_checked: 0 }),
            "an empty flow has nothing for the receiver model to refuse",
        );
    }

    #[test]
    fn a_failing_step_stops_the_replay() {
        let mut plan = ReceiverPairingPlan::new(ReceiverFamily::Bolt);
        plan.push(PlanStep::new(
            "pair device",
            ReceiverRequest::BoltPair {
                address: [0u8; 6],
                authentication: 0,
                entropy: 10,
            },
        ));
        plan.push(PlanStep::new(
            "open discovery",
            ReceiverRequest::BoltDiscoveryStart { timeout_seconds: 7 },
        ));
        let mut sim = ReceiverSimulator::new(ReceiverFamily::Bolt);
        assert_eq!(
            plan.verify_with(&mut sim),
            Err(PlanError::Rejected {
                step: 0,
                reason: "the discovery window is not open",
            }),
        );
    }
}
