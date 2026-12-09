use async_trait::async_trait;
use bw_core::ids::AdapterId;
use bw_core::locator::{Handles, Locator};
use bw_core::ports::{Resolution, ResolveError, ResolveRequest, ResolverPort};

/// Answers fixed resolutions for known locators and declines the rest.
#[derive(Debug, Default)]
pub struct StaticResolver {
    answers: Vec<(Locator, Resolution)>,
}

impl StaticResolver {
    #[must_use]
    pub fn answer(mut self, input: Locator, resolution: Resolution) -> Self {
        self.answers.push((input, resolution));
        self
    }

    fn find(&self, locator: &Locator) -> Option<&Resolution> {
        self.answers
            .iter()
            .find(|(input, _)| input == locator)
            .map(|(_, resolution)| resolution)
    }
}

#[async_trait]
impl ResolverPort for StaticResolver {
    fn id(&self) -> AdapterId {
        AdapterId::new("static")
    }

    fn handles(&self, locator: &Locator) -> Handles {
        if self.find(locator).is_some() {
            Handles::Host
        } else {
            Handles::No
        }
    }

    async fn resolve(&self, request: ResolveRequest) -> Result<Resolution, ResolveError> {
        self.find(&request.input)
            .cloned()
            .ok_or(ResolveError::NotApplicable)
    }
}
