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

impl AudioDeviceManager {
    pub fn new() -> Result<Self> {
        let host = cpal::default_host();
        Ok(Self { host })
    }

    pub fn list_input_devices(&self) -> Result<Vec<AudioDeviceInfo>> {
        let default_device_name = self.host.default_input_device().and_then(|d| d.name().ok());
        let devices = self
            .host
            .input_devices()
            .context("Failed to get input devices")?;

        let mut list = Vec::new();
        for (i, dev) in devices.enumerate() {
            let name = dev.name().unwrap_or_else(|_| format!("Device #{}", i));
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
        let device = self
            .host
            .input_devices()
            .context("Failed to get input devices")?
            .nth(info.id)
            .with_context(|| format!("Input device '{}' is unavailable", info.name))?;
        let name = device
            .name()
            .unwrap_or_else(|_| format!("Device #{}", info.id));
        anyhow::ensure!(
            name == info.name,
            "Audio inputs changed while settings were open"
        );
        Ok(device)
    }

    pub fn get_device(&self, name_or_idx: Option<&str>) -> Result<(Device, String)> {
        let devices: Vec<Device> = self
            .host
            .input_devices()
            .context("Failed to get input devices")?
            .collect();

        if devices.is_empty() {
            anyhow::bail!("No audio input devices found in the system");
        }

        if let Some(specifier) = name_or_idx {
            // Check if specifier is index number
            if let Ok(idx) = specifier.parse::<usize>() {
                if let Some(dev) = devices.get(idx) {
                    let name = dev.name().unwrap_or_else(|_| format!("Device #{}", idx));
                    return Ok((dev.clone(), name));
                }
            } else {
                // Search by name (case-insensitive substring)
                let query = specifier.to_lowercase();
                for dev in &devices {
                    if let Ok(name) = dev.name() {
                        if name.to_lowercase().contains(&query) {
                            return Ok((dev.clone(), name));
                        }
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
        } else if let Some(first_dev) = devices.first() {
            let name = first_dev
                .name()
                .unwrap_or_else(|_| "Input Device".to_string());
            Ok((first_dev.clone(), name))
        } else {
            anyhow::bail!("No default input device available");
        }
    }
}
