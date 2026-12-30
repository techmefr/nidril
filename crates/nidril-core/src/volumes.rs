//! Data outlives the image and the service that used it.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default)]
pub struct Host {
    services: BTreeMap<String, (String, String)>,
    volumes: BTreeSet<String>,
}

impl Host {
    pub fn run(&mut self, service: &str, image: &str, volume: &str) {
        self.volumes.insert(volume.into());
        self.services
            .insert(service.into(), (image.into(), volume.into()));
    }

    pub fn replace_image(&mut self, service: &str, image: &str) -> bool {
        match self.services.get_mut(service) {
            Some(running) => {
                running.0 = image.into();
                true
            }
            None => false,
        }
    }

    pub fn volume_of(&self, service: &str) -> Option<&str> {
        self.services.get(service).map(|(_, v)| v.as_str())
    }

    pub fn remove_service(&mut self, service: &str) {
        self.services.remove(service);
    }

    /// Deleting data is its own request, naming the volume twice, and never
    /// while something uses it.
    pub fn delete_volume(&mut self, volume: &str, confirmation: &str) -> bool {
        let used = self.services.values().any(|(_, v)| v == volume);
        !used && volume == confirmation && self.volumes.remove(volume)
    }

    pub fn has_volume(&self, volume: &str) -> bool {
        self.volumes.contains(volume)
    }
}
