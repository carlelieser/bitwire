use bw_core::api::Request;
use bw_core::api::events::{
    JobEvent, JobRemovedEvent, JobStateEvent, JobUpdatedEvent, ProgressEvent, ResyncEvent, SubscribeParams,
    SubscribeResult, UnsubscribeParams,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Client, ClientError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    JobAdded(JobEvent),
    JobUpdated(JobUpdatedEvent),
    JobRemoved(JobRemovedEvent),
    /// Boxed: a job's latest view makes this variant far larger than any
    /// other, and an enum is as wide as its widest variant.
    JobState(Box<JobStateEvent>),
    JobProgress(ProgressEvent),
    /// Events were dropped; re-fetch with `job.list`.
    Resync(ResyncEvent),
}

impl Event {
    /// `None` for kinds this client does not know, which a newer engine may send.
    pub fn from_notification(notification: Request) -> Result<Option<Self>, ClientError> {
        let params = notification.params;
        let event = match notification.method.as_str() {
            "job.added" => Self::JobAdded(decode(params)?),
            "job.updated" => Self::JobUpdated(decode(params)?),
            "job.removed" => Self::JobRemoved(decode(params)?),
            "job.state" => Self::JobState(Box::new(decode(params)?)),
            "job.progress" => Self::JobProgress(decode(params)?),
            "events.resync" => Self::Resync(decode(params)?),
            _ => return Ok(None),
        };
        Ok(Some(event))
    }
}

fn decode<T: DeserializeOwned>(params: Value) -> Result<T, ClientError> {
    serde_json::from_value(params).map_err(|error| ClientError::Protocol(error.to_string()))
}

impl Client {
    pub async fn subscribe(&mut self, params: &SubscribeParams) -> Result<SubscribeResult, ClientError> {
        self.request("events.subscribe", params).await
    }

    pub async fn unsubscribe(&mut self, subscription: u64) -> Result<(), ClientError> {
        let _: Value = self
            .request("events.unsubscribe", &UnsubscribeParams { subscription })
            .await?;
        Ok(())
    }

    pub async fn next_event(&mut self) -> Result<Event, ClientError> {
        loop {
            if let Some(event) = Event::from_notification(self.notification().await?)? {
                return Ok(event);
            }
        }
    }
}
