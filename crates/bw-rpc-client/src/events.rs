//! Typed `events.subscribe` notifications.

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
    JobState(JobStateEvent),
    JobProgress(ProgressEvent),
    /// Events were dropped; re-fetch with `job.list`.
    Resync(ResyncEvent),
}

impl Event {
    /// The event a notification carries; `None` for kinds this client
    /// does not know, which a newer engine may send.
    pub fn from_notification(notification: Request) -> Result<Option<Self>, ClientError> {
        let params = notification.params;
        let event = match notification.method.as_str() {
            "job.added" => Self::JobAdded(decode(params)?),
            "job.updated" => Self::JobUpdated(decode(params)?),
            "job.removed" => Self::JobRemoved(decode(params)?),
            "job.state" => Self::JobState(decode(params)?),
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
    /// Starts receiving the event kinds named in `params`; read them with
    /// [`Client::next_event`].
    pub async fn subscribe(&mut self, params: &SubscribeParams) -> Result<SubscribeResult, ClientError> {
        self.request("events.subscribe", params).await
    }

    pub async fn unsubscribe(&mut self, subscription: u64) -> Result<(), ClientError> {
        let _: Value = self
            .request("events.unsubscribe", &UnsubscribeParams { subscription })
            .await?;
        Ok(())
    }

    /// The next event this client knows, skipping unknown kinds.
    pub async fn next_event(&mut self) -> Result<Event, ClientError> {
        loop {
            if let Some(event) = Event::from_notification(self.notification().await?)? {
                return Ok(event);
            }
        }
    }
}
