//! One typed method per engine call (ARCHITECTURE §9.2).

use bw_core::api::job::{
    AddParams, EngineStatus, IdParams, IdsParams, JobView, JobsResult, ListParams, ListResult, ProbeParams,
    ProbeResult, RemoveResult,
};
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

    pub async fn settings_get(&mut self) -> Result<SettingsView, ClientError> {
        self.request("settings.get", &Value::Null).await
    }

    /// Changes the given settings, or none when any value is refused.
    pub async fn settings_patch(&mut self, patch: &SettingsPatch) -> Result<SettingsView, ClientError> {
        self.request("settings.patch", patch).await
    }
}

fn ids_params(ids: &[String]) -> IdsParams {
    IdsParams { ids: ids.to_vec() }
}
