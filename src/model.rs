use std::collections::BTreeMap;
use std::fmt;
use std::num::NonZeroU64;

use serde::{Deserialize, Serialize};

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vessel {
    pub phase: Phase,
    pub cargo: Vec<CargoItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct World {
    pub tick: Tick,
    pub vessels: BTreeMap<VesselId, Vessel>,
    pub docks: BTreeMap<Location, Vec<CargoItem>>,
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
        cargo: Vec<CargoView>,
    },
    Transit {
        from: Location,
        to: Location,
        arrives_at_tick: Tick,
        cargo: Vec<CargoView>,
    },
    Docked {
        location: Location,
        cargo: Vec<CargoView>,
    },
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct CargoView {
    pub destination: Location,
    pub quantity: Quantity,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DockCargoView {
    pub location: Location,
    pub destination: Location,
    pub quantity: Quantity,
}

impl CargoItem {
    fn view(&self) -> CargoView {
        CargoView {
            destination: self.destination,
            quantity: self.quantity,
        }
    }
}

impl Vessel {
    fn view(&self) -> VesselView {
        let cargo = self.cargo.iter().map(CargoItem::view).collect();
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
            .flat_map(|(location, items)| {
                items.iter().map(move |item| DockCargoView {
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
