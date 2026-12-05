use std::collections::BTreeMap;

use crate::error::DomainError;
use crate::model::{
    CargoInventory, CargoItem, Location, Phase, Quantity, Tick, Vessel, VesselId, World, WorldView,
};
use crate::protocol::{
    InitParams, InitVessel, LoadParams, ManifestEntry, SetDestinationParams, SwapParams,
    TickParams, VesselParams,
};

#[derive(Debug)]
pub struct Network {
    n: usize,
    travel_times: Vec<Vec<u64>>,
}

impl Network {
    fn new(rows: &[Vec<i64>]) -> Result<Self, DomainError> {
        if rows.is_empty() {
            return Err(DomainError::EmptyTravelTimes);
        }

        let n = rows.len();
        let mut travel_times = Vec::with_capacity(n);

        for (from, row) in rows.iter().enumerate() {
            if row.len() != n {
                return Err(DomainError::TravelTimesRow {
                    row: from,
                    actual: row.len(),
                    expected: n,
                });
            }

            let converted = row
                .iter()
                .copied()
                .enumerate()
                .map(|(to, value)| {
                    if value < 0 {
                        return Err(DomainError::TravelTimesNegative { from, to });
                    }
                    if from == to {
                        if value != 0 {
                            return Err(DomainError::TravelTimesDiagonal { from, to });
                        }
                    } else if value == 0 {
                        return Err(DomainError::TravelTimesZero { from, to });
                    }
                    Ok(value as u64)
                })
                .collect::<Result<Vec<_>, _>>()?;
            travel_times.push(converted);
        }

        Ok(Self { n, travel_times })
    }

    fn n(&self) -> usize {
        self.n
    }

    fn travel_time(&self, from: Location, to: Location) -> u64 {
        self.travel_times[from.index()][to.index()]
    }
}

#[derive(Debug)]
struct ThroughputLedger {
    limits: Vec<u64>,
    used: BTreeMap<Location, u64>,
}

impl ThroughputLedger {
    fn new(raw: Option<Vec<i64>>, n: usize) -> Result<Self, DomainError> {
        let raw = raw.ok_or(DomainError::MissingDockThroughput)?;
        if raw.len() != n {
            return Err(DomainError::ThroughputLength(n));
        }

        let limits = raw
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                if value <= 0 {
                    Err(DomainError::InvalidThroughput(index))
                } else {
                    Ok(value as u64)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self {
            limits,
            used: BTreeMap::new(),
        })
    }

    fn ensure_available(&self, location: Location) -> Result<(), DomainError> {
        let current = self.used.get(&location).copied().unwrap_or(0);
        let attempted = current
            .checked_add(1)
            .ok_or(DomainError::OperationOverflow)?;
        let limit = self.limits[location.index()];
        if attempted > limit {
            Err(DomainError::Throughput {
                attempted,
                limit,
                location,
            })
        } else {
            Ok(())
        }
    }

    fn record(&mut self, location: Location) -> Result<(), DomainError> {
        let count = self.used.entry(location).or_insert(0);
        *count = count.checked_add(1).ok_or(DomainError::OperationOverflow)?;
        Ok(())
    }

    fn reset(&mut self) {
        self.used.clear();
    }
}

#[derive(Debug)]
enum CargoSource {
    Dock(Location),
    Vessel(VesselId),
}

#[derive(Debug)]
enum CargoDestination {
    Dock(Location),
    Vessel(VesselId),
    Delivered,
}

#[derive(Debug)]
struct CargoMove {
    from: CargoSource,
    to: CargoDestination,
    destination: Location,
    quantity: Quantity,
}

impl CargoMove {
    fn validate(&self, world: &World) -> Result<(), DomainError> {
        match &self.from {
            CargoSource::Dock(location) => {
                let quantity = world
                    .dock(*location)
                    .map(|cargo| cargo.quantity(self.destination))
                    .unwrap_or(0);
                if quantity < self.quantity.get() {
                    return Err(DomainError::NoDockCargo {
                        location: *location,
                        destination: self.destination,
                    });
                }
            }
            CargoSource::Vessel(vessel_id) => {
                let quantity = world
                    .vessel(vessel_id)
                    .map(|vessel| vessel.cargo.quantity(self.destination))
                    .unwrap_or(0);
                if quantity < self.quantity.get() {
                    return Err(DomainError::NoVesselCargo {
                        vessel: vessel_id.clone(),
                        destination: self.destination,
                    });
                }
            }
        }
        Ok(())
    }

    fn apply(self, world: &mut World) -> Result<(), DomainError> {
        match self.from {
            CargoSource::Dock(location) => {
                world.dock_mut(location).take_one(self.destination)?;
            }
            CargoSource::Vessel(vessel_id) => {
                let vessel = world
                    .vessel_mut(&vessel_id)
                    .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
                vessel.cargo.take_one(self.destination)?;
            }
        }

        match self.to {
            CargoDestination::Dock(location) => {
                world
                    .dock_mut(location)
                    .add(self.destination, self.quantity)?;
            }
            CargoDestination::Vessel(vessel_id) => {
                let vessel = world
                    .vessel_mut(&vessel_id)
                    .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
                vessel.cargo.add(self.destination, self.quantity)?;
            }
            CargoDestination::Delivered => {}
        }
        Ok(())
    }
}

#[derive(Debug)]
enum DockTransfer {
    Load { destination: Location },
    Unload { destination: Location },
    Swap { load: Location, unload: Location },
}

impl DockTransfer {
    fn moves(&self, location: Location, vessel_id: &VesselId) -> Vec<CargoMove> {
        let quantity = unit_quantity();
        match self {
            Self::Load { destination } => vec![CargoMove {
                from: CargoSource::Dock(location),
                to: CargoDestination::Vessel(vessel_id.clone()),
                destination: *destination,
                quantity,
            }],
            Self::Unload { destination } => vec![CargoMove {
                from: CargoSource::Vessel(vessel_id.clone()),
                to: if *destination == location {
                    CargoDestination::Delivered
                } else {
                    CargoDestination::Dock(location)
                },
                destination: *destination,
                quantity,
            }],
            Self::Swap { load, unload } => vec![
                CargoMove {
                    from: CargoSource::Dock(location),
                    to: CargoDestination::Vessel(vessel_id.clone()),
                    destination: *load,
                    quantity,
                },
                CargoMove {
                    from: CargoSource::Vessel(vessel_id.clone()),
                    to: if *unload == location {
                        CargoDestination::Delivered
                    } else {
                        CargoDestination::Dock(location)
                    },
                    destination: *unload,
                    quantity,
                },
            ],
        }
    }
}

#[derive(Debug)]
pub struct Simulation {
    network: Network,
    committed: World,
    planned: World,
    throughput: ThroughputLedger,
}

impl Simulation {
    pub fn from_init(params: InitParams) -> Result<Self, DomainError> {
        let network = Network::new(&params.travel_times)?;
        let throughput = ThroughputLedger::new(params.dock_throughput, network.n())?;

        let mut vessels = BTreeMap::new();
        for InitVessel { id, location } in params.vessels {
            let location =
                validate_location(location, network.n(), &format!("vessel {id} location"))?;
            let id = VesselId(id);
            if vessels.contains_key(&id) {
                return Err(DomainError::DuplicateVessel(id));
            }
            vessels.insert(
                id,
                Vessel {
                    phase: Phase::Idle { location },
                    cargo: CargoInventory::default(),
                },
            );
        }

        let mut docks: BTreeMap<Location, CargoInventory> = (0..network.n())
            .map(|index| (Location(index), CargoInventory::default()))
            .collect();

        apply_manifest(&mut docks, params.cargo_manifest, network.n())?;

        let world = World {
            tick: Tick(0),
            vessels,
            docks,
        };

        Ok(Self {
            network,
            committed: world.clone(),
            planned: world,
            throughput,
        })
    }

    pub fn committed(&self) -> &World {
        &self.committed
    }

    pub fn planned_view(&self) -> WorldView {
        self.planned.view()
    }

    pub fn preview_tick(&self, params: TickParams) -> Result<World, DomainError> {
        let mut working = self.planned.clone();
        working.tick = working
            .tick
            .checked_next()
            .ok_or(DomainError::TickOverflow)?;
        let new_tick = working.tick;

        for vessel in working.vessels.values_mut() {
            if let Phase::Transit {
                to,
                arrives_at_tick,
                ..
            } = &vessel.phase
            {
                if *arrives_at_tick <= new_tick {
                    vessel.phase = Phase::Idle { location: *to };
                }
            }
        }

        apply_manifest(&mut working.docks, params.cargo_manifest, self.network.n())?;
        Ok(working)
    }

    pub fn commit(&mut self, world: World) {
        self.committed = world.clone();
        self.planned = world;
        self.throughput.reset();
    }

    pub fn set_destination(
        &mut self,
        params: SetDestinationParams,
    ) -> Result<WorldView, DomainError> {
        let destination = validate_location(params.destination, self.network.n(), "destination")?;
        let vessel_id = VesselId(params.vessel_id);
        let from = self.committed_idle_location(&vessel_id)?;
        if destination == from {
            return Err(DomainError::AlreadyAtLocation(vessel_id, destination));
        }

        let travel = self.network.travel_time(from, destination);
        let arrives_at_tick = Tick(
            self.committed
                .tick
                .0
                .checked_add(travel)
                .ok_or(DomainError::TickOverflow)?,
        );

        let vessel = self
            .planned
            .vessel_mut(&vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
        vessel.phase = Phase::Transit {
            from,
            to: destination,
            arrives_at_tick,
        };

        Ok(self.planned.view())
    }

    pub fn dock(&mut self, params: VesselParams) -> Result<WorldView, DomainError> {
        let vessel_id = VesselId(params.vessel_id);
        let location = self.committed_idle_location(&vessel_id)?;
        let vessel = self
            .planned
            .vessel_mut(&vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
        vessel.phase = Phase::Docked { location };
        Ok(self.planned.view())
    }

    pub fn undock(&mut self, params: VesselParams) -> Result<WorldView, DomainError> {
        let vessel_id = VesselId(params.vessel_id);
        let location = self.committed_docked_location(&vessel_id)?;
        let vessel = self
            .planned
            .vessel_mut(&vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
        vessel.phase = Phase::Idle { location };
        Ok(self.planned.view())
    }

    pub fn load(&mut self, params: LoadParams) -> Result<WorldView, DomainError> {
        let destination = validate_location(params.destination, self.network.n(), "destination")?;
        self.apply_transfer(
            DockTransfer::Load { destination },
            VesselId(params.vessel_id),
        )
    }

    pub fn unload(&mut self, params: LoadParams) -> Result<WorldView, DomainError> {
        let destination = validate_location(params.destination, self.network.n(), "destination")?;
        self.apply_transfer(
            DockTransfer::Unload { destination },
            VesselId(params.vessel_id),
        )
    }

    pub fn swap(&mut self, params: SwapParams) -> Result<WorldView, DomainError> {
        let load = validate_location(
            params.load_destination,
            self.network.n(),
            "load_destination",
        )?;
        let unload = validate_location(
            params.unload_destination,
            self.network.n(),
            "unload_destination",
        )?;
        self.apply_transfer(
            DockTransfer::Swap { load, unload },
            VesselId(params.vessel_id),
        )
    }

    fn apply_transfer(
        &mut self,
        transfer: DockTransfer,
        vessel_id: VesselId,
    ) -> Result<WorldView, DomainError> {
        let location = self.committed_docked_location(&vessel_id)?;
        if !self
            .planned
            .vessel(&vessel_id)
            .is_some_and(Vessel::is_docked)
        {
            return Err(DomainError::VesselNotDocked(vessel_id));
        }

        let moves = transfer.moves(location, &vessel_id);
        moves
            .iter()
            .try_for_each(|movement| movement.validate(&self.planned))?;
        self.throughput.ensure_available(location)?;

        let mut next = self.planned.clone();
        for movement in moves {
            movement.apply(&mut next)?;
        }

        self.planned = next;
        self.throughput.record(location)?;
        Ok(self.planned.view())
    }

    fn committed_idle_location(&self, vessel_id: &VesselId) -> Result<Location, DomainError> {
        self.committed
            .vessel(vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?
            .idle_location()
            .ok_or_else(|| DomainError::VesselNotIdle(vessel_id.clone()))
    }

    fn committed_docked_location(&self, vessel_id: &VesselId) -> Result<Location, DomainError> {
        self.committed
            .vessel(vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?
            .docked_location()
            .ok_or_else(|| DomainError::VesselNotDocked(vessel_id.clone()))
    }
}

struct CargoLine {
    location: Location,
    item: CargoItem,
}

fn apply_manifest(
    docks: &mut BTreeMap<Location, CargoInventory>,
    manifest: Option<Vec<ManifestEntry>>,
    n: usize,
) -> Result<(), DomainError> {
    let Some(manifest) = manifest else {
        return Ok(());
    };

    manifest
        .into_iter()
        .enumerate()
        .try_fold(Vec::new(), |mut lines, (index, entry)| {
            let location = validate_location(
                entry.location,
                n,
                &format!("cargo_manifest[{index}].location"),
            )?;
            let destination = validate_location(
                entry.destination,
                n,
                &format!("cargo_manifest[{index}].destination"),
            )?;
            if entry.quantity <= 0 {
                return Err(DomainError::InvalidManifestQuantity { index });
            }
            let quantity = Quantity::new(entry.quantity as u64)
                .ok_or(DomainError::InvalidManifestQuantity { index })?;
            lines.push(CargoLine {
                location,
                item: CargoItem {
                    destination,
                    quantity,
                },
            });
            Ok(lines)
        })?
        .into_iter()
        .try_for_each(|line| {
            docks
                .entry(line.location)
                .or_default()
                .add(line.item.destination, line.item.quantity)
        })
}

fn validate_location(value: i64, n: usize, field: &str) -> Result<Location, DomainError> {
    if value < 0 {
        return Err(DomainError::NegativeIndex {
            field: field.to_string(),
        });
    }
    let value = value as usize;
    if value >= n {
        return Err(DomainError::OutOfRange {
            field: field.to_string(),
            value,
            limit: n,
        });
    }
    Ok(Location(value))
}

fn unit_quantity() -> Quantity {
    Quantity::new(1).expect("one is a positive quantity")
}
