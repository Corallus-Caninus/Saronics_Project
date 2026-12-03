use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::DomainError;
use crate::history::{HistoryStore, MemoryHistory};
use crate::model::{
    CargoItem, Location, Phase, Quantity, Tick, Vessel, VesselId, World, WorldView,
};
use crate::protocol::{
    parse_params, parse_params_or_default, GetStateAtParams, InitParams, InitVessel, LoadParams,
    ManifestEntry, Request, Response, SetDestinationParams, SwapParams, TickParams, VesselParams,
};

struct ManifestItem {
    location: Location,
    destination: Location,
    quantity: Quantity,
}

pub struct Engine {
    initialized: bool,
    n: usize,
    travel_times: Vec<Vec<u64>>,
    dock_throughput: Vec<u64>,
    committed: World,
    planned: World,
    history: Box<dyn HistoryStore>,
    dock_ops: BTreeMap<Location, u64>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self::with_history(Box::new(MemoryHistory::new()))
    }

    pub fn with_history(history: Box<dyn HistoryStore>) -> Self {
        let empty = World {
            tick: Tick(0),
            vessels: BTreeMap::new(),
            docks: BTreeMap::new(),
        };

        Engine {
            initialized: false,
            n: 0,
            travel_times: Vec::new(),
            dock_throughput: Vec::new(),
            committed: empty.clone(),
            planned: empty,
            history,
            dock_ops: BTreeMap::new(),
        }
    }

    pub fn handle_line(&mut self, line: &str) -> Response {
        match serde_json::from_str::<Request>(line) {
            Ok(request) => self.handle(request),
            Err(error) => Response::error(DomainError::InvalidJson(error.to_string())),
        }
    }

    fn handle(&mut self, request: Request) -> Response {
        match self.try_handle(request) {
            Ok(view) => Response::Ok(view),
            Err(error) => Response::error(error),
        }
    }

    fn try_handle(&mut self, request: Request) -> Result<WorldView, DomainError> {
        let Request {
            command,
            parameters,
        } = request;

        if command != "init" && !self.initialized {
            return Err(DomainError::NotInitialized);
        }
        if command == "init" && self.initialized {
            return Err(DomainError::AlreadyInitialized);
        }

        match command.as_str() {
            "init" => self.handle_init(parameters),
            "tick" => self.handle_tick(parameters),
            "set_destination" => self.handle_set_destination(parameters),
            "get_state" => Ok(self.planned.view()),
            "dock" => self.handle_dock(parameters),
            "undock" => self.handle_undock(parameters),
            "load" => self.handle_load(parameters),
            "unload" => self.handle_unload(parameters),
            "swap" => self.handle_swap(parameters),
            "get_state_at" => self.handle_get_state_at(parameters),
            other => Err(DomainError::UnknownCommand(other.to_string())),
        }
    }

    fn handle_init(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: InitParams = parse_params(parameters)?;
        let (n, travel_times) = validate_travel_times(&params.travel_times)?;

        let raw_throughput = params
            .dock_throughput
            .ok_or(DomainError::MissingDockThroughput)?;
        if raw_throughput.len() != n {
            return Err(DomainError::ThroughputLength(n));
        }

        let dock_throughput = raw_throughput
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

        let mut vessels = BTreeMap::new();
        for InitVessel { id, location } in params.vessels {
            let location = validate_location(location, n, &format!("vessel {id} location"))?;
            let id = VesselId(id);
            if vessels.contains_key(&id) {
                return Err(DomainError::DuplicateVessel(id));
            }
            vessels.insert(
                id,
                Vessel {
                    phase: Phase::Idle { location },
                    cargo: Vec::new(),
                },
            );
        }

        let mut docks: BTreeMap<Location, Vec<CargoItem>> =
            (0..n).map(|index| (Location(index), Vec::new())).collect();

        if let Some(manifest) = params.cargo_manifest {
            let items = validate_manifest(manifest, n)?;
            items.into_iter().try_for_each(|item| {
                add_dock_cargo(&mut docks, item.location, item.destination, item.quantity)
            })?;
        }

        let world = World {
            tick: Tick(0),
            vessels,
            docks,
        };
        let view = world.view();

        self.history.reset()?;
        self.history.record(&world)?;

        self.initialized = true;
        self.n = n;
        self.travel_times = travel_times;
        self.dock_throughput = dock_throughput;
        self.committed = world.clone();
        self.planned = world;
        self.dock_ops.clear();

        Ok(view)
    }

    fn handle_tick(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: TickParams = parse_params_or_default(parameters)?;

        let manifest = match params.cargo_manifest {
            Some(manifest) => validate_manifest(manifest, self.n)?,
            None => Vec::new(),
        };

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

        manifest.into_iter().try_for_each(|item| {
            add_dock_cargo(
                &mut working.docks,
                item.location,
                item.destination,
                item.quantity,
            )
        })?;

        let view = working.view();
        self.history.record(&working)?;
        self.committed = working.clone();
        self.planned = working;
        self.dock_ops.clear();

        Ok(view)
    }

    fn handle_set_destination(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: SetDestinationParams = parse_params(parameters)?;
        let destination = validate_location(params.destination, self.n, "destination")?;
        let vessel_id = VesselId(params.vessel_id);

        let from = self.committed_idle_location(&vessel_id)?;
        if destination == from {
            return Err(DomainError::AlreadyAtLocation(vessel_id, destination));
        }

        let travel = self.travel_times[from.index()][destination.index()];
        let arrives_at_tick = Tick(
            self.committed
                .tick
                .0
                .checked_add(travel)
                .ok_or(DomainError::TickOverflow)?,
        );

        let vessel = self
            .planned
            .vessels
            .get_mut(&vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
        vessel.phase = Phase::Transit {
            from,
            to: destination,
            arrives_at_tick,
        };

        Ok(self.planned.view())
    }

    fn handle_dock(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: VesselParams = parse_params(parameters)?;
        let vessel_id = VesselId(params.vessel_id);
        let location = self.committed_idle_location(&vessel_id)?;

        let vessel = self
            .planned
            .vessels
            .get_mut(&vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
        vessel.phase = Phase::Docked { location };

        Ok(self.planned.view())
    }

    fn handle_undock(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: VesselParams = parse_params(parameters)?;
        let vessel_id = VesselId(params.vessel_id);
        let location = self.committed_docked_location(&vessel_id)?;

        let vessel = self
            .planned
            .vessels
            .get_mut(&vessel_id)
            .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
        vessel.phase = Phase::Idle { location };

        Ok(self.planned.view())
    }

    fn handle_load(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: LoadParams = parse_params(parameters)?;
        let destination = validate_location(params.destination, self.n, "destination")?;
        let vessel_id = VesselId(params.vessel_id);
        let location = self.committed_docked_location(&vessel_id)?;

        let mut next = self.planned.clone();
        if !is_planned_docked(&next, &vessel_id) {
            return Err(DomainError::VesselNotDocked(vessel_id));
        }
        if dock_cargo_quantity(&next, location, destination) == 0 {
            return Err(DomainError::NoDockCargo {
                location,
                destination,
            });
        }
        self.check_throughput(location)?;

        remove_dock_cargo(&mut next.docks, location, destination)?;
        add_vessel_cargo(&mut next, &vessel_id, destination, unit_quantity())?;

        self.planned = next;
        self.record_op(location)?;

        Ok(self.planned.view())
    }

    fn handle_unload(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: LoadParams = parse_params(parameters)?;
        let destination = validate_location(params.destination, self.n, "destination")?;
        let vessel_id = VesselId(params.vessel_id);
        let location = self.committed_docked_location(&vessel_id)?;

        let mut next = self.planned.clone();
        if !is_planned_docked(&next, &vessel_id) {
            return Err(DomainError::VesselNotDocked(vessel_id));
        }
        if vessel_cargo_quantity(&next, &vessel_id, destination) == 0 {
            return Err(DomainError::NoVesselCargo {
                vessel: vessel_id,
                destination,
            });
        }
        self.check_throughput(location)?;

        remove_vessel_cargo(&mut next, &vessel_id, destination)?;
        if destination != location {
            add_dock_cargo(&mut next.docks, location, destination, unit_quantity())?;
        }

        self.planned = next;
        self.record_op(location)?;

        Ok(self.planned.view())
    }

    fn handle_swap(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: SwapParams = parse_params(parameters)?;
        let load_destination =
            validate_location(params.load_destination, self.n, "load_destination")?;
        let unload_destination =
            validate_location(params.unload_destination, self.n, "unload_destination")?;
        let vessel_id = VesselId(params.vessel_id);
        let location = self.committed_docked_location(&vessel_id)?;

        let mut next = self.planned.clone();
        if !is_planned_docked(&next, &vessel_id) {
            return Err(DomainError::VesselNotDocked(vessel_id));
        }
        if dock_cargo_quantity(&next, location, load_destination) == 0 {
            return Err(DomainError::NoDockCargo {
                location,
                destination: load_destination,
            });
        }
        if vessel_cargo_quantity(&next, &vessel_id, unload_destination) == 0 {
            return Err(DomainError::NoVesselCargo {
                vessel: vessel_id,
                destination: unload_destination,
            });
        }
        self.check_throughput(location)?;

        remove_dock_cargo(&mut next.docks, location, load_destination)?;
        add_vessel_cargo(&mut next, &vessel_id, load_destination, unit_quantity())?;
        remove_vessel_cargo(&mut next, &vessel_id, unload_destination)?;
        if unload_destination != location {
            add_dock_cargo(
                &mut next.docks,
                location,
                unload_destination,
                unit_quantity(),
            )?;
        }

        self.planned = next;
        self.record_op(location)?;

        Ok(self.planned.view())
    }

    fn handle_get_state_at(&mut self, parameters: Value) -> Result<WorldView, DomainError> {
        let params: GetStateAtParams = parse_params(parameters)?;
        let current = self.committed.tick;

        if params.tick < 0 {
            return Err(DomainError::InvalidTick {
                tick: params.tick,
                current,
            });
        }

        let tick = Tick(params.tick as u64);
        if tick > current {
            return Err(DomainError::FutureTick { tick, current });
        }

        let world = self
            .history
            .get(tick)?
            .ok_or(DomainError::TickUnavailable(tick))?;
        Ok(world.view())
    }

    fn committed_idle_location(&self, vessel_id: &VesselId) -> Result<Location, DomainError> {
        match self.committed.vessels.get(vessel_id) {
            Some(Vessel {
                phase: Phase::Idle { location },
                ..
            }) => Ok(*location),
            Some(_) => Err(DomainError::VesselNotIdle(vessel_id.clone())),
            None => Err(DomainError::UnknownVessel(vessel_id.clone())),
        }
    }

    fn committed_docked_location(&self, vessel_id: &VesselId) -> Result<Location, DomainError> {
        match self.committed.vessels.get(vessel_id) {
            Some(Vessel {
                phase: Phase::Docked { location },
                ..
            }) => Ok(*location),
            Some(_) => Err(DomainError::VesselNotDocked(vessel_id.clone())),
            None => Err(DomainError::UnknownVessel(vessel_id.clone())),
        }
    }

    fn check_throughput(&self, location: Location) -> Result<(), DomainError> {
        let current = self.dock_ops.get(&location).copied().unwrap_or(0);
        let attempted = current
            .checked_add(1)
            .ok_or(DomainError::OperationOverflow)?;
        let limit = self.dock_throughput[location.index()];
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

    fn record_op(&mut self, location: Location) -> Result<(), DomainError> {
        let count = self.dock_ops.entry(location).or_insert(0);
        *count = count.checked_add(1).ok_or(DomainError::OperationOverflow)?;
        Ok(())
    }
}

fn validate_travel_times(rows: &[Vec<i64>]) -> Result<(usize, Vec<Vec<u64>>), DomainError> {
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

    Ok((n, travel_times))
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

fn validate_manifest(
    manifest: Vec<ManifestEntry>,
    n: usize,
) -> Result<Vec<ManifestItem>, DomainError> {
    manifest
        .into_iter()
        .enumerate()
        .try_fold(Vec::new(), |mut items, (index, entry)| {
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
            items.push(ManifestItem {
                location,
                destination,
                quantity,
            });
            Ok(items)
        })
}

fn unit_quantity() -> Quantity {
    Quantity::new(1).expect("one is a positive quantity")
}

fn cargo_quantity(cargo: &[CargoItem], destination: Location) -> u64 {
    cargo
        .iter()
        .find(|item| item.destination == destination)
        .map(|item| item.quantity.get())
        .unwrap_or(0)
}

fn add_cargo(
    cargo: &mut Vec<CargoItem>,
    destination: Location,
    quantity: Quantity,
) -> Result<(), DomainError> {
    if let Some(item) = cargo
        .iter_mut()
        .find(|item| item.destination == destination)
    {
        let next = item
            .quantity
            .get()
            .checked_add(quantity.get())
            .ok_or(DomainError::QuantityOverflow { destination })?;
        item.quantity = Quantity::new(next).ok_or(DomainError::QuantityOverflow { destination })?;
    } else {
        cargo.push(CargoItem {
            destination,
            quantity,
        });
    }
    Ok(())
}

fn remove_cargo(cargo: &mut Vec<CargoItem>, destination: Location) -> Result<(), DomainError> {
    let index = cargo
        .iter()
        .position(|item| item.destination == destination)
        .ok_or(DomainError::CargoMissing { destination })?;

    if cargo[index].quantity.get() > 1 {
        let next = cargo[index]
            .quantity
            .get()
            .checked_sub(1)
            .ok_or(DomainError::CargoMissing { destination })?;
        cargo[index].quantity =
            Quantity::new(next).ok_or(DomainError::CargoMissing { destination })?;
    } else {
        cargo.remove(index);
    }
    Ok(())
}

fn add_dock_cargo(
    docks: &mut BTreeMap<Location, Vec<CargoItem>>,
    location: Location,
    destination: Location,
    quantity: Quantity,
) -> Result<(), DomainError> {
    let cargo = docks.entry(location).or_default();
    add_cargo(cargo, destination, quantity)
}

fn remove_dock_cargo(
    docks: &mut BTreeMap<Location, Vec<CargoItem>>,
    location: Location,
    destination: Location,
) -> Result<(), DomainError> {
    let cargo = docks
        .get_mut(&location)
        .ok_or(DomainError::CargoMissing { destination })?;
    remove_cargo(cargo, destination)
}

fn add_vessel_cargo(
    world: &mut World,
    vessel_id: &VesselId,
    destination: Location,
    quantity: Quantity,
) -> Result<(), DomainError> {
    let vessel = world
        .vessels
        .get_mut(vessel_id)
        .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
    add_cargo(&mut vessel.cargo, destination, quantity)
}

fn remove_vessel_cargo(
    world: &mut World,
    vessel_id: &VesselId,
    destination: Location,
) -> Result<(), DomainError> {
    let vessel = world
        .vessels
        .get_mut(vessel_id)
        .ok_or_else(|| DomainError::UnknownVessel(vessel_id.clone()))?;
    remove_cargo(&mut vessel.cargo, destination)
}

fn vessel_cargo_quantity(world: &World, vessel_id: &VesselId, destination: Location) -> u64 {
    world
        .vessels
        .get(vessel_id)
        .map(|vessel| cargo_quantity(&vessel.cargo, destination))
        .unwrap_or(0)
}

fn dock_cargo_quantity(world: &World, location: Location, destination: Location) -> u64 {
    world
        .docks
        .get(&location)
        .map(|cargo| cargo_quantity(cargo, destination))
        .unwrap_or(0)
}

fn is_planned_docked(world: &World, vessel_id: &VesselId) -> bool {
    matches!(
        world.vessels.get(vessel_id).map(|vessel| &vessel.phase),
        Some(Phase::Docked { .. })
    )
}
