//! Keep Aural's helper processes at full speed.
//!
//! Windows runs processes that have no window at a lower clock and on the efficiency
//! cores of hybrid processors, to save power. Aural's speech and writing helpers have no
//! window, yet someone is waiting for their answer.

use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    GetProcessInformation, ProcessPowerThrottling, SetProcessInformation,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE,
};

const SIZE: u32 = std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32;

/// Ask Windows not to slow `process` down. It costs nothing while the process is idle.
pub fn keep_full_speed(process: BorrowedHandle<'_>) -> anyhow::Result<()> {
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    // SAFETY: a live process handle, and a correctly sized, initialised structure.
    unsafe {
        SetProcessInformation(
            HANDLE(process.as_raw_handle()),
            ProcessPowerThrottling,
            std::ptr::from_ref(&state).cast(),
            SIZE,
        )?;
    }
    Ok(())
}

/// Whether `process` was excluded from slowing down.
pub fn is_full_speed(process: BorrowedHandle<'_>) -> bool {
    let mut state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ..Default::default()
    };
    // SAFETY: a live process handle, and a correctly sized, writable structure.
    let read = unsafe {
        GetProcessInformation(
            HANDLE(process.as_raw_handle()),
            ProcessPowerThrottling,
            std::ptr::from_mut(&mut state).cast(),
            SIZE,
        )
    };
    read.is_ok()
        && state.ControlMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0
        && state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED == 0
}
