//! Non-Windows stub: Logitech Gaming Software 9.04 is a Windows product, so
//! every probe reports absence.

use crate::lgs::LgsDetection;

pub(super) fn detect() -> LgsDetection {
    LgsDetection::not_probed()
}
