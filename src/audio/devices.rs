use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{Device, Host};

#[derive(Clone, Debug)]
pub struct AudioDeviceInfo {
    pub id: usize,
    pub name: String,
    pub channels: u16,
    pub is_default: bool,
}

pub struct AudioDeviceManager {
    host: Host,
}

#[cfg(target_os = "linux")]
pub fn suppress_alsa_diagnostics() {
    use std::ffi::{c_char, c_int};

    type ErrorHandler = Option<
        unsafe extern "C" fn(*const c_char, c_int, *const c_char, c_int, *const c_char, ...),
    >;

    unsafe extern "C" {
        fn snd_lib_error_set_handler(handler: ErrorHandler) -> c_int;
    }

    unsafe extern "C" fn ignore_alsa_error(
        _file: *const c_char,
        _line: c_int,
        _function: *const c_char,
        _err: c_int,
        _fmt: *const c_char,
        _: ...
    ) {
    }

    // SAFETY: The callback has the exact signature expected by ALSA and does nothing.
    unsafe { snd_lib_error_set_handler(Some(ignore_alsa_error)) };
}

#[cfg(not(target_os = "linux"))]
pub fn suppress_alsa_diagnostics() {}

fn is_virtual_alsa_pcm(name: &str) -> bool {
    matches!(
        name,
        "null" | "lavrate" | "samplerate" | "speexrate" | "speex" | "upmix" | "vdownmix"
    )
}

impl AudioDeviceManager {
    pub fn new() -> Result<Self> {
        let host = cpal::default_host();
        Ok(Self { host })
    }

    fn visible_input_devices(&self) -> Result<Vec<(Device, String)>> {
        let default_device = self.host.default_input_device();
        let default_name = default_device.as_ref().and_then(|d| d.name().ok());

        let mut devices = Vec::new();
        for (i, dev) in self
            .host
            .input_devices()
            .context("Failed to get input devices")?
            .enumerate()
        {
            let name = dev.name().unwrap_or_else(|_| format!("Device #{}", i));
            if is_virtual_alsa_pcm(&name) {
                continue;
            }
            devices.push((dev, name));
        }

        // cpal's ALSA backend reports the synthetic default device as "default",
        // but does not include it in the hint enumeration. Add it explicitly so it
        // appears in the picker and keeps the active selection valid.
        if let (Some(device), Some(name)) = (default_device, default_name) {
            if !devices.iter().any(|(_, existing)| existing == &name) {
                devices.insert(0, (device, name));
            }
        }

        Ok(devices)
    }

    pub fn list_input_devices(&self) -> Result<Vec<AudioDeviceInfo>> {
        let default_device_name = self.host.default_input_device().and_then(|d| d.name().ok());
        let mut list = Vec::new();
        for (i, (dev, name)) in self.visible_input_devices()?.into_iter().enumerate() {
            let is_default = default_device_name
                .as_ref()
                .map(|d| d == &name)
                .unwrap_or(false);
            let channels = dev
                .default_input_config()
                .map(|c| c.channels())
                .unwrap_or(2);
            list.push(AudioDeviceInfo {
                id: i,
                name,
                channels,
                is_default,
            });
        }

        Ok(list)
    }

    pub fn get_listed_device(&self, info: &AudioDeviceInfo) -> Result<Device> {
        self.visible_input_devices()?
            .into_iter()
            .find(|(_, name)| name == &info.name)
            .map(|(device, _)| device)
            .with_context(|| format!("Input device '{}' is unavailable", info.name))
    }

    pub fn get_device(&self, name_or_idx: Option<&str>) -> Result<(Device, String)> {
        let devices = self.visible_input_devices()?;

        if devices.is_empty() {
            anyhow::bail!("No audio input devices found in the system");
        }

        if let Some(specifier) = name_or_idx {
            // Check if specifier is index number
            if let Ok(idx) = specifier.parse::<usize>() {
                if let Some((dev, name)) = devices.get(idx) {
                    return Ok((dev.clone(), name.clone()));
                }
            } else {
                // Search by name (case-insensitive substring)
                let query = specifier.to_lowercase();
                for (dev, name) in &devices {
                    if name.to_lowercase().contains(&query) {
                        return Ok((dev.clone(), name.clone()));
                    }
                }
            }
            // Fallback: if specified device is not connected, fallback to default device
            if let Some(def_dev) = self.host.default_input_device() {
                let name = def_dev
                    .name()
                    .unwrap_or_else(|_| "Default Device".to_string());
                return Ok((def_dev, name));
            }
        }

        // Default device
        if let Some(def_dev) = self.host.default_input_device() {
            let name = def_dev
                .name()
                .unwrap_or_else(|_| "Default Device".to_string());
            Ok((def_dev, name))
        } else if let Some((first_dev, name)) = devices.first() {
            Ok((first_dev.clone(), name.clone()))
        } else {
            anyhow::bail!("No default input device available");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_alsa_pcms_are_hidden() {
        for name in [
            "null",
            "lavrate",
            "samplerate",
            "speexrate",
            "speex",
            "upmix",
            "vdownmix",
        ] {
            assert!(is_virtual_alsa_pcm(name), "{name} should be hidden");
        }
        for name in ["default", "pulse", "pipewire", "sysdefault:CARD=PCH"] {
            assert!(!is_virtual_alsa_pcm(name), "{name} should be shown");
        }
    }
}
