//! `bitwire ls`: the downloads, a table or the `job.list` answer
//! (FEATURES F-5.2).

mod rows;

use bw_core::api::job::{ListResult, MAX_PAGE};
use serde_json::{Value, json};

use crate::cli::LsArgs;
use crate::connect::{Connect, Session};
use crate::console::Printed;
use crate::failure::Failure;
use crate::output::Output;
use crate::queues;
use crate::state::StateName;

pub async fn run(args: &LsArgs, output: Output, connector: &impl Connect) -> Result<Printed, Failure> {
    let mut session = connector.connect().await?;
    let filters = filters(args, &mut session).await?;
    let listed = list_all(&mut session, &filters, args.limit).await?;
    if output.is_json {
        let document = serde_json::to_value(&listed).expect("a list is plain JSON");
        return Ok(document.to_string().into());
    }
    if listed.jobs.is_empty() {
        return Ok(Printed {
            notice: Some("No downloads.".to_owned()),
            ..Printed::default()
        });
    }
    Ok(rows::table(&listed.jobs).render(output.layout).into())
}

/// The filters of `job.list` the arguments give: the states not over
/// unless `--all` or `--state` say otherwise.
async fn filters(args: &LsArgs, session: &mut Session) -> Result<Value, Failure> {
    let mut filters = json!({ "fields": "withPrefix" });
    let named: Vec<StateName> = match (args.state.is_empty(), args.all) {
        (false, _) => args.state.clone(),
        (true, false) => StateName::NOT_OVER.to_vec(),
        (true, true) => Vec::new(),
    };
    if !named.is_empty() {
        let states: Vec<&str> = named
            .iter()
            .flat_map(|name| name.wire().iter().copied())
            .collect();
        filters["states"] = json!(states);
    }
    if let Some(name) = &args.queue {
        filters["queue"] = json!(queues::id_named(session, name).await?);
    }
    if let Some(category) = &args.category {
        filters["category"] = json!(category);
    }
    if let Some(search) = &args.search {
        filters["query"] = json!(search);
    }
    Ok(filters)
}

/// Every page of the list, or the first `limit` jobs of it: one call
/// per page, following `nextCursor` to the end. The result has the first
/// page's `total`, and the cursor after its last job when `limit` stopped
/// it before the end.
async fn list_all(session: &mut Session, filters: &Value, limit: Option<u32>) -> Result<ListResult, Failure> {
    let mut all = ListResult {
        jobs: Vec::new(),
        ids: None,
        next_cursor: None,
        total: None,
    };
    let mut cursor: Option<String> = None;
    loop {
        let wanted = limit.map_or(MAX_PAGE, |limit| {
            let left = limit as usize - all.jobs.len();
            u32::try_from(left).map_or(MAX_PAGE, |left| left.min(MAX_PAGE))
        });
        let mut params = filters.clone();
        params["limit"] = json!(wanted);
        if let Some(cursor) = &cursor {
            params["cursor"] = json!(cursor);
        }
        let page: ListResult = session.call_as("job.list", params).await?;
        all.total = all.total.or(page.total);
        all.jobs.extend(page.jobs);
        let is_full = limit.is_some_and(|limit| all.jobs.len() >= limit as usize);
        match page.next_cursor {
            Some(next) if !is_full => cursor = Some(next),
            after => {
                all.next_cursor = after;
                return Ok(all);
            }
        }
    }
}
