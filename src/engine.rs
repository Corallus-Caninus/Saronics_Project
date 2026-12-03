use crate::error::DomainError;
use crate::history::{HistoryStore, MemoryHistory};
use crate::model::{Tick, WorldView};
use crate::protocol::{Command, GetStateAtParams, Request, Response};
use crate::simulation::Simulation;

pub struct Engine {
    simulation: Option<Simulation>,
    history: Box<dyn HistoryStore>,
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
        Self {
            simulation: None,
            history,
        }
    }

    pub fn handle_line(&mut self, line: &str) -> Response {
        match serde_json::from_str::<Request>(line) {
            Ok(request) => {
                if request.command != "init" && self.simulation.is_none() {
                    return Response::error(DomainError::NotInitialized);
                }
                if request.command == "init" && self.simulation.is_some() {
                    return Response::error(DomainError::AlreadyInitialized);
                }

                match Command::parse(request) {
                    Ok(command) => self.handle(command),
                    Err(error) => Response::error(error),
                }
            }
            Err(error) => Response::error(DomainError::InvalidJson(error.to_string())),
        }
    }

    fn handle(&mut self, command: Command) -> Response {
        match self.try_handle(command) {
            Ok(view) => Response::Ok(view),
            Err(error) => Response::error(error),
        }
    }

    fn try_handle(&mut self, command: Command) -> Result<WorldView, DomainError> {
        if !matches!(&command, Command::Init(_)) && self.simulation.is_none() {
            return Err(DomainError::NotInitialized);
        }

        match command {
            Command::Init(params) => {
                if self.simulation.is_some() {
                    return Err(DomainError::AlreadyInitialized);
                }

                let simulation = Simulation::from_init(params)?;
                let view = simulation.planned_view();
                self.history.reset()?;
                self.history.record(simulation.committed())?;
                self.simulation = Some(simulation);
                Ok(view)
            }
            Command::Tick(params) => {
                let simulation = self
                    .simulation
                    .as_mut()
                    .ok_or(DomainError::NotInitialized)?;
                let next = simulation.preview_tick(params)?;
                let view = next.view();
                self.history.record(&next)?;
                simulation.commit(next);
                Ok(view)
            }
            Command::GetState => Ok(self.simulation_ref()?.planned_view()),
            Command::GetStateAt(params) => self.get_state_at(params),
            Command::SetDestination(params) => self.simulation_mut()?.set_destination(params),
            Command::Dock(params) => self.simulation_mut()?.dock(params),
            Command::Undock(params) => self.simulation_mut()?.undock(params),
            Command::Load(params) => self.simulation_mut()?.load(params),
            Command::Unload(params) => self.simulation_mut()?.unload(params),
            Command::Swap(params) => self.simulation_mut()?.swap(params),
        }
    }

    fn get_state_at(&self, params: GetStateAtParams) -> Result<WorldView, DomainError> {
        let current = self.simulation_ref()?.committed().tick;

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

    fn simulation_ref(&self) -> Result<&Simulation, DomainError> {
        self.simulation.as_ref().ok_or(DomainError::NotInitialized)
    }

    fn simulation_mut(&mut self) -> Result<&mut Simulation, DomainError> {
        self.simulation.as_mut().ok_or(DomainError::NotInitialized)
    }
}
