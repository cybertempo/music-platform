use std::collections::BTreeMap;
use std::sync::Arc;

use music_core::{
    AudioFilter, AudioPreference, Availability, Error, Feature, Features, MusicSource,
    PlaylistProvider, ResolvedStream, Result, SourceId, StreamResolver, TrackId,
};
use music_diagnostics::Diagnostics;

use crate::links::Links;

/// The plugins and features in use. Built once at startup, read-only afterwards.
/// Adding a plugin = one [`Feature`] and one `with_*` call in the app crate.
#[derive(Default, Clone)]
pub struct Registry {
    sources: BTreeMap<SourceId, Arc<dyn MusicSource>>,
    resolvers: Vec<Arc<dyn StreamResolver>>,
    providers: Vec<Arc<dyn PlaylistProvider>>,
    filters: Vec<Arc<dyn AudioFilter>>,
    features: Features,
    links: Arc<Links>,
    diagnostics: Diagnostics,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the build's own feature list (tests).
    pub fn with_features(mut self, features: Features) -> Self {
        self.features = features;
        self
    }

    /// Where problems are reported. Nothing is remembered without it.
    pub fn with_diagnostics(mut self, d: Diagnostics) -> Self {
        self.diagnostics = d;
        self
    }
    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    pub fn has(&self, f: Feature) -> bool {
        self.features.has(f)
    }
    pub fn features(&self) -> &Features {
        &self.features
    }

    pub fn with_source(mut self, s: Arc<dyn MusicSource>) -> Result<Self> {
        let id = s.id().clone();
        if self.sources.insert(id.clone(), s).is_some() {
            return Err(Error::invalid(format!("source {id} registered twice")));
        }
        Ok(self)
    }

    pub fn with_resolver(mut self, r: Arc<dyn StreamResolver>) -> Result<Self> {
        if self.resolvers.iter().any(|x| x.id() == r.id()) {
            return Err(Error::invalid(format!(
                "resolver {} registered twice",
                r.id()
            )));
        }
        self.resolvers.push(r);
        self.resolvers.sort_by_key(|r| r.priority());
        Ok(self)
    }

    pub fn with_provider(mut self, p: Arc<dyn PlaylistProvider>) -> Self {
        self.providers.push(p);
        self
    }

    pub fn with_filter(mut self, f: Arc<dyn AudioFilter>) -> Self {
        self.filters.push(f);
        self
    }

    pub fn source(&self, id: &SourceId) -> Option<&Arc<dyn MusicSource>> {
        self.sources.get(id)
    }
    pub fn sources(&self) -> impl Iterator<Item = &Arc<dyn MusicSource>> {
        self.sources.values()
    }
    pub fn resolvers(&self) -> &[Arc<dyn StreamResolver>] {
        &self.resolvers
    }
    pub fn providers(&self) -> &[Arc<dyn PlaylistProvider>] {
        &self.providers
    }
    pub fn filters(&self) -> &[Arc<dyn AudioFilter>] {
        &self.filters
    }

    /// Try each resolver that handles `track`, in priority order. Moves on when
    /// the error suggests another resolver might work (extractor outdated,
    /// unsupported, rate limited); returns the first hard error otherwise.
    ///
    /// Always asks. [`Registry::link`] is quicker when an earlier answer will do.
    pub async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let stream = self.ask(track, pref).await?;
        self.links.put(track, pref, &stream);
        Ok(stream)
    }

    /// Like [`Registry::resolve`], but uses the link from a recent lookup if there is one.
    /// It doesn't wait for a lookup under way, which may be stuck: whoever presses Play
    /// again wants a new try.
    pub(crate) async fn link(
        &self,
        track: &TrackId,
        pref: &AudioPreference,
    ) -> Result<ResolvedStream> {
        match self.links.get(track, pref) {
            Some(known) => Ok(known),
            None => self.resolve(track, pref).await,
        }
    }

    pub(crate) fn links(&self) -> &Links {
        &self.links
    }

    async fn ask(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        if let Some(src) = self.sources.get(track.source())
            && src.availability() == Availability::Offline
        {
            return Err(Error::Offline);
        }
        let mut last = None;
        for r in self.resolvers.iter().filter(|r| r.handles(track)) {
            match r.resolve(track, pref).await {
                Ok(s) => return Ok(s),
                Err(e) if e.should_fall_back() => {
                    tracing::warn!(report = "step", resolver = r.id(), error = %e, "falling back");
                    // What went wrong says more than a resolver that can't do it at all.
                    if last.is_none() || !matches!(e, Error::Unsupported { .. }) {
                        last = Some(e);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Err(last.unwrap_or_else(|| Error::unsupported(format!("no resolver for {track}"))))
    }

    pub(crate) async fn warm_up_resolvers(&self) {
        for r in &self.resolvers {
            if let Err(e) = r.warm_up().await {
                tracing::warn!(resolver = r.id(), error = %e, "warm-up failed");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use music_core::{AudioCodec, Container, FetchStrategy};

    struct R(&'static str, i32, Result<()>);
    #[async_trait]
    impl StreamResolver for R {
        fn id(&self) -> &str {
            self.0
        }
        fn priority(&self) -> i32 {
            self.1
        }
        fn handles(&self, t: &TrackId) -> bool {
            t.source().as_str() == "yt"
        }
        async fn resolve(&self, _: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
            self.2.clone()?;
            Ok(ResolvedStream {
                url: "https://example.invalid/a".into(),
                headers: vec![],
                codec: AudioCodec::Opus,
                container: Container::Webm,
                bitrate_kbps: None,
                content_length: None,
                expires_at_unix_ms: None,
                fetch: FetchStrategy::YOUTUBE,
                loudness_db: None,
                resolved_by: self.0.into(),
            })
        }
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
    }

    #[test]
    fn falls_back_on_outdated_extractor_only() {
        let outdated = Err(Error::ExtractorOutdated {
            extractor: "a".into(),
            message: "sig".into(),
        });
        let reg = Registry::new()
            .with_resolver(Arc::new(R("b", 1, Ok(()))))
            .unwrap()
            .with_resolver(Arc::new(R("a", 0, outdated)))
            .unwrap();
        let id: TrackId = "yt:x".parse().unwrap();
        let s = rt()
            .block_on(reg.resolve(&id, &AudioPreference::default()))
            .unwrap();
        assert_eq!(s.resolved_by, "b");

        let hard = Registry::new()
            .with_resolver(Arc::new(R("a", 0, Err(Error::not_found("x")))))
            .unwrap()
            .with_resolver(Arc::new(R("b", 1, Ok(()))))
            .unwrap();
        assert!(matches!(
            rt().block_on(hard.resolve(&id, &AudioPreference::default())),
            Err(Error::NotFound { .. })
        ));

        let none: TrackId = "local:x".parse().unwrap();
        assert!(matches!(
            rt().block_on(reg.resolve(&none, &AudioPreference::default())),
            Err(Error::Unsupported { .. })
        ));
    }

    #[test]
    fn the_reported_failure_is_the_one_that_says_why() {
        let reg = Registry::new()
            .with_resolver(Arc::new(R(
                "a",
                0,
                Err(Error::RateLimited {
                    retry_after_ms: None,
                }),
            )))
            .unwrap()
            .with_resolver(Arc::new(R("b", 1, Err(Error::unsupported("x")))))
            .unwrap();
        assert!(matches!(
            rt().block_on(reg.resolve(&"yt:x".parse().unwrap(), &AudioPreference::default())),
            Err(Error::RateLimited { .. })
        ));
    }

    #[test]
    fn duplicate_resolver_rejected() {
        let r = Registry::new()
            .with_resolver(Arc::new(R("a", 0, Ok(()))))
            .unwrap();
        assert!(r.with_resolver(Arc::new(R("a", 0, Ok(())))).is_err());
    }
}
