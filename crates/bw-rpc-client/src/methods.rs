//! One typed method per engine call (ARCHITECTURE §9.2).

use bw_core::api::job::{
    AddParams, EngineStatus, IdParams, IdsParams, JobView, JobsResult, ListParams, ListResult, MoveParams,
    ProbeParams, ProbeResult, RemoveResult,
};
use bw_core::api::queue::{QueueCreateParams, QueueIdParams, QueueListResult, QueueUpdateParams, QueueView};
use bw_core::api::settings::{SettingsPatch, SettingsView};
use serde_json::Value;

use crate::{Client, ClientError};

impl Client {
    pub async fn engine_status(&mut self) -> Result<EngineStatus, ClientError> {
        self.request("engine.status", &Value::Null).await
    }

    pub async fn job_get(&mut self, id: &str) -> Result<JobView, ClientError> {
        self.request("job.get", &IdParams { id: id.to_owned() }).await
    }

    pub async fn job_list(&mut self, params: &ListParams) -> Result<ListResult, ClientError> {
        self.request("job.list", params).await
    }

    pub async fn job_probe(&mut self, input: &str) -> Result<ProbeResult, ClientError> {
        self.request(
            "job.probe",
            &ProbeParams {
                input: input.to_owned(),
            },
        )
        .await
    }

    /// Adds one job per input, or none when any input is refused.
    pub async fn job_add(&mut self, params: &AddParams) -> Result<JobsResult, ClientError> {
        self.request("job.add", params).await
    }

    pub async fn job_pause(&mut self, ids: &[String]) -> Result<JobsResult, ClientError> {
        self.request("job.pause", &ids_params(ids)).await
    }

    pub async fn job_resume(&mut self, ids: &[String]) -> Result<JobsResult, ClientError> {
        self.request("job.resume", &ids_params(ids)).await
    }

    pub async fn job_remove(&mut self, ids: &[String]) -> Result<RemoveResult, ClientError> {
        self.request("job.remove", &ids_params(ids)).await
    }

    /// Moves jobs to another queue, or none when an id is unknown.
    pub async fn job_move(&mut self, ids: &[String], queue: &str) -> Result<JobsResult, ClientError> {
        let params = MoveParams {
            ids: ids.to_vec(),
            queue: queue.to_owned(),
        };
        self.request("job.move", &params).await
    }

    pub async fn queue_list(&mut self) -> Result<QueueListResult, ClientError> {
        self.request("queue.list", &Value::Null).await
    }

    pub async fn queue_create(&mut self, params: &QueueCreateParams) -> Result<QueueView, ClientError> {
        self.request("queue.create", params).await
    }

    pub async fn queue_update(&mut self, params: &QueueUpdateParams) -> Result<QueueView, ClientError> {
        self.request("queue.update", params).await
    }

    /// Removes a queue after moving its jobs to the default queue.
    pub async fn queue_remove(&mut self, id: &str) -> Result<(), ClientError> {
        self.request("queue.remove", &queue_id(id)).await
    }

    pub async fn queue_pause(&mut self, id: &str) -> Result<QueueView, ClientError> {
        self.request("queue.pause", &queue_id(id)).await
    }

    pub async fn queue_resume(&mut self, id: &str) -> Result<QueueView, ClientError> {
        self.request("queue.resume", &queue_id(id)).await
    }

    pub async fn settings_get(&mut self) -> Result<SettingsView, ClientError> {
        self.request("settings.get", &Value::Null).await
    }

    /// Changes the given settings, or none when any value is refused.
    pub async fn settings_patch(&mut self, patch: &SettingsPatch) -> Result<SettingsView, ClientError> {
        self.request("settings.patch", patch).await
    }
}

fn queue_id(id: &str) -> QueueIdParams {
    QueueIdParams { id: id.to_owned() }
}

fn ids_params(ids: &[String]) -> IdsParams {
    IdsParams { ids: ids.to_vec() }
}
