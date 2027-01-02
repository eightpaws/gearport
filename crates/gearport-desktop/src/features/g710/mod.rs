//! G710+ device settings: the agent's `run_g710` control surface, rendered
//! by the settings panel.
//!
//! See [`panel::G710Panel`].
//!
//! Placement: on a G710+ record the panel is the device's main area - the
//! Device tab of the detail screen leads with it (see
//! `crate::app::detail::g710_detail_section`, anchored by the
//! `g710-detail-section` debug selector) at the widest content width, with
//! the info cards following below.

pub mod panel;