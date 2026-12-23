//! What an add checks of each job before any is stored: its login moved
//! into its context, and its request options, connections, and speed limit
//! ones a job takes.

use bw_core::limit_rules::{LimitField, check_limit};
use bw_core::request_rules::{self, RequestRefusal};

use super::NewJob;
use crate::request::check_connections;
use crate::{AppError, link_logins};

/// `new` with the user name and password its link holds moved into its
/// credentials, unless it has its own, and gone from the link it stores
/// and reports.
fn login_moved(mut new: NewJob) -> Result<NewJob, RequestRefusal> {
    let (input, login) = request_rules::take_login(new.job.input)?;
    new.job.input = input;
    link_logins::adopt(&mut new.context, login);
    Ok(new)
}

/// The add with its login moved into its context, refused when its
/// request options, connections, or speed limit are not ones a job takes.
pub(super) fn checked(add: NewJob) -> Result<NewJob, AppError> {
    let new = login_moved(add).map_err(AppError::RequestOption)?;
    request_rules::check(&new.context).map_err(AppError::RequestOption)?;
    request_rules::check_sent_to(&new.context, &new.job.input).map_err(AppError::RequestOption)?;
    check_connections(new.max_connections).map_err(AppError::RequestOption)?;
    check_limit(new.download_limit, LimitField::DownloadLimit)?;
    Ok(new)
}
