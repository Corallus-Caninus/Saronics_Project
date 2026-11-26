use std::collections::BTreeMap;

use serde_json::Value;

use crate::model::{CargoItem, Location, Phase, Quantity, Vessel, World};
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
    history: Vec<World>,
    dock_ops: BTreeMap<Location, u64>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        let empty = World {
            tick: 0,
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
            history: Vec::new(),
            dock_ops: BTreeMap::new(),
        }
    }

    pub fn handle_line(&mut self, line: &str) -> Response {
        let request = match serde_json::from_str::<Request>(line) {
            Ok(request) => request,
            Err(error) => return Response::error(format!("invalid JSON: {error}")),
        };

        self.handle(request)
    }

    fn handle(&mut self, request: Request) -> Response {
        let Request {
            command,
            parameters,
        } = request;

        if command != "init" && !self.initialized {
            return Response::error("init must be the first command");
        }
        if command == "init" && self.initialized {
            return Response::error("already initialized");
        }

        match command.as_str() {
            "init" => self.handle_init(parameters),
            "tick" => self.handle_tick(parameters),
            "set_destination" => self.handle_set_destination(parameters),
            "get_state" => Response::Ok(self.planned.view()),
            "dock" => self.handle_dock(parameters),
            "undock" => self.handle_undock(parameters),
            "load" => self.handle_load(parameters),
            "unload" => self.handle_unload(parameters),
            "swap" => self.handle_swap(parameters),
            "get_state_at" => self.handle_get_state_at(parameters),
            other => Response::error(format!("unknown command: {other}")),
        }
    }

    fn handle_init(&mut self, parameters: Value) -> Response {
        let params: InitParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let (n, travel_times) = match validate_travel_times(&params.travel_times) {
            Ok(result) => result,
            Err(error) => return Response::error(error),
        };

        let Some(raw_throughput) = params.dock_throughput else {
            return Response::error("init requires dock_throughput");
        };
        if raw_throughput.len() != n {
            return Response::error(format!("dock_throughput must have {n} entries"));
        }

        let mut dock_throughput = Vec::with_capacity(n);
        for (index, value) in raw_throughput.into_iter().enumerate() {
            if value <= 0 {
                return Response::error(format!("dock_throughput[{index}] must be positive"));
            }
            dock_throughput.push(value as u64);
        }

        let mut vessels = BTreeMap::new();
        for InitVessel { id, location } in params.vessels {
            let location = match validate_location(location, n, &format!("vessel {id} location")) {
                Ok(location) => location,
                Err(error) => return Response::error(error),
            };
            if vessels.contains_key(&id) {
                return Response::error(format!("duplicate vessel id: {id}"));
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
            (0..n).map(|location| (location, Vec::new())).collect();

        if let Some(manifest) = params.cargo_manifest {
            let items = match validate_manifest(manifest, n) {
                Ok(items) => items,
                Err(error) => return Response::error(error),
            };

            for item in items {
                if let Err(error) =
                    add_dock_cargo(&mut docks, item.location, item.destination, item.quantity)
                {
                    return Response::error(error);
                }
            }
        }

        let world = World {
            tick: 0,
            vessels,
            docks,
        };
        let view = world.view();

        self.initialized = true;
        self.n = n;
        self.travel_times = travel_times;
        self.dock_throughput = dock_throughput;
        self.committed = world.clone();
        self.planned = world.clone();
        self.history = vec![world];
        self.dock_ops.clear();

        Response::Ok(view)
    }

    fn handle_tick(&mut self, parameters: Value) -> Response {
        let params: TickParams = match parse_params_or_default(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let manifest = match params.cargo_manifest {
            Some(manifest) => match validate_manifest(manifest, self.n) {
                Ok(items) => items,
                Err(error) => return Response::error(error),
            },
            None => Vec::new(),
        };

        let mut working = self.planned.clone();
        working.tick = working.tick.saturating_add(1);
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

        for item in manifest {
            if let Err(error) = add_dock_cargo(
                &mut working.docks,
                item.location,
                item.destination,
                item.quantity,
            ) {
                return Response::error(error);
            }
        }

        self.committed = working.clone();
        self.planned = working;
        self.history.push(self.committed.clone());
        self.dock_ops.clear();

        Response::Ok(self.committed.view())
    }

    fn handle_set_destination(&mut self, parameters: Value) -> Response {
        let params: SetDestinationParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let destination = match validate_location(params.destination, self.n, "destination") {
            Ok(destination) => destination,
            Err(error) => return Response::error(error),
        };

        let from = match self.committed.vessels.get(&params.vessel_id) {
            Some(Vessel {
                phase: Phase::Idle { location },
                ..
            }) => *location,
            Some(_) => return Response::error(format!("vessel {} is not idle", params.vessel_id)),
            None => return Response::error(format!("unknown vessel: {}", params.vessel_id)),
        };

        if destination == from {
            return Response::error(format!(
                "vessel {} is already at location {destination}",
                params.vessel_id
            ));
        }

        let arrives_at_tick = self.committed.tick + self.travel_times[from][destination];
        let Some(vessel) = self.planned.vessels.get_mut(&params.vessel_id) else {
            return Response::error(format!("unknown vessel: {}", params.vessel_id));
        };
        vessel.phase = Phase::Transit {
            from,
            to: destination,
            arrives_at_tick,
        };

        Response::Ok(self.planned.view())
    }

    fn handle_dock(&mut self, parameters: Value) -> Response {
        let params: VesselParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let location = match self.committed.vessels.get(&params.vessel_id) {
            Some(Vessel {
                phase: Phase::Idle { location },
                ..
            }) => *location,
            Some(_) => return Response::error(format!("vessel {} is not idle", params.vessel_id)),
            None => return Response::error(format!("unknown vessel: {}", params.vessel_id)),
        };

        let Some(vessel) = self.planned.vessels.get_mut(&params.vessel_id) else {
            return Response::error(format!("unknown vessel: {}", params.vessel_id));
        };
        vessel.phase = Phase::Docked { location };

        Response::Ok(self.planned.view())
    }

    fn handle_undock(&mut self, parameters: Value) -> Response {
        let params: VesselParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let location = match self.committed.vessels.get(&params.vessel_id) {
            Some(Vessel {
                phase: Phase::Docked { location },
                ..
            }) => *location,
            Some(_) => {
                return Response::error(format!("vessel {} is not docked", params.vessel_id))
            }
            None => return Response::error(format!("unknown vessel: {}", params.vessel_id)),
        };

        let Some(vessel) = self.planned.vessels.get_mut(&params.vessel_id) else {
            return Response::error(format!("unknown vessel: {}", params.vessel_id));
        };
        vessel.phase = Phase::Idle { location };

        Response::Ok(self.planned.view())
    }

    fn handle_load(&mut self, parameters: Value) -> Response {
        let params: LoadParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let destination = match validate_location(params.destination, self.n, "destination") {
            Ok(destination) => destination,
            Err(error) => return Response::error(error),
        };

        let location = match self.committed_docked_location(&params.vessel_id) {
            Ok(location) => location,
            Err(error) => return Response::error(error),
        };

        let mut next = self.planned.clone();
        if !is_planned_docked(&next, &params.vessel_id) {
            return Response::error(format!("vessel {} is not docked", params.vessel_id));
        }

        if dock_cargo_quantity(&next, location, destination) == 0 {
            return Response::error(format!(
                "dock at location {location} has no cargo with destination {destination}"
            ));
        }

        if let Err(error) = self.check_throughput(location) {
            return Response::error(error);
        }

        let removed = remove_dock_cargo(&mut next.docks, location, destination);
        debug_assert!(removed);
        if let Err(error) = add_vessel_cargo(&mut next, &params.vessel_id, destination, 1) {
            return Response::error(error);
        }

        self.planned = next;
        self.record_op(location);

        Response::Ok(self.planned.view())
    }

    fn handle_unload(&mut self, parameters: Value) -> Response {
        let params: LoadParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let destination = match validate_location(params.destination, self.n, "destination") {
            Ok(destination) => destination,
            Err(error) => return Response::error(error),
        };

        let location = match self.committed_docked_location(&params.vessel_id) {
            Ok(location) => location,
            Err(error) => return Response::error(error),
        };

        let mut next = self.planned.clone();
        if !is_planned_docked(&next, &params.vessel_id) {
            return Response::error(format!("vessel {} is not docked", params.vessel_id));
        }

        if vessel_cargo_quantity(&next, &params.vessel_id, destination) == 0 {
            return Response::error(format!(
                "vessel {} has no cargo with destination {destination}",
                params.vessel_id
            ));
        }

        if let Err(error) = self.check_throughput(location) {
            return Response::error(error);
        }

        let removed = remove_vessel_cargo(&mut next, &params.vessel_id, destination);
        debug_assert!(removed);

        if destination != location {
            if let Err(error) = add_dock_cargo(&mut next.docks, location, destination, 1) {
                return Response::error(error);
            }
        }

        self.planned = next;
        self.record_op(location);

        Response::Ok(self.planned.view())
    }

    fn handle_swap(&mut self, parameters: Value) -> Response {
        let params: SwapParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let load_destination =
            match validate_location(params.load_destination, self.n, "load_destination") {
                Ok(destination) => destination,
                Err(error) => return Response::error(error),
            };
        let unload_destination =
            match validate_location(params.unload_destination, self.n, "unload_destination") {
                Ok(destination) => destination,
                Err(error) => return Response::error(error),
            };

        let location = match self.committed_docked_location(&params.vessel_id) {
            Ok(location) => location,
            Err(error) => return Response::error(error),
        };

        let mut next = self.planned.clone();
        if !is_planned_docked(&next, &params.vessel_id) {
            return Response::error(format!("vessel {} is not docked", params.vessel_id));
        }

        if dock_cargo_quantity(&next, location, load_destination) == 0 {
            return Response::error(format!(
                "dock at location {location} has no cargo with destination {load_destination}"
            ));
        }
        if vessel_cargo_quantity(&next, &params.vessel_id, unload_destination) == 0 {
            return Response::error(format!(
                "vessel {} has no cargo with destination {unload_destination}",
                params.vessel_id
            ));
        }

        if let Err(error) = self.check_throughput(location) {
            return Response::error(error);
        }

        let removed = remove_dock_cargo(&mut next.docks, location, load_destination);
        debug_assert!(removed);
        if let Err(error) = add_vessel_cargo(&mut next, &params.vessel_id, load_destination, 1) {
            return Response::error(error);
        }

        let removed = remove_vessel_cargo(&mut next, &params.vessel_id, unload_destination);
        debug_assert!(removed);
        if unload_destination != location {
            if let Err(error) = add_dock_cargo(&mut next.docks, location, unload_destination, 1) {
                return Response::error(error);
            }
        }

        self.planned = next;
        self.record_op(location);

        Response::Ok(self.planned.view())
    }

    fn handle_get_state_at(&mut self, parameters: Value) -> Response {
        let params: GetStateAtParams = match parse_params(parameters) {
            Ok(params) => params,
            Err(error) => return Response::error(error),
        };

        let current = self.committed.tick;
        if params.tick < 0 {
            return Response::error(format!(
                "tick {} is invalid (must be between 0 and {current})",
                params.tick
            ));
        }

        let tick = params.tick as u64;
        if tick > current {
            return Response::error(format!(
                "tick {tick} is in the future (current tick: {current})"
            ));
        }

        match self.history.get(tick as usize) {
            Some(world) => Response::Ok(world.view()),
            None => Response::error(format!("tick {tick} is unavailable")),
        }
    }

    fn committed_docked_location(&self, vessel_id: &str) -> Result<Location, String> {
        match self.committed.vessels.get(vessel_id) {
            Some(Vessel {
                phase: Phase::Docked { location },
                ..
            }) => Ok(*location),
            Some(_) => Err(format!("vessel {vessel_id} is not docked")),
            None => Err(format!("unknown vessel: {vessel_id}")),
        }
    }

    fn check_throughput(&self, location: Location) -> Result<(), String> {
        let attempted = self.dock_ops.get(&location).copied().unwrap_or(0) + 1;
        let limit = self.dock_throughput[location];
        if attempted > limit {
            Err(format!(
                "transfer of {attempted} operations exceeds dock throughput of {limit} at location {location}"
            ))
        } else {
            Ok(())
        }
    }

    fn record_op(&mut self, location: Location) {
        *self.dock_ops.entry(location).or_insert(0) += 1;
    }
}

fn validate_travel_times(rows: &[Vec<i64>]) -> Result<(usize, Vec<Vec<u64>>), String> {
    if rows.is_empty() {
        return Err("travel_times must be a non-empty N x N matrix".to_string());
    }

    let n = rows.len();
    let mut travel_times = Vec::with_capacity(n);

    for (from, row) in rows.iter().enumerate() {
        if row.len() != n {
            return Err(format!(
                "travel_times row {from} has {} entries, expected {n}",
                row.len()
            ));
        }

        let mut converted = Vec::with_capacity(n);
        for (to, value) in row.iter().copied().enumerate() {
            if value < 0 {
                return Err(format!("travel_times[{from}][{to}] must be non-negative"));
            }
            if from == to {
                if value != 0 {
                    return Err(format!("travel_times[{from}][{to}] must be 0"));
                }
            } else if value == 0 {
                return Err(format!("travel_times[{from}][{to}] must be positive"));
            }
            converted.push(value as u64);
        }
        travel_times.push(converted);
    }

    Ok((n, travel_times))
}

fn validate_location(value: i64, n: usize, field: &str) -> Result<Location, String> {
    if value < 0 {
        return Err(format!("{field} must be non-negative"));
    }
    let value = value as usize;
    if value >= n {
        return Err(format!("{field} {value} is out of range (0..{n})"));
    }
    Ok(value)
}

fn validate_manifest(manifest: Vec<ManifestEntry>, n: usize) -> Result<Vec<ManifestItem>, String> {
    let mut items = Vec::with_capacity(manifest.len());
    for (index, entry) in manifest.into_iter().enumerate() {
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
            return Err(format!("cargo_manifest[{index}].quantity must be positive"));
        }
        items.push(ManifestItem {
            location,
            destination,
            quantity: entry.quantity as Quantity,
        });
    }
    Ok(items)
}

fn cargo_quantity(cargo: &[CargoItem], destination: Location) -> Quantity {
    cargo
        .iter()
        .find(|item| item.destination == destination)
        .map(|item| item.quantity)
        .unwrap_or(0)
}

fn add_cargo(
    cargo: &mut Vec<CargoItem>,
    destination: Location,
    quantity: Quantity,
) -> Result<(), String> {
    if let Some(item) = cargo
        .iter_mut()
        .find(|item| item.destination == destination)
    {
        item.quantity = item
            .quantity
            .checked_add(quantity)
            .ok_or_else(|| format!("cargo quantity overflow for destination {destination}"))?;
    } else {
        cargo.push(CargoItem {
            destination,
            quantity,
        });
    }
    Ok(())
}

fn remove_cargo(cargo: &mut Vec<CargoItem>, destination: Location) -> bool {
    let Some(index) = cargo
        .iter()
        .position(|item| item.destination == destination)
    else {
        return false;
    };

    if cargo[index].quantity > 1 {
        cargo[index].quantity -= 1;
    } else {
        cargo.remove(index);
    }
    true
}

fn add_dock_cargo(
    docks: &mut BTreeMap<Location, Vec<CargoItem>>,
    location: Location,
    destination: Location,
    quantity: Quantity,
) -> Result<(), String> {
    let cargo = docks.entry(location).or_default();
    add_cargo(cargo, destination, quantity)
}

fn remove_dock_cargo(
    docks: &mut BTreeMap<Location, Vec<CargoItem>>,
    location: Location,
    destination: Location,
) -> bool {
    docks
        .get_mut(&location)
        .map(|cargo| remove_cargo(cargo, destination))
        .unwrap_or(false)
}

fn add_vessel_cargo(
    world: &mut World,
    vessel_id: &str,
    destination: Location,
    quantity: Quantity,
) -> Result<(), String> {
    let vessel = world
        .vessels
        .get_mut(vessel_id)
        .ok_or_else(|| format!("unknown vessel: {vessel_id}"))?;
    add_cargo(&mut vessel.cargo, destination, quantity)
}

fn remove_vessel_cargo(world: &mut World, vessel_id: &str, destination: Location) -> bool {
    world
        .vessels
        .get_mut(vessel_id)
        .map(|vessel| remove_cargo(&mut vessel.cargo, destination))
        .unwrap_or(false)
}

fn vessel_cargo_quantity(world: &World, vessel_id: &str, destination: Location) -> Quantity {
    world
        .vessels
        .get(vessel_id)
        .map(|vessel| cargo_quantity(&vessel.cargo, destination))
        .unwrap_or(0)
}

fn dock_cargo_quantity(world: &World, location: Location, destination: Location) -> Quantity {
    world
        .docks
        .get(&location)
        .map(|cargo| cargo_quantity(cargo, destination))
        .unwrap_or(0)
}

fn is_planned_docked(world: &World, vessel_id: &str) -> bool {
    matches!(
        world.vessels.get(vessel_id).map(|vessel| &vessel.phase),
        Some(Phase::Docked { .. })
    )
}
