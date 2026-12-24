//! Imports whose capability this host does not provide yet: `http`,
//! `credentials`, `exec`, `engine`, and `notifications`. Each call asks the
//! broker, so an ungranted call is `denied` and a granted one
//! `unsupported`; none reaches anything.

use bw_core::plugin::Capability;
use wasmtime::component::Resource;

use super::super::bindings::bitwire::plugin::types::HostError;
use super::super::bindings::bitwire::plugin::{credentials, engine, exec, http, notifications};
use super::super::state::HostState;
use super::denied;

type Answer<T> = wasmtime::Result<Result<T, HostError>>;

impl HostState {
    /// The broker's refusal; with every capability here unprovided, a
    /// granted call is refused as `unsupported`.
    fn refuse<T>(&self, capability: Capability) -> Answer<T> {
        let refusal = self
            .broker
            .check(capability)
            .err()
            .map_or_else(|| HostError::Unsupported(capability.name().to_owned()), denied);
        Ok(Err(refusal))
    }
}

/// A resource no call of this host hands out was used: the guest made it up.
fn forged() -> wasmtime::Error {
    wasmtime::Error::msg("the plugin used a resource the host never gave it")
}

impl http::HostResponseBody for HostState {
    async fn read(&mut self, _body: Resource<http::ResponseBody>, _max_bytes: u32) -> Answer<Vec<u8>> {
        Err(forged())
    }

    async fn drop(&mut self, _body: Resource<http::ResponseBody>) -> wasmtime::Result<()> {
        Err(forged())
    }
}

impl http::Host for HostState {
    async fn send(&mut self, _request: http::Request) -> Answer<http::Response> {
        self.refuse(Capability::Network)
    }
}

impl credentials::Host for HostState {
    async fn get(&mut self, _key: String) -> Answer<Option<String>> {
        self.refuse(Capability::Credentials)
    }

    async fn set(&mut self, _key: String, _value: String) -> Answer<()> {
        self.refuse(Capability::Credentials)
    }

    async fn delete(&mut self, _key: String) -> Answer<()> {
        self.refuse(Capability::Credentials)
    }
}

impl exec::HostProcess for HostState {
    async fn read(
        &mut self,
        _process: Resource<exec::Process>,
        _source: exec::Pipe,
        _max: u32,
    ) -> Answer<Vec<u8>> {
        Err(forged())
    }

    async fn wait(&mut self, _process: Resource<exec::Process>) -> Answer<i32> {
        Err(forged())
    }

    async fn kill(&mut self, _process: Resource<exec::Process>) -> wasmtime::Result<()> {
        Err(forged())
    }

    async fn drop(&mut self, _process: Resource<exec::Process>) -> wasmtime::Result<()> {
        Err(forged())
    }
}

impl exec::Host for HostState {
    async fn run(&mut self, _command: exec::Command) -> Answer<exec::ExecResult> {
        self.refuse(Capability::Exec)
    }

    async fn spawn(&mut self, _command: exec::Command) -> Answer<Resource<exec::Process>> {
        self.refuse(Capability::Exec)
    }
}

impl notifications::Host for HostState {
    async fn show(&mut self, _title: String, _body: String) -> Answer<()> {
        self.refuse(Capability::Notify)
    }
}

impl engine::Host for HostState {
    async fn get_job(&mut self, _id: String) -> Answer<engine::JobInfo> {
        self.refuse(Capability::EngineJobs)
    }

    async fn list_jobs(&mut self, _filter: engine::JobFilter) -> Answer<Vec<engine::JobInfo>> {
        self.refuse(Capability::EngineJobs)
    }

    async fn add_job(&mut self, _job: engine::NewJob) -> Answer<String> {
        self.refuse(Capability::EngineJobs)
    }

    async fn update_job(&mut self, _update: engine::JobUpdate) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }

    async fn pause_job(&mut self, _id: String) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }

    async fn resume_job(&mut self, _id: String) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }

    async fn retry_job(&mut self, _id: String) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }

    async fn remove_job(&mut self, _id: String, _is_data_deleted: bool) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }

    async fn list_queues(&mut self) -> Answer<Vec<engine::QueueInfo>> {
        self.refuse(Capability::EngineJobs)
    }

    async fn pause_queue(&mut self, _id: String) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }

    async fn resume_queue(&mut self, _id: String) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }

    async fn get_stats(&mut self) -> Answer<engine::Stats> {
        self.refuse(Capability::EngineJobs)
    }

    async fn get_limits(&mut self) -> Answer<engine::Limits> {
        self.refuse(Capability::EngineJobs)
    }

    async fn set_limits(&mut self, _limits: engine::Limits) -> Answer<()> {
        self.refuse(Capability::EngineJobs)
    }
}
