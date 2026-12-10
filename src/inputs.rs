use std::sync::{
    Mutex,
    atomic::{AtomicU16, Ordering},
};

use mirajazz::{error::MirajazzError, types::DeviceInput};

use crate::mappings::{ENCODER_COUNT, KEY_COUNT};

/// Bitmask of currently pressed keys, so that holding several keys at once
/// doesn't produce spurious key-up events for the others
static PRESSED_KEYS: AtomicU16 = AtomicU16::new(0);

/// Touch strip taps (zone 0-3) waiting to be sent to OpenDeck as `touchscreenPress`.
///
/// mirajazz has no touch input type and `process_input` gets no device context,
/// so taps are queued here and drained by the device events task after each read.
static PENDING_TAPS: Mutex<Vec<u8>> = Mutex::new(Vec::new());

pub fn take_pending_taps() -> Vec<u8> {
    std::mem::take(&mut *PENDING_TAPS.lock().unwrap())
}

/// Touch strip swipes waiting to be sent as presses of the virtual touchpoints
/// (0 = left, 1 = right), queued for the same reason as taps
static PENDING_SWIPES: Mutex<Vec<u8>> = Mutex::new(Vec::new());

pub fn take_pending_swipes() -> Vec<u8> {
    std::mem::take(&mut *PENDING_SWIPES.lock().unwrap())
}

pub fn process_input(input: u8, state: u8) -> Result<DeviceInput, MirajazzError> {
    log::info!("Processing input: {:#04x}, {}", input, state);

    match input {
        0x01..=0x0A => read_button_press(input, state),
        0xA0 | 0xA1 | 0x50 | 0x51 | 0x90 | 0x91 | 0x70 | 0x71 => read_encoder_value(input),
        0x37 | 0x35 | 0x33 | 0x36 => read_encoder_press(input),
        0x40..=0x43 => read_strip_tap(input),
        0x39 => read_strip_swipe(0), // left
        0x38 => read_strip_swipe(1), // right
        _ => Err(MirajazzError::BadData),
    }
}

fn read_button_press(input: u8, state: u8) -> Result<DeviceInput, MirajazzError> {
    // Keys 0x01-0x05 are the top row, 0x06-0x0A the bottom row, matching OpenDeck positions 0-9
    let bit = 1u16 << (input - 1);

    let pressed = if state != 0 {
        PRESSED_KEYS.fetch_or(bit, Ordering::AcqRel) | bit
    } else {
        PRESSED_KEYS.fetch_and(!bit, Ordering::AcqRel) & !bit
    };

    Ok(DeviceInput::ButtonStateChange(
        (0..KEY_COUNT).map(|i| pressed & (1 << i) != 0).collect(),
    ))
}

fn read_encoder_value(input: u8) -> Result<DeviceInput, MirajazzError> {
    let mut encoder_values = vec![0i8; ENCODER_COUNT];

    // Low nibble: 1 = clockwise, 0 = counter-clockwise on paper, but the real device turns out
    // to be wired the other way around: swap them so clockwise increases values
    let encoder: usize = match input & 0xF0 {
        0xA0 => 0,
        0x50 => 1,
        0x90 => 2,
        0x70 => 3,
        _ => return Err(MirajazzError::BadData),
    };

    encoder_values[encoder] = if input & 0x01 == 1 { -1 } else { 1 };
    Ok(DeviceInput::EncoderTwist(encoder_values))
}

/// The device only reports knob presses, never releases: the reader is configured
/// without "both encoder states", so every press becomes a down + up pair
fn read_encoder_press(input: u8) -> Result<DeviceInput, MirajazzError> {
    let encoder: usize = match input {
        0x37 => 0,
        0x35 => 1,
        0x33 => 2,
        0x36 => 3,
        _ => return Err(MirajazzError::BadData),
    };

    Ok(encoder_pressed(encoder))
}

/// A tap on a strip zone is forwarded to the knob below it as a touch tap
fn read_strip_tap(input: u8) -> Result<DeviceInput, MirajazzError> {
    PENDING_TAPS.lock().unwrap().push(input - 0x40);
    Ok(DeviceInput::NoData)
}

fn read_strip_swipe(touchpoint: u8) -> Result<DeviceInput, MirajazzError> {
    PENDING_SWIPES.lock().unwrap().push(touchpoint);
    Ok(DeviceInput::NoData)
}

fn encoder_pressed(encoder: usize) -> DeviceInput {
    let mut encoder_states = vec![false; ENCODER_COUNT];
    encoder_states[encoder] = true;
    DeviceInput::EncoderStateChange(encoder_states)
}
