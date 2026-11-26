use std::collections::BTreeMap;

use serde::Serialize;

pub type Location = usize;
pub type Tick = u64;
pub type Quantity = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoItem {
    pub destination: Location,
    pub quantity: Quantity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vessel {
    pub phase: Phase,
    pub cargo: Vec<CargoItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct World {
    pub tick: Tick,
    pub vessels: BTreeMap<String, Vessel>,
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
            .map(|(id, vessel)| (id.clone(), vessel.view()))
            .collect();

        let mut cargo = Vec::new();
        for (location, items) in &self.docks {
            for item in items {
                if item.quantity > 0 {
                    cargo.push(DockCargoView {
                        location: *location,
                        destination: item.destination,
                        quantity: item.quantity,
                    });
                }
            }
        }

        WorldView {
            tick: self.tick,
            vessels,
            cargo,
        }
    }
}
