use std::time::Duration;

use data_url::DataUrl;
use image::{DynamicImage, imageops, imageops::FilterType, load_from_memory_with_format};
use mirajazz::{device::Device, error::MirajazzError, state::DeviceStateUpdate};
use openaction::{OUTBOUND_EVENT_MANAGER, SetImageEvent};
use tokio_util::sync::CancellationToken;

use crate::{
    DEVICES, TOKENS,
    mappings::{
        COL_COUNT, CandidateDevice, ENCODER_COUNT, KEY_COUNT, Kind, ROW_COUNT, TOUCHPOINT_COUNT,
        encoder_image_index, key_image_index,
    },
};

/// Initializes a device and listens for events
pub async fn device_task(candidate: CandidateDevice, token: CancellationToken) {
    log::info!("Running device task for {:?}", candidate);

    // Wrap in a closure so we can use `?` operator
    let device = async || -> Result<Device, MirajazzError> {
        let device = connect(&candidate).await?;

        device.set_brightness(50).await?;
        device.clear_all_button_images().await?;
        device.flush().await?;

        Ok(device)
    }()
    .await;

    let device: Device = match device {
        Ok(device) => device,
        Err(err) => {
            handle_error(&candidate.id, err).await;

            log::error!(
                "Had error during device init, finishing device task: {:?}",
                candidate
            );

            return;
        }
    };

    log::info!("Registering device {}", candidate.id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        // Sent by hand: openaction's register_device has no `touchpoints` field
        outbound
            .send_event(serde_json::json!({
                "event": "registerDevice",
                "payload": {
                    "id": candidate.id,
                    "name": candidate.kind.human_name(),
                    "rows": ROW_COUNT,
                    "columns": COL_COUNT,
                    "encoders": ENCODER_COUNT,
                    "touchpoints": TOUCHPOINT_COUNT,
                    "type": 0,
                }
            }))
            .await
            .unwrap();
    }

    DEVICES.write().await.insert(candidate.id.clone(), device);

    tokio::select! {
        _ = device_events_task(&candidate) => {},
        _ = device_keep_alive_task(&candidate) => {},
        _ = token.cancelled() => {}
    };

    log::info!("Shutting down device {:?}", candidate);

    if let Some(device) = DEVICES.read().await.get(&candidate.id) {
        device.shutdown().await.ok();
    }

    log::info!("Device task finished for {:?}", candidate);
}

/// Handles errors, returning true if should continue, returning false if an error is fatal
pub async fn handle_error(id: &String, err: MirajazzError) -> bool {
    log::error!("Device {} error: {}", id, err);

    // Some errors are not critical and can be ignored without sending disconnected event
    if matches!(err, MirajazzError::ImageError(_) | MirajazzError::BadData) {
        return true;
    }

    log::info!("Deregistering device {}", id);
    if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
        outbound.deregister_device(id.clone()).await.unwrap();
    }

    log::info!("Cancelling tasks for device {}", id);
    if let Some(token) = TOKENS.read().await.get(id) {
        token.cancel();
    }

    log::info!("Removing device {} from the list", id);
    DEVICES.write().await.remove(id);

    log::info!("Finished clean-up for {}", id);

    false
}

pub async fn connect(candidate: &CandidateDevice) -> Result<Device, MirajazzError> {
    let firmware_version = Device::read_firmware_version(&candidate.dev).await;

    let firmware_version = match firmware_version {
        Ok(fw) => fw,
        Err(e) => {
            log::error!("Failed to read firmware version from {}", &candidate.id);

            return Err(e);
        }
    };

    log::info!(
        "Connecting to {} with fw {:?}",
        &candidate.id,
        &firmware_version
    );

    let result = Device::connect(
        &candidate.dev,
        candidate.kind.protocol_version(),
        KEY_COUNT,
        ENCODER_COUNT,
    )
    .await;

    match result {
        // The AKP05 reports knob presses but never knob releases
        Ok(device) => Ok(device.with_supports_both_encoder_states(false)),
        Err(e) => {
            log::error!("Error while connecting to device: {e}");

            Err(e)
        }
    }
}

/// Handles events from device to OpenDeck
async fn device_events_task(candidate: &CandidateDevice) -> Result<(), MirajazzError> {
    log::info!("Connecting to {} for incoming events", candidate.id);

    let devices_lock = DEVICES.read().await;
    let reader = match devices_lock.get(&candidate.id) {
        Some(device) => device.get_reader(crate::inputs::process_input),
        None => return Ok(()),
    };
    drop(devices_lock);

    log::info!("Connected to {} for incoming events", candidate.id);

    log::info!("Reader is ready for {}", candidate.id);

    loop {
        log::info!("Reading updates...");

        let updates = match reader.read(None).await {
            Ok(updates) => updates,
            Err(e) => {
                if !handle_error(&candidate.id, e).await {
                    break;
                }

                continue;
            }
        };

        for zone in crate::inputs::take_pending_taps() {
            log::info!("Touch strip tap on zone {}", zone);

            if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
                outbound
                    .send_event(touchscreen_press(&candidate.id, zone))
                    .await
                    .unwrap();
            }
        }

        for touchpoint in crate::inputs::take_pending_swipes() {
            log::info!(
                "Touch strip swipe {}",
                if touchpoint == 0 { "left" } else { "right" }
            );

            // Swipes have no duration: press and release the virtual touchpoint at once
            let position = (KEY_COUNT + touchpoint as usize) as u8;
            if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
                outbound
                    .key_down(candidate.id.clone(), position)
                    .await
                    .unwrap();
                outbound
                    .key_up(candidate.id.clone(), position)
                    .await
                    .unwrap();
            }
        }

        for update in updates {
            log::info!("New update: {:#?}", update);

            let id = candidate.id.clone();

            if let Some(outbound) = OUTBOUND_EVENT_MANAGER.lock().await.as_mut() {
                match update {
                    DeviceStateUpdate::ButtonDown(key) => outbound.key_down(id, key).await.unwrap(),
                    DeviceStateUpdate::ButtonUp(key) => outbound.key_up(id, key).await.unwrap(),
                    DeviceStateUpdate::EncoderDown(encoder) => {
                        outbound.encoder_down(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderUp(encoder) => {
                        outbound.encoder_up(id, encoder).await.unwrap();
                    }
                    DeviceStateUpdate::EncoderTwist(encoder, val) => {
                        outbound
                            .encoder_change(id, encoder, val as i16)
                            .await
                            .unwrap();
                    }
                }
            }
        }
    }

    Ok(())
}

/// Scales the image to fit inside `size` keeping its aspect ratio, centered on a black background
fn fit_into(image: DynamicImage, (w, h): (usize, usize)) -> DynamicImage {
    let (w, h) = (w as u32, h as u32);
    let scaled = image.resize(w, h, FilterType::Lanczos3);

    let mut canvas = DynamicImage::new_rgb8(w, h);
    let x = (w - scaled.width()) / 2;
    let y = (h - scaled.height()) / 2;
    imageops::overlay(&mut canvas, &scaled, x as i64, y as i64);

    canvas
}

/// `touchscreenPress` event, delivered by OpenDeck to the knob's action as `touchTap`.
///
/// Not wrapped by the openaction crate yet. Coordinates mimic the Stream Deck+ strip
/// (200×100 per knob), which is what existing plugins expect.
fn touchscreen_press(device: &str, zone: u8) -> serde_json::Value {
    serde_json::json!({
        "event": "touchscreenPress",
        "payload": {
            "device": device,
            "position": zone,
            "x": zone as u16 * 200 + 100,
            "y": 50,
            "hold": false,
        }
    })
}

pub async fn device_keep_alive_task(candidate: &CandidateDevice) -> Result<(), MirajazzError> {
    log::info!("Starting keep alive task for {}", candidate.id);

    loop {
        log::debug!("Sending keep alive request");

        let devices_lock = DEVICES.read().await;
        match devices_lock.get(&candidate.id) {
            Some(device) => device.keep_alive().await?,
            None => return Ok(()),
        };
        drop(devices_lock);

        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

/// Handles different combinations of "set image" event, including clearing the specific buttons and whole device
///
/// Key images go to the LCD keys, knob ("Encoder") images go to the touch strip zone above the knob
pub async fn handle_set_image(device: &Device, evt: SetImageEvent) -> Result<(), MirajazzError> {
    let kind = Kind::from_vid_pid(device.vid, device.pid).unwrap();
    let is_encoder = evt.controller.as_deref() == Some("Encoder");

    // Keypad positions past the keys are the virtual swipe touchpoints: no screen to draw on
    if !is_encoder && evt.position.is_some_and(|p| p as usize >= KEY_COUNT) {
        log::debug!("Ignoring image for swipe touchpoint {:?}", evt.position);
        return Ok(());
    }

    let target = |position: u8| {
        if is_encoder {
            (encoder_image_index(position), kind.encoder_image_format())
        } else {
            (key_image_index(position), kind.key_image_format())
        }
    };

    match (evt.position, evt.image) {
        (Some(position), Some(image)) => {
            log::info!(
                "Setting image for {} {}",
                if is_encoder { "encoder" } else { "button" },
                position
            );

            // OpenDeck sends image as a data url, so parse it using a library
            let url = DataUrl::process(image.as_str()).unwrap(); // Isn't expected to fail, so unwrap it is
            let (body, _fragment) = url.decode_to_vec().unwrap(); // Same here

            let format = match url.mime_type().subtype.as_str() {
                "jpeg" => image::ImageFormat::Jpeg,
                "png" => image::ImageFormat::Png,
                _ => {
                    log::error!("Incorrect mime type: {}", url.mime_type());

                    return Ok(()); // Not a fatal error, enough to just log it
                }
            };

            let image = load_from_memory_with_format(body.as_slice(), format)?;

            let (index, image_format) = target(position);
            log::info!(
                "Received {}x{} image for {} {}, target {:?}",
                image.width(),
                image.height(),
                if is_encoder { "encoder" } else { "button" },
                position,
                image_format.size
            );

            // OpenDeck renders knob images as squares: letterbox them into the wide strip zone
            // instead of letting mirajazz stretch them
            let image = if is_encoder {
                // OpenDeck draws the actual 72x72 knob icon in the middle of a 200x100 canvas
                // (Stream Deck+ layout), black around it: crop that out so it can fill the zone
                let image = if (image.width(), image.height()) == (200, 100) {
                    image.crop_imm(64, 14, 72, 72)
                } else {
                    image
                };
                fit_into(image, image_format.size)
            } else {
                image
            };

            device.set_button_image(index, image_format, image).await?;
            device.flush().await?;
        }
        (Some(position), None) => {
            // CLE alone leaves a halo of the previous image on the AKP05 (it isn't committed
            // without a following STP), so overwrite the screen with a black image instead
            let (index, image_format) = target(position);
            let (w, h) = image_format.size;
            let black = DynamicImage::new_rgb8(w as u32, h as u32);

            log::info!(
                "Clearing image for {} {}",
                if is_encoder { "encoder" } else { "button" },
                position
            );

            device.set_button_image(index, image_format, black).await?;
            device.flush().await?;
        }
        (None, None) => {
            device.clear_all_button_images().await?;
            device.flush().await?;
        }
        _ => {}
    }

    Ok(())
}
