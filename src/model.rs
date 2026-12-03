use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU64;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Location(pub usize);

impl Location {
    pub fn index(self) -> usize {
        self.0
    }
}

impl fmt::Display for Location {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tick(pub u64);

impl Tick {
    pub fn checked_next(self) -> Option<Tick> {
        self.0.checked_add(1).map(Tick)
    }
}

impl fmt::Display for Tick {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Quantity(pub NonZeroU64);

impl Quantity {
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Quantity)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VesselId(pub String);

impl fmt::Display for VesselId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl From<String> for VesselId {
    fn from(value: String) -> Self {
        VesselId(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Phase {
    Idle {
        location: Location,
    },
    Transit {
        from: Location,
        to: Location,
        arrives_at_tick: Tick,
    },
    Docked {
        location: Location,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoItem {
    pub destination: Location,
    pub quantity: Quantity,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CargoInventory(Vec<CargoItem>);

impl CargoInventory {
    pub fn quantity(&self, destination: Location) -> u64 {
        self.0
            .iter()
            .find(|item| item.destination == destination)
            .map(|item| item.quantity.get())
            .unwrap_or(0)
    }

    pub fn add(&mut self, destination: Location, quantity: Quantity) -> Result<(), DomainError> {
        if let Some(item) = self
            .0
            .iter_mut()
            .find(|item| item.destination == destination)
        {
            let next = item
                .quantity
                .get()
                .checked_add(quantity.get())
                .ok_or(DomainError::QuantityOverflow { destination })?;
            item.quantity =
                Quantity::new(next).ok_or(DomainError::QuantityOverflow { destination })?;
        } else {
            self.0.push(CargoItem {
                destination,
                quantity,
            });
        }
        Ok(())
    }

    pub fn take_one(&mut self, destination: Location) -> Result<(), DomainError> {
        let index = self
            .0
            .iter()
            .position(|item| item.destination == destination)
            .ok_or(DomainError::CargoMissing { destination })?;

        if self.0[index].quantity.get() > 1 {
            let next = self.0[index]
                .quantity
                .get()
                .checked_sub(1)
                .ok_or(DomainError::CargoMissing { destination })?;
            self.0[index].quantity =
                Quantity::new(next).ok_or(DomainError::CargoMissing { destination })?;
        } else {
            self.0.remove(index);
        }
        Ok(())
    }

    pub fn iter(&self) -> impl Iterator<Item = &CargoItem> {
        self.0.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vessel {
    pub phase: Phase,
    pub cargo: CargoInventory,
}

impl Vessel {
    pub fn idle_location(&self) -> Option<Location> {
        match &self.phase {
            Phase::Idle { location } => Some(*location),
            _ => None,
        }
    }

    pub fn docked_location(&self) -> Option<Location> {
        match &self.phase {
            Phase::Docked { location } => Some(*location),
            _ => None,
        }
    }

    pub fn is_docked(&self) -> bool {
        matches!(&self.phase, Phase::Docked { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct World {
    pub tick: Tick,
    pub vessels: BTreeMap<VesselId, Vessel>,
    pub docks: BTreeMap<Location, CargoInventory>,
}

impl World {
    pub fn vessel(&self, vessel_id: &VesselId) -> Option<&Vessel> {
        self.vessels.get(vessel_id)
    }

    pub fn vessel_mut(&mut self, vessel_id: &VesselId) -> Option<&mut Vessel> {
        self.vessels.get_mut(vessel_id)
    }

    pub fn dock(&self, location: Location) -> Option<&CargoInventory> {
        self.docks.get(&location)
    }

    pub fn dock_mut(&mut self, location: Location) -> &mut CargoInventory {
        self.docks.entry(location).or_default()
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct WorldView {
    pub tick: Tick,
    pub vessels: BTreeMap<String, VesselView>,
    pub cargo: Vec<DockCargoView>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum VesselView {
    Idle {
        location: Location,
        cargo: Vec<CargoItem>,
    },
    Transit {
        from: Location,
        to: Location,
        arrives_at_tick: Tick,
        cargo: Vec<CargoItem>,
    },
    Docked {
        location: Location,
        cargo: Vec<CargoItem>,
    },
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DockCargoView {
    pub location: Location,
    pub destination: Location,
    pub quantity: Quantity,
}

impl Vessel {
    fn view(&self) -> VesselView {
        let cargo = self.cargo.iter().cloned().collect();
        match &self.phase {
            Phase::Idle { location } => VesselView::Idle {
                location: *location,
                cargo,
            },
            Phase::Transit {
                from,
                to,
                arrives_at_tick,
            } => VesselView::Transit {
                from: *from,
                to: *to,
                arrives_at_tick: *arrives_at_tick,
                cargo,
            },
            Phase::Docked { location } => VesselView::Docked {
                location: *location,
                cargo,
            },
        }
    }
}

impl World {
    pub fn view(&self) -> WorldView {
        let vessels = self
            .vessels
            .iter()
            .map(|(id, vessel)| (id.0.clone(), vessel.view()))
            .collect();

        let cargo = self
            .docks
            .iter()
            .flat_map(|(location, inventory)| {
                inventory.iter().map(move |item| DockCargoView {
                    location: *location,
                    destination: item.destination,
                    quantity: item.quantity,
                })
            })
            .collect();

        WorldView {
            tick: self.tick,
            vessels,
            cargo,
        }
    }
}
